//! Changing a file in the factory folder the one way Forge does (spec
//! §8.6): `channels.toml` when you make or change a channel, a bot's
//! `bot.toml` when you accept rules proposed for the team. Only you change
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
use crate::platform::realpath;
use forge_core::approval::{ApprovalStatus, Resolution};
use forge_core::config::{Factory, Found, Issue, MAX_GUARDED};
use forge_core::trust::{DiskState, TrustSource, Version};
use forge_proto::code;
use forge_store::{approvals, factory_files};
use std::io::{self, Read, Write};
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
        let id = a.id;
        let status = host
            .store
            .read(move |c| approvals::get(c, id))
            .await?
            .map(|a| a.status);
        if status != Some(ApprovalStatus::Pending) {
            return Err(Failure::new(
                code::CONFLICT,
                format!("approval {id} isn't waiting for an answer anymore"),
            ));
        }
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
fn first(issues: &[Issue]) -> String {
    issues.first().map(ToString::to_string).unwrap_or_default()
}

/// File work off the async threads.
async fn blocking<T: Send + 'static>(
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
async fn in_force(host: &FactoryHost, rel: &str, disk: Option<&str>) -> Result<(), Failure> {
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
/// plain file inside the factory folder: never through a link at its end,
/// and never where a link on the way leads out of the folder.
fn read(root: &Path, path: &Path, rel: &str) -> Result<Option<String>, Failure> {
    let not_plain = || {
        Failure::new(
            code::CONFLICT,
            format!("{rel} isn't a plain file in the factory folder; Forge won't change it"),
        )
    };
    let file = match realpath::open_read(path) {
        Ok(file) => file,
        // No file: nothing read. Where its folder is missing too (a bot
        // that left), the edit decides; the write checks the folder again.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let folder = path.parent().unwrap_or(root);
            if folder.exists() {
                inside(root, folder, rel)?;
            }
            return Ok(None);
        }
        // A link (`O_NOFOLLOW` fails with ELOOP), a pipe or a device.
        Err(e)
            if e.raw_os_error() == Some(nix::errno::Errno::ELOOP as i32)
                || e.kind() == io::ErrorKind::InvalidInput =>
        {
            return Err(not_plain());
        }
        Err(e) => {
            return Err(Failure::new(
                code::INTERNAL,
                format!("can't read {rel}: {e}"),
            ));
        }
    };
    let meta = file
        .metadata()
        .map_err(|e| Failure::new(code::INTERNAL, format!("can't read {rel}: {e}")))?;
    if !meta.is_file() {
        return Err(not_plain());
    }
    let actual = realpath::of(&file)
        .map_err(|e| Failure::new(code::INTERNAL, format!("can't read {rel}: {e}")))?;
    if !actual.starts_with(real_root(root, rel)?) {
        return Err(not_plain());
    }
    if meta.len() > MAX_GUARDED {
        return Err(Failure::new(
            code::CONFLICT,
            format!("{rel} is too big for Forge to change"),
        ));
    }
    let mut text = String::new();
    file.take(MAX_GUARDED)
        .read_to_string(&mut text)
        .map_err(|e| Failure::new(code::CONFLICT, format!("can't read {rel}: {e}")))?;
    Ok(Some(text))
}

/// The factory folder's real path.
fn real_root(root: &Path, rel: &str) -> Result<PathBuf, Failure> {
    let folder = realpath::open_read(root)
        .and_then(|f| realpath::of(&f))
        .map_err(|e| Failure::new(code::INTERNAL, format!("can't change {rel}: {e}")))?;
    Ok(folder)
}

/// Refuse a folder that isn't really inside the factory folder.
fn inside(root: &Path, folder: &Path, rel: &str) -> Result<(), Failure> {
    let actual = realpath::open_read(folder)
        .and_then(|f| realpath::of(&f))
        .map_err(|e| Failure::new(code::CONFLICT, format!("can't change {rel}: {e}")))?;
    if actual.starts_with(real_root(root, rel)?) {
        Ok(())
    } else {
        Err(Failure::new(
            code::CONFLICT,
            format!("{rel} isn't in the factory folder; Forge won't change it"),
        ))
    }
}

/// Write `bytes` beside `rel`, then rename it over the file: a reader sees
/// the old file or the new one, never half of one, and a link there is
/// replaced, never followed. The caller checked the folder is really
/// inside the factory folder.
fn replace(root: &Path, rel: &str, bytes: &[u8]) -> io::Result<()> {
    let path = root.join(rel);
    let folder = path.parent().unwrap_or(root);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let next = folder.join(format!(".{name}.forge-new"));
    // What a crash left there goes; a new file is never opened through a
    // link someone put in its place.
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
    std::fs::rename(&next, &path)
}
