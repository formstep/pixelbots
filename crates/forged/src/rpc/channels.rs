//! `channel.create` (spec §6.1, `/new-channel`): a channel you make is
//! appended to the factory's `channels.toml`, uncommitted until you commit
//! it, and the factory is loaded again so the channel shows at once.
//! `channel.update` (`/channel`) changes one that's there the same way:
//! what it's for, or its bots.
//!
//! Only you make and change channels: a bot's session calls its tools and nothing else
//! (`server`), and no tool makes one. `channels.toml` decides which bots
//! read a channel, so it's among the files whose changes wait for your trust
//! (spec §8.6): a change made outside Forge applies only once you confirm
//! it, and while one waits Forge writes nothing there, which would trust it
//! unseen. What Forge writes is trusted as yours, so it asks nothing.
//! Every change Forge makes there goes through [`change`].

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::realpath;
use forge_core::config::{
    ChangeError, ChannelChange, ChannelToml, Factory, Found, Issue, MAX_GUARDED, NewChannelError,
    add_channel, change_channel,
};
use forge_core::trust::{DiskState, TrustSource, Version};
use forge_proto::{ChannelCreateParams, ChannelInfo, ChannelUpdateParams, code};
use forge_store::factory_files;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;

/// The file channels are defined in, in the factory folder.
const FILE: &str = "channels.toml";
/// Where the new text is written before it takes the file's place.
const NEXT: &str = ".channels.toml.forge-new";

pub async fn create(daemon: &Arc<Daemon>, p: ChannelCreateParams) -> Result<ChannelInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let channel = change(daemon, &host, |text, factory| {
        let about = p.instructions.as_deref();
        let added =
            add_channel(text, &factory.bots, &p.name, &p.bots, about).map_err(|e| refused(&e))?;
        Ok((added.text, added.channel))
    })
    .await?;
    Ok(info(&channel))
}

pub async fn update(daemon: &Arc<Daemon>, p: ChannelUpdateParams) -> Result<ChannelInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let wanted = match p.change {
        forge_proto::ChannelChange::Instructions { text } => ChannelChange::Instructions(text),
        forge_proto::ChannelChange::AddBots { bots } => ChannelChange::Add(bots),
        forge_proto::ChannelChange::RemoveBots { bots } => ChannelChange::Remove(bots),
    };
    let channel = change(daemon, &host, |text, factory| {
        let changed =
            change_channel(text, &factory.bots, &p.name, &wanted).map_err(|e| unchanged(&e))?;
        Ok((changed.text, changed.channel))
    })
    .await?;
    // As `channel.list` says it: `#all`'s default bot may be the factory's.
    let default_bot = host
        .loaded()
        .ok()
        .and_then(|l| l.factory.default_bot_for(channel.name.as_str()).cloned());
    Ok(ChannelInfo {
        default_bot: default_bot.as_ref().map(ToString::to_string),
        ..info(&channel)
    })
}

/// A channel as clients get it.
fn info(channel: &ChannelToml) -> ChannelInfo {
    ChannelInfo {
        name: channel.name.to_string(),
        members: channel.members.iter().map(ToString::to_string).collect(),
        default_bot: channel.default_bot.as_ref().map(ToString::to_string),
        instructions: channel.instructions.clone(),
    }
}

/// Change `channels.toml` the one way Forge does. One change at a time
/// (each reads the file and writes it back), to a file read only if it's a
/// plain one, in a factory that loads as it is now (a bot removed since
/// forged last read it would leave a file the factory can't load with),
/// and only while the file is the version in force (see [`in_force`]).
/// `edit` gets the text in force (empty if there's none) and the factory,
/// and gives the new text and what to answer; the new text is written and
/// trusted as yours, so the load after asks nothing.
pub async fn change<T>(
    daemon: &Daemon,
    host: &FactoryHost,
    edit: impl FnOnce(&str, &Factory) -> Result<(String, T), Failure>,
) -> Result<T, Failure> {
    let _one_at_a_time = host.channels_file.lock().await;
    let path = host.path.join(FILE);
    let text = blocking(move || read(&path)).await?;
    // Read first, so the load never reads a file Forge won't; loaded
    // before the check, so a change made outside Forge is asked about by
    // the time it's refused.
    let loaded = host.reload(daemon).await.map_err(|issues| {
        Failure::new(
            code::CONFLICT,
            format!("the factory can't be used: {}", first(&issues)),
        )
    })?;
    in_force(host, text.as_deref()).await?;
    let (new, answer) = edit(text.as_deref().unwrap_or_default(), &loaded.factory)?;
    write_trusted(daemon, host, new.into_bytes()).await?;
    if let Err(issues) = host.reload(daemon).await {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "{FILE} is changed, but the factory doesn't load now: {}",
                first(&issues)
            ),
        ));
    }
    Ok(answer)
}

/// The first of a load's issues, to say why it failed.
fn first(issues: &[Issue]) -> String {
    issues.first().map(ToString::to_string).unwrap_or_default()
}

