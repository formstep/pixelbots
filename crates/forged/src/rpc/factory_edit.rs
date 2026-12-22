//! Changing a file in the factory folder the one way Forge does (spec
//! §8.6): `channels.toml` when you make or change a channel, a bot's
//! `bot.toml` when you accept rules proposed for the team, a skill's
//! `SKILL.md` when you accept a change proposed to it ([`rewrite_skill`]),
//! a brief when you accept one proposed ([`make_brief`]), the glossary
//! when you accept a term ([`write_term`]) and a decision record when you
//! accept one ([`make_decision`]). Only you change
//! them: a bot's session calls its tools and nothing else (`server`).
//!
//! One change at a time (each reads the file and writes it back), to a file
//! read only if it's a plain one inside the factory folder, in a factory
//! that loads as it is now, and only while the file is the version in
//! force: a change made outside Forge waits for your answer, or you refused
//! it, and writing over it would trust it unseen. What Forge writes is
//! trusted as yours, so the load after asks nothing. The file is left
//! uncommitted, for you to commit.

use super::Failure;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::inside::ReadError;
use crate::tools::knowledge::decisions::{named, next};
use crate::tools::knowledge::terms::applied;
use forge_core::Slug;
use forge_core::approval::{ApprovalStatus, Resolution, decision_file, decisions};
use forge_core::config::{self, Factory, Found, Issue, MAX_GUARDED};
use forge_core::files::GLOSSARY;
use forge_core::glossary::entry::Entry;
use forge_core::trust::{DiskState, TrustSource, Version};
use forge_proto::code;
use forge_store::{approvals, factory_files};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// An approval your change answers, in the transaction that trusts it.
pub struct Answering {
    pub id: i64,
    pub resolution: Resolution,
}

/// Change the factory file `rel` (`channels.toml`, `bots/qa/bot.toml`).
/// `edit` gets the text in force (empty if there's none) and the factory,
/// and gives the new text and what to answer; the new text is written and
/// trusted as yours. With `answering`, the approval must still be pending
/// before anything is read, and is answered with the trust: two answers at
/// once write once, and the other is refused.
pub async fn change<T>(
    daemon: &Daemon,
    host: &FactoryHost,
    rel: &str,
    answering: Option<Answering>,
    edit: impl FnOnce(&str, &Factory) -> Result<(String, T), Failure>,
) -> Result<T, Failure> {
    let _one_at_a_time = host.factory_file.lock().await;
    if let Some(a) = &answering {
        pending(host, a.id).await?;
    }
    let (root, path) = (host.path.clone(), host.path.join(rel));
    let shown = rel.to_string();
    let text = blocking(rel, move || read(&root, &path, &shown)).await?;
    // Read first, so the load never reads a file Forge won't; loaded
    // before the check, so a change made outside Forge is asked about by
    // the time it's refused.
    let loaded = host.reload(daemon).await.map_err(|issues| {
        Failure::new(
            code::CONFLICT,
            format!("the factory can't be used: {}", first(&issues)),
        )
    })?;
    in_force(host, rel, text.as_deref()).await?;
    let (new, answer) = edit(text.as_deref().unwrap_or_default(), &loaded.factory)?;
    write_trusted(daemon, host, rel, new.into_bytes(), answering).await?;
    if let Err(issues) = host.reload(daemon).await {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "{rel} is changed, but the factory doesn't load now: {}",
                first(&issues)
            ),
        ));
    }
    Ok(answer)
}

/// What [`rewrite_skill`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rewritten {
    Written,
    /// The file already says it: only the approval was answered.
    Already,
}

