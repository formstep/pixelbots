//! `me.get` and `me.set`: your handle on this Mac (spec §6.2). Yours alone:
//! a bot's session calls its tools and nothing else (`server`).

use super::{Failure, admitting};
use crate::daemon::Daemon;
use forge_core::chat::{EVERYONE, YOU};
use forge_core::ids::Slug;
use forge_proto::{MeInfo, MeSetParams, code};
use std::sync::Arc;

pub fn get(daemon: &Daemon) -> MeInfo {
    MeInfo {
        handle: daemon.me.handle().map(String::from),
    }
}

/// Set your handle, or clear it. Refused: one that isn't a slug, `you`
/// (it's you already), `forge` (Forge's own name in chat), `all` (`@all`
/// asks every bot in a channel), and a bot's id in any factory here (a
/// mention of it would be the bot's).
pub async fn set(daemon: &Arc<Daemon>, p: MeSetParams) -> Result<MeInfo, Failure> {
    admitting(daemon)?;
    let handle = p
        .handle
        .map(|h| {
            Slug::new(h).map_err(|e| {
                Failure::new(
                    code::INVALID_PARAMS,
                    format!(
                        "a handle is lowercase letters, digits and `-`, starting with a letter: \
                         `{}` isn't",
                        e.0
                    ),
                )
            })
        })
        .transpose()?;
    if let Some(h) = &handle {
        refused(daemon, h)?;
    }
    let me = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || me.me.set(handle))
        .await
        .map_err(|e| Failure::new(code::INTERNAL, format!("keeping your handle failed: {e}")))?
        .map_err(|e| Failure::new(code::INTERNAL, format!("can't write me.toml: {e}")))?;
    Ok(get(daemon))
}

/// Why `handle` can't be yours, if it can't.
fn refused(daemon: &Daemon, handle: &Slug) -> Result<(), Failure> {
    let taken = |why: String| Err(Failure::new(code::INVALID_PARAMS, why));
    match handle.as_str() {
        YOU => return taken("`@you` already means you; pick your own name".into()),
        "forge" => return taken("`forge` is Forge's own name in chat; pick your own".into()),
        EVERYONE => {
            return taken("`@all` asks every bot in a channel; pick your own name".into());
        }
        _ => {}
    }
    for host in daemon.hosts() {
        if let Ok(loaded) = host.loaded()
            && loaded.factory.bots.contains_key(handle.as_str())
        {
            return Err(Failure::new(
                code::CONFLICT,
                format!(
                    "`{handle}` is a bot in the factory `{}`; pick another handle",
                    host.id
                ),
            ));
        }
    }
    Ok(())
}
