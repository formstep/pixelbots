//! Changing a file in the factory folder the one way Forge does (spec
//! §8.6): a bot's `bot.toml` when you accept rules proposed for the team, a skill's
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
use crate::host::{FactoryHost, Loaded};
use crate::inside::ReadError;
use crate::inside::folder::{Astray, Folder, parted};
use crate::tools::briefs::written;
use crate::tools::knowledge::decisions::{named, next};
use crate::tools::knowledge::terms::applied;
use crate::tools::skills::sha256;
use forge_core::Slug;
use forge_core::approval::{ApprovalStatus, Resolution, brief_file, decision_file, decisions};
use forge_core::config::{Factory, Found, MAX_GUARDED, is_guarded};
use forge_core::files::GLOSSARY;
use forge_core::glossary::entry::Entry;
use forge_core::trust::{DiskState, TrustSource, Version};
use forge_store::{Tx, approvals, factory_files};
use std::io;
use std::path::Path;
use std::sync::Arc;

/// An approval your change answers, in the transaction that trusts it.
pub struct Answering {
    pub id: i64,
    pub resolution: Resolution,
}

impl Answering {
    fn answer(&self, tx: &mut Tx<'_>) -> forge_store::Result<()> {
        if let Some(proposal) = forge_store::proposals::by_approval(tx.conn(), self.id)?
            && proposal.kind == "brief"
        {
            forge_store::artifacts::accepted_brief(tx, &proposal)?;
        }
        approvals::answer(tx, self.id, &self.resolution, "you").map(drop)
    }
}

/// Change the factory file `rel` (`bots/qa/bot.toml`).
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
    let was = text_of(host, rel).await?;
    // Read first, so the load never reads a file Forge won't; loaded
    // before the check, so a change made outside Forge is asked about by
    // the time it's refused.
    let loaded = load(daemon, host, |why| {
        format!("the factory can't be used: {why}")
    })
    .await?;
    in_force(host, rel, was.as_deref()).await?;
    let (text, answer) = edit(was.as_deref().unwrap_or_default(), &loaded.factory)?;

    let (root, key, new) = (host.path.clone(), rel.to_string(), text.clone());
    blocking(rel, move || rewrite_from(&root, &key, was.as_deref(), &new)).await?;
    let changed = [(rel.to_string(), text)];
    // Written first: if forged stops before the trust, the next load asks
    // you about Forge's own text, never applies one unseen; a load in
    // between asks too, and the load after the trust settles that ask.
    host.write(daemon.now_ms(), move |tx| {
        trust_yours(tx, &changed, &[])?;
        answering.map_or(Ok(()), |a| a.answer(tx))
    })
    .await?;
    load(daemon, host, |why| {
        format!("{rel} is changed, but the factory doesn't load now: {why}")
    })
    .await?;
    Ok(answer)
}

/// Write what a proposal you accept is for: `write` it, given `what`, then
/// answer it. One change at a time, and only while the proposal is still
/// pending, checked before anything is read. `what` is awaited under the
/// lock, so it's what it is then, never one an edit ([`while_pending`])
/// replaced meanwhile. Skills and knowledge aren't guarded files: there's
/// no trust to keep. Written before it's answered: one written before
/// forged stopped, or failed to answer, is answered when you accept again.
async fn accept<W: Send + 'static>(
    daemon: &Daemon,
    host: &FactoryHost,
    rel: &str,
    what: impl Future<Output = Result<W, Failure>>,
    answering: Answering,
    write: impl FnOnce(&Path, W) -> Result<(), Failure> + Send + 'static,
) -> Result<(), Failure> {
    debug_assert!(
        !is_guarded(rel),
        "a guarded file is trusted as it's written"
    );
    let _one_at_a_time = host.factory_file.lock().await;
    pending(host, answering.id).await?;
    let what = what.await?;
    let root = host.path.clone();
    blocking(rel, move || write(&root, what)).await?;
    host.write(daemon.now_ms(), move |tx| answering.answer(tx))
        .await?;
    Ok(())
}

/// Write `text` as `skill`'s `SKILL.md`, a plain file inside the factory
/// folder, only while it's still the version whose SHA-256 is `base`, which
/// is what keeps a change made since; the factory loads after. One that
/// says it already is only answered.
pub async fn rewrite_skill(
    daemon: &Daemon,
    host: &FactoryHost,
    (template, skill): (Option<&Slug>, &Slug),
    base: &str,
    text: impl Future<Output = Result<String, Failure>>,
    answering: Answering,
) -> Result<(), Failure> {
    let top = forge_core::template::top(template);
    let rel = format!("{top}skills/{skill}/SKILL.md");
    let (key, base) = (rel.clone(), base.to_string());
    accept(daemon, host, &rel, text, answering, move |root, text| {
        let Some(now) = read(root, &key)? else {
            return Err(Failure::conflict(format!(
                "{key} isn't there anymore; reject the proposal"
            )));
        };
        if now == text {
            return Ok(());
        }
        if sha256(&now) != base {
            return Err(Failure::conflict(format!(
                "{key} changed since the proposal was made to it, and accepting it would undo \
                 that change: reject it, and the bot can propose again from the file as it is"
            )));
        }
        rewrite(root, &key, &text)
    })
    .await?;
    load(daemon, host, |why| {
        format!("{rel} is changed, but the factory doesn't load now: {why}")
    })
    .await
    .map(drop)
}