/// Write `text` as `skill`'s `SKILL.md`, only while it's still the
/// version whose SHA-256 is `base`, answering `answering` in the
/// transaction after the write. Like [`change`]: one change at a time, the
/// approval still pending before anything is read, a plain file inside the
/// factory folder, and the factory loads after. `text` is awaited under
/// the lock, so it's the text as it is then, never one an edit
/// ([`while_pending`]) replaced meanwhile. Skills aren't guarded files:
/// there's no trust to keep, and `base` is what keeps a change made since.
pub async fn rewrite_skill(
    daemon: &Daemon,
    host: &FactoryHost,
    (template, skill): (Option<&Slug>, &Slug),
    base: &str,
    text: impl Future<Output = Result<String, Failure>>,
    answering: Answering,
) -> Result<Rewritten, Failure> {
    let top = forge_core::template::top(template);
    let rel = format!("{top}skills/{skill}/SKILL.md");
    let rel = rel.as_str();
    debug_assert!(
        !config::is_guarded(rel),
        "a guarded file is trusted as it's written"
    );
    let _one_at_a_time = host.factory_file.lock().await;
    pending(host, answering.id).await?;
    let (root, path, shown) = (host.path.clone(), host.path.join(rel), rel.to_string());
    let now = blocking(rel, move || read(&root, &path, &shown)).await?;
    let Some(now) = now else {
        return Err(Failure::new(
            code::CONFLICT,
            format!("{rel} isn't there anymore; reject the proposal"),
        ));
    };
    let text = text.await?;
    let done = if now == text {
        Rewritten::Already
    } else if crate::tools::skills::sha256(&now) == base {
        let (root, key, bytes) = (host.path.clone(), rel.to_string(), text.into_bytes());
        blocking(rel, move || {
            let path = root.join(&key);
            inside(&root, path.parent().unwrap_or(&root), &key)?;
            replace(&root, &key, &bytes).map_err(|e| {
                Failure::new(
                    code::INTERNAL,
                    format!("can't write {key} in the factory folder: {e}"),
                )
            })
        })
        .await?;
        Rewritten::Written
    } else {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "{rel} changed since the proposal was made to it, and accepting it would undo \
                 that change: reject it, and the bot can propose again from the file as it is"
            ),
        ));
    };
    host.write(daemon.now_ms(), move |tx| {
        approvals::answer(tx, answering.id, &answering.resolution, "you").map(drop)
    })
    .await?;
    if let Err(issues) = host.reload(daemon).await {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "{rel} is changed, but the factory doesn't load now: {}",
                first(&issues)
            ),
        ));
    }
    Ok(done)
}

/// Make the brief `name`, `knowledge/briefs/<name>.md`, with `text`, only
/// if no file has its name, answering `answering` after the write (ADR 19).
/// Like [`rewrite_skill`]: one change at a time, the approval still pending
/// before anything is read, and `text` awaited under the lock. Its folders
/// are made if they're missing, and must be plain folders really inside
/// the factory folder; the file is written beside its place and linked
/// there only if nothing has the name, so a brief written since is never
/// overwritten. A plain file there with `text` already is this brief,
/// written before forged stopped or failed to answer: it's answered now.
/// Knowledge isn't a guarded file: there's no trust to keep.
pub async fn make_brief(
    daemon: &Daemon,
    host: &FactoryHost,
    name: &Slug,
    text: impl Future<Output = Result<String, Failure>>,
    answering: Answering,
) -> Result<(), Failure> {
    let rel = forge_core::approval::brief_file(name.as_str());
    debug_assert!(
        !config::is_guarded(&rel),
        "a guarded file is trusted as it's written"
    );
    let _one_at_a_time = host.factory_file.lock().await;
    pending(host, answering.id).await?;
    let text = text.await?;
    let (root, key) = (host.path.clone(), rel.clone());
    blocking(&rel, move || {
        folders(&root, &key)?;
        match create(&root.join(&key), text.as_bytes()) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if crate::tools::briefs::written(&root, &key, &text) {
                    return Ok(());
                }
                Err(Failure::new(
                    code::CONFLICT,
                    format!(
                        "{key} is there now, and Forge won't write over it; reject the proposal"
                    ),
                ))
            }
            made => made.map_err(|e| {
                Failure::new(
                    code::INTERNAL,
                    format!("can't write {key} in the factory folder: {e}"),
                )
            }),
        }
    })
    .await?;
    host.write(daemon.now_ms(), move |tx| {
        approvals::answer(tx, answering.id, &answering.resolution, "you").map(drop)
    })
    .await?;
    Ok(())
}

