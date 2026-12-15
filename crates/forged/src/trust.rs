//! Factory-file trust (spec §8.6). The files that decide what bots may do
//! (see [`forge_core::config::is_guarded`]) apply only in a version you
//! trust: the one found when the factory was first loaded, one that matches
//! the factory's last commit, or one you confirmed. Any other change keeps
//! the trusted version in force and asks you, once per change.
//!
//! Every load goes through [`check`], which reads the guarded files once and
//! hands the loader exactly the bytes it decided on.

use crate::daemon::Daemon;
use crate::git::{self, Committed};
use crate::host::{FactoryHost, post_notice};
use crate::tools::command::BASE_ENV;
use forge_core::approval::{ApprovalKind, ApprovalStatus};
use forge_core::config::{Found, MAX_GUARDED, Verified, guarded_files};
use forge_proto::TrustAsk;
use forge_store::approvals::{self, NewApproval};
use forge_store::factory_files::{self, FactoryFile, Version};
use forge_store::{StoreError, Tx, channels};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// The state of a deleted file.
pub const DELETED: &str = "deleted";
/// The state of a file too big to read.
const TOO_BIG: &str = "too-big";
/// Where trust asks and notices go.
const CHANNEL: &str = "all";

/// A guarded file's state on disk in one word: the SHA-256 of its bytes,
/// `deleted` or `too-big`.
pub fn state_of(found: Option<&Found>) -> String {
    match found {
        None => DELETED.into(),
        Some(Found::TooBig(_)) => TOO_BIG.into(),
        Some(Found::Bytes(b)) => hex(&Sha256::digest(b)),
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// What to do with one guarded path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Use it as it is on disk; nothing changed.
    Apply,
    /// Use it as it is on disk and trust that version, from this source.
    Trust(&'static str),
    /// It's gone, as in the last commit: no version of it applies any more.
    Forget,
    /// Keep the trusted version (or none) in force. `ask` unless you
    /// already refused this change.
    Hold { ask: bool },
}

/// Decide one path from what's on disk, what's trusted and what the last
/// commit holds. `first_load`: the factory has never been checked, so what
/// is there is what you registered.
pub fn decide(
    disk: Option<&Found>,
    known: Option<&FactoryFile>,
    head: &Committed,
    first_load: bool,
) -> Verdict {
    let matches_head = |bytes: &[u8]| matches!(head, Committed::Present(h) if h == bytes);
    let state = state_of(disk);
    let trusted = known.and_then(|k| k.trusted.as_ref());
    match (disk, trusted) {
        (Some(Found::Bytes(b)), _) if first_load => Verdict::Trust(if matches_head(b) {
            "commit"
        } else {
            "first_load"
        }),
        (None, None) => Verdict::Apply,
        (Some(Found::Bytes(_)), Some(t)) if t.sha256 == state => Verdict::Apply,
        (Some(Found::Bytes(b)), _) if matches_head(b) => Verdict::Trust("commit"),
        // A deletion applies by itself only when the last commit removed a
        // file that came from a commit: a file Forge or you trusted that
        // vanishes may be a way around a policy.
        (None, Some(_))
            if *head == Committed::Absent
                && known.and_then(|k| k.source.as_deref()) == Some("commit") =>
        {
            Verdict::Forget
        }
        _ => Verdict::Hold {
            ask: known.and_then(|k| k.refused_sha.as_deref()) != Some(state.as_str()),
        },
    }
}

/// One guarded path after the check.
#[derive(Debug)]
struct Checked {
    path: String,
    disk: Option<Found>,
    known: Option<FactoryFile>,
    verdict: Verdict,
}

impl Checked {
    fn change(&self) -> &'static str {
        match (
            &self.disk,
            self.known.as_ref().and_then(|k| k.trusted.as_ref()),
        ) {
            (None, _) => "deleted",
            (Some(Found::TooBig(_)), _) => "too_big",
            (Some(_), None) => "new",
            (Some(_), Some(_)) => "changed",
        }
    }
}

/// Check every guarded file of the factory, record what was decided and
/// ask about changes nobody trusted yet; the versions in force, for the
/// loader.
pub async fn check(daemon: &Daemon, host: &FactoryHost) -> Result<Verified, StoreError> {
    let root = host.path.clone();
    let disk = tokio::task::spawn_blocking(move || guarded_files(&root))
        .await
        .map_err(|e| StoreError::Conflict(format!("reading the factory failed: {e}")))?;
    let mut known = host.store.read(factory_files::all).await?;
    let first_load = !known.contains_key("forge.toml");

    let paths: BTreeSet<String> = disk
        .keys()
        .chain(
            known
                .iter()
                .filter(|(_, k)| k.trusted.is_some())
                .map(|(p, _)| p),
        )
        .cloned()
        .collect();
    let mut env = None;
    let mut checked = Vec::new();
    for path in paths {
        let found = disk.get(&path).cloned();
        let file = known.remove(&path);
        let trusted_sha = file
            .as_ref()
            .and_then(|f| f.trusted.as_ref())
            .map(|t| &t.sha256);
        let head = if first_load || trusted_sha != Some(&state_of(found.as_ref())) {
            if env.is_none() {
                env = Some(git_env(daemon, &host.path).await);
            }
            git::committed(&host.path, env.as_deref().unwrap_or_default(), &path).await
        } else {
            Committed::Unknown
        };
        let verdict = decide(found.as_ref(), file.as_ref(), &head, first_load);
        checked.push(Checked {
            path,
            disk: found,
            known: file,
            verdict,
        });
    }

    let verified = in_force(&checked);
    let ids = Arc::clone(&daemon.ids);
    host.write(daemon.now_ms(), move |tx| {
        record(tx, &checked, &mut || ids.new_uuid().to_string())
    })
    .await?;
    Ok(verified)
}

async fn git_env(daemon: &Daemon, dir: &Path) -> Vec<(String, String)> {
    let login = daemon.login_env().await;
    let base: Vec<(String, String)> = login
        .iter()
        .filter(|(name, _)| BASE_ENV.contains(&name.as_str()))
        .map(|(n, v)| (n.clone(), v.clone()))
        .collect();
    git::safe_env(dir, &base, false).await
}

/// The bytes the loader reads for each guarded path.
fn in_force(checked: &[Checked]) -> Verified {
    checked
        .iter()
        .filter_map(|c| {
            let bytes = match (c.verdict, &c.disk) {
                (Verdict::Apply | Verdict::Trust(_), Some(Found::Bytes(b))) => b.clone(),
                (Verdict::Hold { .. }, _) => c.known.as_ref()?.trusted.as_ref()?.content.clone(),
                _ => return None,
            };
            Some((c.path.clone(), bytes))
        })
        .collect()
}

/// Store the verdicts, and keep exactly one pending ask per held change.
fn record(
    tx: &mut Tx<'_>,
    checked: &[Checked],
    new_id: &mut dyn FnMut() -> String,
) -> Result<(), StoreError> {
    let mut pending: BTreeMap<String, (i64, String)> = pending_asks(tx)?;
    for c in checked {
        match (c.verdict, &c.disk) {
            (Verdict::Trust(source), Some(Found::Bytes(b))) => {
                let version = Version {
                    sha256: state_of(c.disk.as_ref()),
                    content: b.clone(),
                };
                factory_files::trust(tx, &c.path, &version, source)?;
            }
            (Verdict::Forget, _) => factory_files::forget(tx, &c.path, "commit")?,
            _ => {}
        }
        let state = state_of(c.disk.as_ref());
        let asked = pending.remove(&c.path);
        let held = matches!(c.verdict, Verdict::Hold { .. });
        let still_asked = asked.as_ref().filter(|(_, sha)| held && *sha == state);
        if let Some((id, _)) = asked.as_ref().filter(|_| still_asked.is_none()) {
            approvals::resolve(tx, *id, ApprovalStatus::Superseded, "{}", "forge")?;
        }
        if c.verdict == (Verdict::Hold { ask: true }) && still_asked.is_none() {
            ask(tx, c, &state, &new_id())?;
        }
    }
    // Asks about files that are gone and were never trusted.
    for (id, _) in pending.into_values() {
        approvals::resolve(tx, id, ApprovalStatus::Superseded, "{}", "forge")?;
    }
    Ok(())
}

/// The pending trust asks, by path: their id and the version asked about.
fn pending_asks(tx: &Tx<'_>) -> Result<BTreeMap<String, (i64, String)>, StoreError> {
    Ok(
        approvals::with_status(tx.conn(), ApprovalStatus::Pending, u32::MAX)?
            .into_iter()
            .filter(|a| a.kind == ApprovalKind::Trust)
            .filter_map(|a| {
                let ask: TrustAsk = serde_json::from_str(&a.payload).ok()?;
                Some((ask.path, (a.id, ask.sha256)))
            })
            .collect(),
    )
}

/// Ask about a held change, or for a file too big to apply, say so once.
fn ask(tx: &mut Tx<'_>, c: &Checked, state: &str, notice_id: &str) -> Result<(), StoreError> {
    channels::ensure(tx, CHANNEL, "factory")?;
    let path = &c.path;
    let change = c.change();
    if change == "too_big" {
        factory_files::refuse(tx, path, state)?;
        let mib = MAX_GUARDED / (1024 * 1024);
        let text = format!(
            "`{path}` is over {mib} MiB, so Forge won't apply it; the version you trusted, \
             if any, still applies."
        );
        return post_notice(tx, notice_id, CHANNEL, &text, None);
    }
    let payload = TrustAsk {
        path: path.clone(),
        change: change.into(),
        sha256: state.into(),
    };
    let payload =
        serde_json::to_string(&payload).map_err(|e| StoreError::Conflict(e.to_string()))?;
    let approval = approvals::ask(
        tx,
        NewApproval {
            kind: ApprovalKind::Trust,
            run_id: None,
            call_key: None,
            requested_by: "forge",
            channel: Some(CHANNEL),
            payload: &payload,
        },
    )?;
    let id = approval.id;
    let text = match change {
        "new" => format!(
            "`{path}` appeared outside Forge and isn't in the factory's last commit, so it \
             doesn't apply. Trust it, or leave it out (approval {id})."
        ),
        "deleted" => format!(
            "`{path}` was deleted outside Forge, so the version you trusted still applies. \
             Accept the deletion, or keep it (approval {id})."
        ),
        _ => format!(
            "`{path}` changed outside Forge and the change isn't in the factory's last \
             commit, so the version you trusted still applies. Trust the change, or keep \
             the old version (approval {id})."
        ),
    };
    post_notice(tx, notice_id, CHANNEL, &text, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> Found {
        Found::Bytes(text.as_bytes().to_vec())
    }

    fn known(text: &str, source: &str) -> FactoryFile {
        FactoryFile {
            path: "p".into(),
            trusted: Some(Version {
                sha256: state_of(Some(&bytes(text))),
                content: text.as_bytes().to_vec(),
            }),
            source: Some(source.into()),
            refused_sha: None,
        }
    }

    const ASK: Verdict = Verdict::Hold { ask: true };

    #[test]
    fn a_change_nobody_trusted_is_held_and_asked() {
        let old = known("old", "first_load");
        let edited = bytes("new");
        let committed = Committed::Present(b"new".to_vec());
        for (disk, known, head, why) in [
            (Some(&edited), Some(&old), Committed::Unknown, "not a repo"),
            (
                Some(&edited),
                Some(&old),
                Committed::Absent,
                "not committed",
            ),
            (
                Some(&edited),
                Some(&old),
                Committed::Present(b"old".to_vec()),
                "edited, uncommitted",
            ),
            (Some(&edited), None, Committed::Absent, "a new file"),
            (
                Some(&edited),
                None,
                Committed::Unknown,
                "a new file, no repo",
            ),
            (
                None,
                Some(&old),
                Committed::Present(b"old".to_vec()),
                "deleted, still committed",
            ),
            (
                None,
                Some(&old),
                Committed::Absent,
                "deleted, never committed",
            ),
            (None, Some(&old), Committed::Unknown, "deleted, no repo"),
            (
                Some(&Found::TooBig(MAX_GUARDED + 1)),
                Some(&old),
                committed.clone(),
                "too big to read",
            ),
        ] {
            assert_eq!(decide(disk, known, &head, false), ASK, "{why}");
        }
        let forge_trusted = known("old", "you");
        assert_eq!(
            decide(None, Some(&forge_trusted), &Committed::Absent, false),
            ASK,
            "a file you trusted, gone with the last commit"
        );
    }

    #[test]
    fn a_change_you_refused_is_held_without_asking_again() {
        let mut old = known("old", "commit");
        old.refused_sha = Some(state_of(Some(&bytes("new"))));
        let held = Verdict::Hold { ask: false };
        assert_eq!(
            decide(Some(&bytes("new")), Some(&old), &Committed::Absent, false),
            held
        );
        assert_eq!(
            decide(Some(&bytes("newer")), Some(&old), &Committed::Absent, false),
            ASK,
            "another change asks again"
        );
        let mut deletion = known("old", "you");
        deletion.refused_sha = Some(DELETED.into());
        assert_eq!(
            decide(None, Some(&deletion), &Committed::Absent, false),
            held
        );
        let refused_new = FactoryFile {
            trusted: None,
            refused_sha: Some(state_of(Some(&bytes("new")))),
            ..known("", "")
        };
        assert_eq!(
            decide(
                Some(&bytes("new")),
                Some(&refused_new),
                &Committed::Unknown,
                false
            ),
            held
        );
    }

    #[test]
    fn trusted_and_committed_versions_apply() {
        let old = known("old", "first_load");
        assert_eq!(
            decide(Some(&bytes("old")), Some(&old), &Committed::Unknown, false),
            Verdict::Apply
        );
        assert_eq!(
            decide(
                Some(&bytes("new")),
                Some(&old),
                &Committed::Present(b"new".to_vec()),
                false
            ),
            Verdict::Trust("commit")
        );
        assert_eq!(
            decide(
                Some(&bytes("new")),
                None,
                &Committed::Present(b"new".to_vec()),
                false
            ),
            Verdict::Trust("commit"),
            "a new file in the last commit"
        );
        assert_eq!(
            decide(
                None,
                Some(&known("old", "commit")),
                &Committed::Absent,
                false
            ),
            Verdict::Forget,
            "deleted by the last commit"
        );
        assert_eq!(
            decide(None, None, &Committed::Unknown, false),
            Verdict::Apply
        );
    }

    #[test]
    fn the_first_load_trusts_what_you_registered() {
        assert_eq!(
            decide(Some(&bytes("a")), None, &Committed::Unknown, true),
            Verdict::Trust("first_load")
        );
        assert_eq!(
            decide(
                Some(&bytes("a")),
                None,
                &Committed::Present(b"a".to_vec()),
                true
            ),
            Verdict::Trust("commit")
        );
        assert_eq!(
            decide(
                Some(&Found::TooBig(MAX_GUARDED + 1)),
                None,
                &Committed::Unknown,
                true
            ),
            ASK,
            "never a file too big to read"
        );
    }
}