/// Create an unassigned skill after a final name check under the same
/// factory lock as template installation. Never repurpose an existing folder.
pub async fn make_skill(
    daemon: &Daemon,
    host: &FactoryHost,
    name: &Slug,
    text: impl Future<Output = Result<String, Failure>>,
    answering: Answering,
) -> Result<(), Failure> {
    let name = name.clone();
    let rel = format!("skills/{name}/SKILL.md");
    let ids = Arc::clone(&daemon.ids);
    let key = rel.clone();
    accept(daemon, host, &rel, text, answering, move |root, text| {
        use crate::tools::skills::creation::{Publication, publication};
        match publication(root, &name, &text).map_err(Failure::conflict)? {
            Publication::Written => Ok(()),
            Publication::Pending => made(root, "skills", &key)?
                .create_skill(&name, &text, ids.as_ref())
                .map_err(|e| unwritten(&key, &e)),
        }
    })
    .await
}

/// Make the brief `name`, `knowledge/briefs/<name>.md`, with `text`, only
/// if no file has its name (ADR 19). Its folders are made if they're
/// missing, and must be plain folders in the factory folder. A plain file
/// there with `text` already is this brief.
pub async fn make_brief(
    daemon: &Daemon,
    host: &FactoryHost,
    name: &Slug,
    text: impl Future<Output = Result<String, Failure>>,
    answering: Answering,
) -> Result<(), Failure> {
    let rel = brief_file(name.as_str());
    let key = rel.clone();
    accept(daemon, host, &rel, text, answering, move |root, text| {
        if !created(root, &key, &text)? && !written(root, &key, &text) {
            return Err(Failure::conflict(format!(
                "{key} is there now, and Forge won't write over it; reject the proposal"
            )));
        }
        Ok(())
    })
    .await
}

/// Write a glossary term's row, `entry`, into `knowledge/GLOSSARY.md` as
/// the file is then (ADR 24). Its folder is made if it's missing, and the
/// file read only if it's a plain one inside the factory folder. A glossary
/// that has the row already is only answered.
pub async fn write_term(
    daemon: &Daemon,
    host: &FactoryHost,
    entry: impl Future<Output = Result<Entry, Failure>>,
    answering: Answering,
) -> Result<(), Failure> {
    accept(daemon, host, GLOSSARY, entry, answering, |root, entry| {
        let (folder, name) = parted(GLOSSARY);
        let folder = made(root, folder, GLOSSARY)?;
        let (now, with_it) = applied(root, &entry).map_err(|why| {
            Failure::conflict(format!(
                "the glossary can't take the row now: {why}; reject the proposal"
            ))
        })?;
        if with_it == now {
            return Ok(());
        }
        folder
            .replace(name, with_it.as_bytes())
            .map_err(|e| unwritten(GLOSSARY, &e))
    })
    .await
}

/// Make the decision `name`, `knowledge/adr/<number>-<name>.md`, with
/// `text`, numbered one after the highest there (ADR 24), its folders made
/// as a brief's are. A decision of its name with `text` already, whatever
/// its number, is this one, and never written twice.
pub async fn make_decision(
    daemon: &Daemon,
    host: &FactoryHost,
    name: &Slug,
    text: impl Future<Output = Result<String, Failure>>,
    answering: Answering,
) -> Result<(), Failure> {
    let (folder, name) = (decisions(), name.clone());
    let shown = folder.clone();
    accept(daemon, host, &shown, text, answering, move |root, text| {
        made(root, &folder, &format!("{folder}/{name}.md"))?;
        if let Some(file) = named(root, &name).map_err(Failure::conflict)? {
            let rel = format!("{folder}/{file}");
            if written(root, &rel, &text) {
                return Ok(());
            }
            return Err(Failure::conflict(format!(
                "{rel} is a decision `{name}` now, and Forge won't make another; reject the \
                 proposal"
            )));
        }
        let number = next(root).map_err(Failure::conflict)?;
        let rel = decision_file(number, name.as_str());
        if !created(root, &rel, &text)? {
            return Err(Failure::conflict(format!(
                "{rel} is there now, and Forge won't write over it; accept the proposal again \
                 to number it after"
            )));
        }
        Ok(())
    })
    .await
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
    Err(Failure::conflict(format!(
        "approval {id} isn't waiting for an answer anymore"
    )))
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

/// Load the factory as its files are now; if it doesn't load, the refusal
/// `says` so with the first reason why.
pub(super) async fn load(
    daemon: &Daemon,
    host: &FactoryHost,
    says: impl FnOnce(&str) -> String,
) -> Result<Arc<Loaded>, Failure> {
    host.reload(daemon).await.map_err(|issues| {
        let first = issues.first().map(ToString::to_string);
        Failure::conflict(says(&first.unwrap_or_default()))
    })
}

/// File work off the async threads.
pub(super) async fn blocking<T: Send + 'static>(
    rel: &str,
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Failure::internal(format!("changing {rel} failed: {e}")))?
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
            "{rel} isn't trusted yet, and waits for your answer in Waiting: answer it, then try again"
        )
    } else {
        format!(
            "{rel} was changed outside Forge, and the change waits for your answer in Waiting: \
             answer it, then try again"
        )
    };
    Err(Failure::conflict(message))
}