/// Write a glossary term's row, `entry` awaited under the lock, into
/// `knowledge/GLOSSARY.md` as the file is then (ADR 24), answering
/// `answering` after the write. Like [`make_brief`]: one change at a time,
/// the approval still pending before anything is read, its folder made if
/// it's missing, and the file read only if it's a plain one inside the
/// factory folder; it's renamed into place, so a link there is replaced,
/// never followed. A glossary that has the row already was written before
/// forged stopped or failed to answer: it's answered now.
pub async fn write_term(
    daemon: &Daemon,
    host: &FactoryHost,
    entry: impl Future<Output = Result<Entry, Failure>>,
    answering: Answering,
) -> Result<(), Failure> {
    let rel = GLOSSARY;
    debug_assert!(
        !config::is_guarded(rel),
        "a guarded file is trusted as it's written"
    );
    let _one_at_a_time = host.factory_file.lock().await;
    pending(host, answering.id).await?;
    let entry = entry.await?;
    let root = host.path.clone();
    blocking(rel, move || {
        folders(&root, rel)?;
        let (now, written) = applied(&root, &entry).map_err(|why| {
            Failure::new(
                code::CONFLICT,
                format!("the glossary can't take the row now: {why}; reject the proposal"),
            )
        })?;
        if written == now {
            return Ok(());
        }
        replace(&root, rel, written.as_bytes()).map_err(|e| {
            Failure::new(
                code::INTERNAL,
                format!("can't write {rel} in the factory folder: {e}"),
            )
        })
    })
    .await?;
    host.write(daemon.now_ms(), move |tx| {
        approvals::answer(tx, answering.id, &answering.resolution, "you").map(drop)
    })
    .await?;
    Ok(())
}

/// Make the decision `name`, `knowledge/adr/<number>-<name>.md`, with
/// `text` awaited under the lock, numbered one after the highest there
/// (ADR 24), answering `answering` after the write. Like [`make_brief`]:
/// one change at a time, the approval still pending before anything is
/// read, its folders made if they're missing, and the file linked into
/// place only if nothing has its name. A decision of its name with `text`
/// already, whatever its number, was written before forged stopped or
/// failed to answer: it's answered now, and never written twice.
pub async fn make_decision(
    daemon: &Daemon,
    host: &FactoryHost,
    name: &Slug,
    text: impl Future<Output = Result<String, Failure>>,
    answering: Answering,
) -> Result<(), Failure> {
    let (folder, shown) = (decisions(), decisions());
    let _one_at_a_time = host.factory_file.lock().await;
    pending(host, answering.id).await?;
    let text = text.await?;
    let (root, name) = (host.path.clone(), name.clone());
    blocking(&shown, move || {
        let conflict = |why: String| Failure::new(code::CONFLICT, why);
        folders(&root, &format!("{folder}/{name}.md"))?;
        if let Some(file) = named(&root, &name).map_err(conflict)? {
            let rel = format!("{folder}/{file}");
            if crate::tools::briefs::written(&root, &rel, &text) {
                return Ok(());
            }
            return Err(conflict(format!(
                "{rel} is a decision `{name}` now, and Forge won't make another; reject the \
                 proposal"
            )));
        }
        let rel = decision_file(next(&root).map_err(conflict)?, name.as_str());
        match create(&root.join(&rel), text.as_bytes()) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(conflict(format!(
                "{rel} is there now, and Forge won't write over it; accept the proposal again \
                 to number it after"
            ))),
            made => made.map_err(|e| {
                Failure::new(
                    code::INTERNAL,
                    format!("can't write {rel} in the factory folder: {e}"),
                )
            }),
        }
    })
    .await?;
    host.write(daemon.now_ms(), move |tx| {
        approvals::answer(tx, answering.id, &answering.resolution, "you").map(drop)
    })
    .await?;
    Ok(())
}