/// File work off the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Failure::new(code::INTERNAL, format!("changing {FILE} failed: {e}")))?
}

/// Refuse to change `channels.toml` while what's on disk (`None`: no file)
/// isn't the version in force: a change made outside Forge waits for your
/// answer, or you refused it (spec §8.6), and writing over it would trust
/// it unseen.
async fn in_force(host: &FactoryHost, disk: Option<&str>) -> Result<(), Failure> {
    let known = host.store.read(|c| factory_files::get(c, FILE)).await?;
    let found = disk.map(|text| Found::Bytes(text.as_bytes().to_vec()));
    let state = DiskState::of(found.as_ref());
    let trusted = known.as_ref().and_then(|k| k.trusted.as_ref());
    if trusted.map_or(disk.is_none(), |v| v.state() == state) {
        return Ok(());
    }
    let refused = known.as_ref().and_then(|k| k.refused.as_ref()) == Some(&state);
    let message = if refused {
        format!(
            "{FILE} was changed outside Forge, and you refused that change: put back the \
             version in force (with git, if it's committed), then try again"
        )
    } else if trusted.is_none() {
        // A factory from before the file was guarded, or a file made
        // outside Forge where there was none.
        format!(
            "{FILE} isn't trusted yet, and waits for your answer (`/asks`): answer it, then try again"
        )
    } else {
        format!(
            "{FILE} was changed outside Forge, and the change waits for your answer (`/asks`): \
             answer it, then try again"
        )
    };
    Err(Failure::new(code::CONFLICT, message))
}

/// Write `bytes` as `channels.toml` and trust them as yours (you asked for
/// the change). Written first: if forged stops before the trust, the next
/// load asks you about Forge's own text, never applies one unseen; a load
/// in between asks too, and the load after the trust settles that ask.
async fn write_trusted(daemon: &Daemon, host: &FactoryHost, bytes: Vec<u8>) -> Result<(), Failure> {
    let (root, written) = (host.path.clone(), bytes.clone());
    blocking(move || {
        replace(&root, &written).map_err(|e| {
            Failure::new(
                code::INTERNAL,
                format!("can't write {FILE} in the factory folder: {e}"),
            )
        })
    })
    .await?;
    let version = Version::new(bytes);
    host.write(daemon.now_ms(), move |tx| {
        factory_files::trust(tx, FILE, &version, TrustSource::You)
    })
    .await?;
    Ok(())
}

/// `channels.toml` as it is; `None` if there's none. Read only if it's a
/// plain file: never through a link, which could lead out of the factory.
fn read(path: &Path) -> Result<Option<String>, Failure> {
    let not_plain = || {
        Failure::new(
            code::CONFLICT,
            format!("{FILE} isn't a plain file in the factory folder; Forge won't change it"),
        )
    };
    let file = match realpath::open_read(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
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
                format!("can't read {FILE}: {e}"),
            ));
        }
    };
    let meta = file
        .metadata()
        .map_err(|e| Failure::new(code::INTERNAL, format!("can't read {FILE}: {e}")))?;
    if !meta.is_file() {
        return Err(not_plain());
    }
    if meta.len() > MAX_GUARDED {
        return Err(Failure::new(
            code::CONFLICT,
            format!("{FILE} is too big for Forge to change"),
        ));
    }
    let mut text = String::new();
    file.take(MAX_GUARDED)
        .read_to_string(&mut text)
        .map_err(|e| Failure::new(code::CONFLICT, format!("can't read {FILE}: {e}")))?;
    Ok(Some(text))
}

/// Write `bytes` beside `channels.toml`, then rename it over the file: a
/// reader sees the old file or the new one, never half of one, and a link
/// there is replaced, never followed.
fn replace(root: &Path, bytes: &[u8]) -> io::Result<()> {
    let next = root.join(NEXT);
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
    std::fs::rename(&next, root.join(FILE))
}

/// A channel that can't be made, said with the code a client acts on.
fn refused(e: &NewChannelError) -> Failure {
    let code = match e {
        NewChannelError::Exists(_) | NewChannelError::Broken(_) => code::CONFLICT,
        NewChannelError::Name(_)
        | NewChannelError::NoBots
        | NewChannelError::UnknownBot(_)
        | NewChannelError::Repeated(_)
        | NewChannelError::Instructions(_) => code::INVALID_PARAMS,
    };
    Failure::new(code, e.to_string())
}

/// A channel that can't be changed, said with the code a client acts on.
fn unchanged(e: &ChangeError) -> Failure {
    let code = match e {
        ChangeError::NoChannel(_) => code::NOT_FOUND,
        ChangeError::NoTable(_)
        | ChangeError::Broken(_)
        | ChangeError::AlreadyIn(..)
        | ChangeError::NotIn(..)
        | ChangeError::LastBot(_)
        | ChangeError::Everyone => code::CONFLICT,
        ChangeError::Instructions(_)
        | ChangeError::NoBots
        | ChangeError::UnknownBot(_)
        | ChangeError::Repeated(_) => code::INVALID_PARAMS,
    };
    Failure::new(code, e.to_string())
}
