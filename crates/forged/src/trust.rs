//! Factory-file trust (spec §8.6), applied: the rule is
//! [`forge_core::trust::decide`]; this reads the files, asks git, stores
//! what was decided and asks you.
//!
//! Every load goes through [`check`], which reads the guarded files once and
//! hands the loader exactly the bytes it decided on.

use crate::daemon::Daemon;
use crate::git;
use crate::host::{FactoryHost, post_approval_notice, post_notice};
use crate::platform::login_env;
use crate::platform::sandbox::walled;
use forge_core::approval::{ApprovalStatus, Ask, Closed, Notice, TrustAsk, TrustChange};
use forge_core::config::{Found, MAX_GUARDED, Verified, guarded_files};
use forge_core::trust::{
    Committed, DiskState, FactoryFile, Hold, Load, TrustSource, Verdict, Version, decide,
};
use forge_store::approvals::{self, NewApproval};
use forge_store::factory_files;
use forge_store::{StoreError, Tx, channels};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where trust asks and notices go.
const CHANNEL: &str = "all";

/// One guarded path after the check.
#[derive(Debug)]
struct Checked {
    path: String,
    disk: Option<Found>,
    known: Option<FactoryFile>,
    verdict: Verdict,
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
    let load = if known.contains_key("forge.toml") {
        Load::Again
    } else {
        Load::First
    };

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
    let mut commits: Option<Commits> = None;
    let mut checked = Vec::new();
    for path in paths {
        let found = disk.get(&path).cloned();
        let file = known.remove(&path);
        let trusted = file.as_ref().and_then(|f| f.trusted.as_ref());
        let head = if load == Load::First
            || trusted.map(Version::state) != Some(DiskState::of(found.as_ref()))
        {
            if commits.is_none() {
                commits = Some(Commits::of(daemon, host).await);
            }
            match &commits {
                Some(Commits::Yours(env)) => git::committed(&host.path, env, &path).await,
                Some(Commits::BotsToo) | None => Committed::Unknown,
            }
        } else {
            Committed::Unknown
        };
        let verdict = decide(found.as_ref(), file.as_ref(), &head, load);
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

/// Whose the commits in the factory's repository are.
enum Commits {
    /// Only you and your team commit there: the last commit is trusted (in
    /// git's environment for reading it).
    Yours(Vec<(String, String)>),
    /// Bots may commit there too: a commit isn't trusted by itself, and you
    /// trust each change.
    BotsToo,
}

impl Commits {
    /// Bots may commit in the factory's repository when a linked project
    /// shares it (one checkout, or worktrees of one repository), or when
    /// one folder holds the other (a factory repo nested in a project, or
    /// a project in the factory folder): a bot working there can reach it.
    /// It's any factory's project, not only this one's, and one that was
    /// linked before too: what bots committed there stays theirs.
    async fn of(daemon: &Daemon, host: &FactoryHost) -> Self {
        let base = login_env::for_command(&*daemon.login_env().await, &[]);
        let env = git::safe_env(&host.path, &base, forge_core::permissions::Hooks::Off).await;
        let factory = real(&host.path);
        let projects: Vec<PathBuf> = match daemon.folders_beside(host) {
            Ok(folders) => folders.iter().map(|at| real(at)).collect(),
            Err(e) => {
                tracing::warn!(factory = %host.id, error = %e, "can't tell which projects are linked; no commit is trusted by itself");
                return Self::BotsToo;
            }
        };
        if projects
            .iter()
            .any(|p| p.starts_with(&factory) || factory.starts_with(p))
        {
            return Self::BotsToo;
        }
        let Some(repo) = git::common_dir(&factory, &env).await else {
            return Self::Yours(env);
        };
        for project in &projects {
            if walled::shared(project).as_ref() == Some(&repo)
                || git::common_dir(project, &env).await.as_ref() == Some(&repo)
            {
                return Self::BotsToo;
            }
        }
        Self::Yours(env)
    }
}

/// A folder's real path, or the path as given if it can't be resolved.
fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The bytes the loader reads for each guarded path.
fn in_force(checked: &[Checked]) -> Verified {
    checked
        .iter()
        .filter_map(|c| {
            let bytes = match (c.verdict, &c.disk) {
                (Verdict::Apply | Verdict::Trust(_), Some(Found::Bytes(b))) => b.clone(),
                (Verdict::Hold(_), _) => c.known.as_ref()?.trusted.as_ref()?.content().to_vec(),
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
    let mut pending: BTreeMap<String, (i64, DiskState)> = pending_asks(tx)?;
    for c in checked {
        match (c.verdict, &c.disk) {
            (Verdict::Trust(source), Some(Found::Bytes(b))) => {
                factory_files::trust(tx, &c.path, &Version::new(b.clone()), source)?;
            }
            (Verdict::Forget, _) => factory_files::forget(tx, &c.path, TrustSource::Commit)?,
            _ => {}
        }
        let state = DiskState::of(c.disk.as_ref());
        let asked = pending.remove(&c.path);
        let held = matches!(c.verdict, Verdict::Hold(_));
        let still_asked = asked.as_ref().filter(|(_, sha)| held && *sha == state);
        if let Some((id, _)) = asked.as_ref().filter(|_| still_asked.is_none()) {
            approvals::close(tx, *id, Closed::Superseded, "forge")?;
        }
        match c.verdict {
            Verdict::Hold(Hold::Ask(change)) if still_asked.is_none() => {
                ask(tx, &c.path, change, state, &new_id())?;
            }
            Verdict::Hold(Hold::TooBig) => {
                factory_files::refuse(tx, &c.path, &state)?;
                too_big(tx, &c.path, &new_id())?;
            }
            _ => {}
        }
    }
    // Asks about files that are gone and were never trusted.
    for (id, _) in pending.into_values() {
        approvals::close(tx, id, Closed::Superseded, "forge")?;
    }
    Ok(())
}

/// The pending trust asks, by path: their id and the version asked about.
fn pending_asks(tx: &Tx<'_>) -> Result<BTreeMap<String, (i64, DiskState)>, StoreError> {
    Ok(
        approvals::with_status(tx.conn(), ApprovalStatus::Pending, u32::MAX)?
            .into_iter()
            .filter_map(|a| match a.ask {
                Ask::Trust(ask) => Some((ask.path, (a.id, ask.sha256))),
                _ => None,
            })
            .collect(),
    )
}

/// Say once that a file is too big to apply.
fn too_big(tx: &mut Tx<'_>, path: &str, notice_id: &str) -> Result<(), StoreError> {
    channels::ensure(tx, CHANNEL, "factory")?;
    let mib = MAX_GUARDED / (1024 * 1024);
    let text = format!(
        "`{path}` is over {mib} MiB, so Forge won't apply it; the version you trusted, \
         if any, still applies."
    );
    post_notice(tx, notice_id, CHANNEL, &text, None)
}

/// Ask about a held change.
fn ask(
    tx: &mut Tx<'_>,
    path: &str,
    change: TrustChange,
    state: DiskState,
    notice_id: &str,
) -> Result<(), StoreError> {
    channels::ensure(tx, CHANNEL, "factory")?;
    let asked = Ask::Trust(TrustAsk {
        path: path.into(),
        change,
        sha256: state,
    });
    let approval = approvals::ask(
        tx,
        NewApproval {
            ask: &asked,
            run_id: None,
            call_key: None,
            requested_by: "forge",
            channel: Some(CHANNEL),
        },
    )?;
    let what = match change {
        TrustChange::New => format!(
            "`{path}` appeared outside Forge and isn't in the factory's last commit, so it \
             doesn't apply. Trust it, or leave it out"
        ),
        TrustChange::Deleted => format!(
            "`{path}` was deleted outside Forge, so the version you trusted still applies. \
             Accept the deletion, or keep it"
        ),
        TrustChange::Changed => format!(
            "`{path}` changed outside Forge and the change isn't in the factory's last \
             commit, so the version you trusted still applies. Trust the change, or keep \
             the old version"
        ),
    };
    let id = approval.id;
    let text = format!("{what}: `forge approval show {id}` shows the change.");
    let about = Notice::Asks { id, what };
    post_approval_notice(tx, notice_id, CHANNEL, &text, None, "factory", &about)
}