/// The folder of the factory file `rel`, and each folder above it, made if
/// it's missing: each a folder, not a link to one, really inside the
/// factory folder.
fn folders(root: &Path, rel: &str) -> Result<(), Failure> {
    let mut folder = root.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        folder.push(part);
        match std::fs::create_dir(&folder) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
                return Err(Failure::new(
                    code::INTERNAL,
                    format!("can't make {} in the factory folder: {e}", folder.display()),
                ));
            }
            _ => {}
        }
        if !folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(Failure::new(
                code::CONFLICT,
                format!("{rel} isn't in a folder of the factory; Forge won't write it"),
            ));
        }
        inside(root, &folder, rel)?;
    }
    Ok(())
}

/// Write `bytes` beside `path`, then link it there only if nothing has the
/// name (`AlreadyExists` if something has): a reader sees no file or the
/// whole one, and nothing there is replaced or followed.
fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let next = staged(path, bytes)?;
    let linked = std::fs::hard_link(&next, path);
    let removed = std::fs::remove_file(&next);
    linked?;
    // It's made: a copy left beside it is removed by the next write there.
    if let Err(e) = removed {
        tracing::warn!(path = %next.display(), error = %e, "a written file's copy stays");
    }
    Ok(())
}

/// Do `work` on a pending approval's stored text while no change is under
/// way: it either comes before an answer that writes the file, or is
/// refused after it.
pub async fn while_pending<T: Send + 'static>(
    daemon: &Daemon,
    host: &FactoryHost,
    id: i64,
    work: impl FnOnce(&mut forge_store::Tx<'_>) -> forge_store::Result<T> + Send + 'static,
) -> Result<T, Failure> {
    let _one_at_a_time = host.factory_file.lock().await;
    pending(host, id).await?;
    Ok(host.write(daemon.now_ms(), work).await?)
}

/// Refuse an approval that isn't pending anymore.
async fn pending(host: &FactoryHost, id: i64) -> Result<(), Failure> {
    let status = host
        .store
        .read(move |c| approvals::get(c, id))
        .await?
        .map(|a| a.status);
    if status == Some(ApprovalStatus::Pending) {
        return Ok(());
    }
    Err(Failure::new(
        code::CONFLICT,
        format!("approval {id} isn't waiting for an answer anymore"),
    ))
}

/// Answer an approval that changes no file (a proposal you reject), while
/// no change is under way: one that's writing for the same approval
/// finishes first, and this answer is then refused, never left with the
/// file written and the approval answered the other way.
pub async fn answer(
    daemon: &Daemon,
    host: &FactoryHost,
    id: i64,
    resolution: Resolution,
) -> Result<approvals::Approval, Failure> {
    let _one_at_a_time = host.factory_file.lock().await;
    Ok(host
        .write(daemon.now_ms(), move |tx| {
            approvals::answer(tx, id, &resolution, "you")
        })
        .await?)
}

/// The first of a load's issues, to say why it failed.
pub(super) fn first(issues: &[Issue]) -> String {
    issues.first().map(ToString::to_string).unwrap_or_default()
}

/// File work off the async threads.
pub(super) async fn blocking<T: Send + 'static>(
    rel: &str,
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Failure::new(code::INTERNAL, format!("changing {rel} failed: {e}")))?
}

/// Refuse to change `rel` while what's on disk (`None`: no file) isn't the
/// version in force: a change made outside Forge waits for your answer, or
/// you refused it (spec §8.6), and writing over it would trust it unseen.
pub(super) async fn in_force(
    host: &FactoryHost,
    rel: &str,
    disk: Option<&str>,
) -> Result<(), Failure> {
    let key = rel.to_string();
    let known = host
        .store
        .read(move |c| factory_files::get(c, &key))
        .await?;
    let found = disk.map(|text| Found::Bytes(text.as_bytes().to_vec()));
    let state = DiskState::of(found.as_ref());
    let trusted = known.as_ref().and_then(|k| k.trusted.as_ref());
    if trusted.map_or(disk.is_none(), |v| v.state() == state) {
        return Ok(());
    }
    let refused = known.as_ref().and_then(|k| k.refused.as_ref()) == Some(&state);
    let message = if refused {
        format!(
            "{rel} was changed outside Forge, and you refused that change: put back the \
             version in force (with git, if it's committed), then try again"
        )
    } else if trusted.is_none() {
        // A factory from before the file was guarded, or a file made
        // outside Forge where there was none.
        format!(
            "{rel} isn't trusted yet, and waits for your answer (`/asks`): answer it, then try again"
        )
    } else {
        format!(
            "{rel} was changed outside Forge, and the change waits for your answer (`/asks`): \
             answer it, then try again"
        )
    };
    Err(Failure::new(code::CONFLICT, message))
}

