//! `channel.create` (spec §6.1, `/new-channel`): a channel you make is
//! appended to the factory's `channels.toml`, uncommitted until you commit
//! it, and the factory is loaded again so the channel shows at once.
//!
//! Only you make channels: a bot's session calls its tools and nothing else
//! (`server`), and no tool makes one. `channels.toml` isn't among the files
//! whose changes wait for your trust (spec §8.6), so what Forge writes there
//! asks nothing, and a change made outside Forge is read at the next load,
//! checked like any other.

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::platform::realpath;
use forge_core::config::{Bot, ChannelToml, Issue, MAX_GUARDED, NewChannelError, add_channel};
use forge_core::ids::Slug;
use forge_proto::{ChannelCreateParams, ChannelInfo, code};
use std::collections::BTreeMap;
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
    let _one_at_a_time = host.channels_file.lock().await;
    let path = host.path.join(FILE);
    let text = blocking(move || read(&path)).await?;
    // The channel is checked against the factory as it is now, not as
    // forged last read it: a bot removed since would leave a channels.toml
    // the factory can't load with. The file was read first, so the load
    // never reads one Forge won't.
    let loaded = host.reload(daemon).await.map_err(|issues| {
        Failure::new(
            code::CONFLICT,
            format!("the factory can't be used: {}", first(&issues)),
        )
    })?;
    let (root, bots) = (host.path.clone(), loaded.factory.bots.clone());
    let channel = blocking(move || write(&root, &text, &bots, &p.name, &p.bots)).await?;
    if let Err(issues) = host.reload(daemon).await {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "#{} is in {FILE}, but the factory doesn't load now: {}",
                channel.name,
                first(&issues)
            ),
        ));
    }
    Ok(ChannelInfo {
        name: channel.name.to_string(),
        members: channel.members.iter().map(ToString::to_string).collect(),
        default_bot: channel.default_bot.as_ref().map(ToString::to_string),
    })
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

/// Add the channel to `text`, the factory's `channels.toml`, and write it.
fn write(
    root: &Path,
    text: &str,
    bots: &BTreeMap<Slug, Bot>,
    name: &str,
    listed: &[String],
) -> Result<ChannelToml, Failure> {
    let added = add_channel(text, bots, name, listed).map_err(|e| refused(&e))?;
    replace(root, added.text.as_bytes()).map_err(|e| {
        Failure::new(
            code::INTERNAL,
            format!("can't write {FILE} in the factory folder: {e}"),
        )
    })?;
    Ok(added.channel)
}

/// `channels.toml` as it is, empty if there's none. Read only if it's a
/// plain file: never through a link, which could lead out of the factory.
fn read(path: &Path) -> Result<String, Failure> {
    let not_plain = || {
        Failure::new(
            code::CONFLICT,
            format!("{FILE} isn't a plain file in the factory folder; Forge won't change it"),
        )
    };
    let file = match realpath::open_read(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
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
    Ok(text)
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
        | NewChannelError::Repeated(_) => code::INVALID_PARAMS,
    };
    Failure::new(code, e.to_string())
}