/// Trust as yours the guarded files Forge `wrote`, by path and text, and
/// forget those it `removed`: you asked for the change.
pub(super) fn trust_yours(
    tx: &mut Tx<'_>,
    wrote: &[(String, String)],
    removed: &[String],
) -> forge_store::Result<()> {
    for (rel, text) in wrote.iter().filter(|(rel, _)| is_guarded(rel)) {
        let version = Version::new(text.clone().into_bytes());
        factory_files::trust(tx, rel, &version, TrustSource::You)?;
    }
    for rel in removed.iter().filter(|rel| is_guarded(rel)) {
        factory_files::forget(tx, rel, TrustSource::You)?;
    }
    Ok(())
}

/// The factory file `rel` as it is ([`read`]), off the async threads.
pub(super) async fn text_of(host: &FactoryHost, rel: &str) -> Result<Option<String>, Failure> {
    let (root, key) = (host.path.clone(), rel.to_string());
    blocking(rel, move || read(&root, &key)).await
}

/// The file `rel` as it is; `None` if there's none. Read only if it's a
/// plain file inside the factory folder ([`crate::inside`]).
fn read(root: &Path, rel: &str) -> Result<Option<String>, Failure> {
    match crate::inside::read(root, rel, MAX_GUARDED) {
        Ok(text) => Ok(Some(text)),
        // No file: nothing read. Where its folder is missing too (a bot
        // that left), the edit decides; the write checks the folder again.
        Err(ReadError::NotFound) => {
            let (folder, _) = parted(rel);
            if root.join(folder).exists() {
                opened(root, folder, rel)?;
            }
            Ok(None)
        }
        Err(ReadError::NotPlain) => Err(Failure::conflict(format!(
            "{rel} isn't a plain file in the factory folder; Forge won't change it"
        ))),
        Err(ReadError::TooBig(_)) => Err(Failure::conflict(format!(
            "{rel} is too big for Forge to change"
        ))),
        Err(ReadError::Io(e)) => Err(Failure::conflict(format!("can't read {rel}: {e}"))),
    }
}

/// Write `text` over the file `rel`, or as a new one in a folder that's
/// there.
pub(super) fn rewrite(root: &Path, rel: &str, text: &str) -> Result<(), Failure> {
    let (folder, name) = parted(rel);
    opened(root, folder, rel)?
        .replace(name, text.as_bytes())
        .map_err(|e| unwritten(rel, &e))
}

/// [`rewrite`] the file `rel`, read as `was`, with `text`. Yours, made
/// outside Forge since it was read, isn't written over: it was never asked
/// about.
pub(super) fn rewrite_from(
    root: &Path,
    rel: &str,
    was: Option<&str>,
    text: &str,
) -> Result<(), Failure> {
    if read(root, rel)?.as_deref() != was {
        return Err(Failure::conflict(format!(
            "{rel} was changed outside Forge just now; try again"
        )));
    }
    rewrite(root, rel, text)
}

/// Make the file `rel` with `text`, its folders with it if they're missing;
/// false, and nothing written, if something has its name.
fn created(root: &Path, rel: &str, text: &str) -> Result<bool, Failure> {
    let (folder, name) = parted(rel);
    match made(root, folder, rel)?.create(name, text.as_bytes()) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(unwritten(rel, &e)),
    }
}

fn unwritten(rel: &str, e: &io::Error) -> Failure {
    Failure::internal(format!("can't write {rel} in the factory folder: {e}"))
}

/// The factory's folder `folder`, open to change `rel`: refused if it isn't
/// really inside the factory folder.
pub(super) fn opened(root: &Path, folder: &str, rel: &str) -> Result<Folder, Failure> {
    Folder::open(root, folder).map_err(|e| {
        Failure::conflict(match e {
            ReadError::NotPlain => {
                format!("{rel} isn't in the factory folder; Forge won't change it")
            }
            e => format!("can't change {rel}: {e}"),
        })
    })
}

/// [`opened`], and made with each folder above it if it's missing: refused
/// if one of them is a link or no folder.
pub(super) fn made(root: &Path, folder: &str, rel: &str) -> Result<Folder, Failure> {
    let made = opened(root, "", rel)?.make(folder);
    made.map_err(|e| match e {
        Astray::Out(_) => Failure::conflict(format!(
            "{rel} isn't in a folder of the factory; Forge won't write it"
        )),
        Astray::Io(at, e) => Failure::internal(format!(
            "can't make {} in the factory folder: {e}",
            root.join(at).display()
        )),
    })
}

#[cfg(test)]
mod tests;