/// Write `bytes` as `rel` and trust them as yours (you asked for the
/// change), answering `answering` in the same transaction. Written first:
/// if forged stops before the trust, the next load asks you about Forge's
/// own text, never applies one unseen; a load in between asks too, and the
/// load after the trust settles that ask.
async fn write_trusted(
    daemon: &Daemon,
    host: &FactoryHost,
    rel: &str,
    bytes: Vec<u8>,
    answering: Option<Answering>,
) -> Result<(), Failure> {
    let (root, key, written) = (host.path.clone(), rel.to_string(), bytes.clone());
    blocking(rel, move || {
        let path = root.join(&key);
        inside(&root, path.parent().unwrap_or(&root), &key)?;
        replace(&root, &key, &written).map_err(|e| {
            Failure::new(
                code::INTERNAL,
                format!("can't write {key} in the factory folder: {e}"),
            )
        })
    })
    .await?;
    let (version, key) = (Version::new(bytes), rel.to_string());
    host.write(daemon.now_ms(), move |tx| {
        factory_files::trust(tx, &key, &version, TrustSource::You)?;
        if let Some(a) = answering {
            approvals::answer(tx, a.id, &a.resolution, "you")?;
        }
        Ok(())
    })
    .await?;
    Ok(())
}

/// The file `rel` as it is; `None` if there's none. Read only if it's a
/// plain file inside the factory folder ([`crate::inside`]).
pub(super) fn read(root: &Path, path: &Path, rel: &str) -> Result<Option<String>, Failure> {
    match crate::inside::read(root, rel, MAX_GUARDED) {
        Ok(text) => Ok(Some(text)),
        // No file: nothing read. Where its folder is missing too (a bot
        // that left), the edit decides; the write checks the folder again.
        Err(ReadError::NotFound) => {
            let folder = path.parent().unwrap_or(root);
            if folder.exists() {
                inside(root, folder, rel)?;
            }
            Ok(None)
        }
        Err(ReadError::NotPlain) => Err(Failure::new(
            code::CONFLICT,
            format!("{rel} isn't a plain file in the factory folder; Forge won't change it"),
        )),
        Err(ReadError::TooBig(_)) => Err(Failure::new(
            code::CONFLICT,
            format!("{rel} is too big for Forge to change"),
        )),
        Err(ReadError::Io(e)) => Err(Failure::new(
            code::CONFLICT,
            format!("can't read {rel}: {e}"),
        )),
    }
}

/// Refuse a folder that isn't really inside the factory folder.
pub(super) fn inside(root: &Path, folder: &Path, rel: &str) -> Result<(), Failure> {
    match crate::inside::holds(root, folder) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Failure::new(
            code::CONFLICT,
            format!("{rel} isn't in the factory folder; Forge won't change it"),
        )),
        Err(e) => Err(Failure::new(
            code::CONFLICT,
            format!("can't change {rel}: {e}"),
        )),
    }
}

/// Write `bytes` beside `rel`, then rename it over the file: a reader sees
/// the old file or the new one, never half of one, and a link there is
/// replaced, never followed. The caller checked the folder is really
/// inside the factory folder.
pub(super) fn replace(root: &Path, rel: &str, bytes: &[u8]) -> io::Result<()> {
    let path = root.join(rel);
    std::fs::rename(staged(&path, bytes)?, &path)
}

/// `bytes` written and synced beside `path`, in a new file only Forge
/// opened, to rename or link into its place: what a crash left there goes
/// first, and a new file is never opened through a link someone put in
/// its place.
fn staged(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::other("a file in no folder"));
    };
    let next = folder.join(format!(".{}.forge-new", name.to_string_lossy()));
    match std::fs::remove_file(&next) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(next)
}

#[cfg(test)]
mod tests;
