//! Who you are on this Mac (spec §6.2): the handle bots may mention you by,
//! beside `@you`. It's kept in forged's own folder (`me.toml`), never in a
//! factory: a factory is shared through git, and each teammate has their
//! own handle. A bot that mentions you puts what it said in Waiting
//! ([`mentioned`]).

use crate::host::post_approval_notice;
use forge_core::approval::{Ask, MentionAsk, Notice};
use forge_core::chat::YOU;
use forge_core::ids::Slug;
use forge_store::approvals::{self, NewApproval};
use forge_store::{StoreError, Tx};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// The file, in forged's folder.
const FILE: &str = "me.toml";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MeToml {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handle: Option<Slug>,
}

/// Your handle, as `me.toml` holds it.
#[derive(Debug)]
pub struct Me {
    path: PathBuf,
    handle: RwLock<Option<Slug>>,
}

impl Me {
    /// Read `me.toml` in `dir`. No file is no handle, and so is one that
    /// doesn't read (said in the log): who you are never keeps forged from
    /// starting.
    pub fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let handle = match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<MeToml>(&text) {
                Ok(me) => me.handle,
                Err(e) => {
                    tracing::warn!(file = %path.display(), "me.toml doesn't read: {e}");
                    None
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                tracing::warn!(file = %path.display(), "me.toml can't be read: {e}");
                None
            }
        };
        Self {
            path,
            handle: RwLock::new(handle),
        }
    }

    pub fn handle(&self) -> Option<Slug> {
        self.handle.read().expect("me lock").clone()
    }

    /// Is `name`, as a bot mentioned it, you? `you` always is. Your handle
    /// is unless a bot of the factory has that id (`is_bot`): a mention
    /// means the bot then, and `@you` still reaches you.
    pub fn is(&self, name: &str, is_bot: impl Fn(&str) -> bool) -> bool {
        if name == YOU {
            return true;
        }
        let handle = self.handle.read().expect("me lock");
        handle.as_ref().is_some_and(|h| h.as_str() == name) && !is_bot(name)
    }

    /// Keep `handle` (`None`: no handle) in `me.toml`, written beside it and
    /// renamed over it, and from now on.
    pub fn set(&self, handle: Option<Slug>) -> std::io::Result<()> {
        let mut held = self.handle.write().expect("me lock");
        let text = toml::to_string(&MeToml {
            handle: handle.clone(),
        })
        .map_err(std::io::Error::other)?;
        let next = self.path.with_extension("toml.tmp");
        std::fs::write(&next, text)?;
        std::fs::rename(&next, &self.path)?;
        *held = handle;
        Ok(())
    }
}

/// Put what a bot said in Waiting: it mentioned you (spec §6.2). Once per
/// run (`run_id`), however often it mentions you: a looping bot can't
/// fill Waiting. A notice in its channel says so. Neither is about the run
/// (the ask has no run, the notice no run id), so the run goes on and ends
/// as it would, and a client following it reads on.
pub fn mentioned(
    tx: &mut Tx<'_>,
    mut ask: MentionAsk,
    run_id: &str,
    notice_id: &str,
) -> Result<(), StoreError> {
    let key = format!("mention:{run_id}");
    if approvals::by_call(tx.conn(), &key)?.is_some() {
        return Ok(());
    }
    // Read with the ask, so a taint that lands first is shown.
    ask.tainted = forge_store::runs::get(tx.conn(), run_id)?.is_none_or(|r| r.tainted);
    let (bot, channel) = (ask.bot.clone(), ask.channel.clone());
    let approval = approvals::ask(
        tx,
        NewApproval {
            ask: &Ask::Mention(ask),
            run_id: None,
            call_key: Some(&key),
            requested_by: &bot,
            channel: Some(&channel),
        },
    )?;
    let id = approval.id;
    let what = format!("{bot} mentioned you");
    let text = format!("{what}; it's in Waiting (approval {id}).");
    let about = Notice::Asks { id, what };
    post_approval_notice(tx, notice_id, &channel, &text, None, "factory", &about)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slug(s: &str) -> Slug {
        Slug::new(s).unwrap()
    }

    #[test]
    fn your_handle_is_kept_and_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let me = Me::open(dir.path());
        assert_eq!(me.handle(), None);
        me.set(Some(slug("onur"))).unwrap();
        assert_eq!(Me::open(dir.path()).handle(), Some(slug("onur")));
        me.set(None).unwrap();
        assert_eq!(Me::open(dir.path()).handle(), None);
    }

    #[test]
    fn a_me_toml_that_doesnt_read_is_no_handle() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), "handle = \"Not A Slug\"\n").unwrap();
        assert_eq!(Me::open(dir.path()).handle(), None);
        std::fs::write(dir.path().join(FILE), "[[[").unwrap();
        assert_eq!(Me::open(dir.path()).handle(), None);
    }

    #[test]
    fn you_is_always_you_and_a_bot_wins_your_handle() {
        let dir = tempfile::tempdir().unwrap();
        let me = Me::open(dir.path());
        let no_bots = |_: &str| false;
        assert!(me.is("you", no_bots));
        assert!(!me.is("onur", no_bots), "no handle yet");
        me.set(Some(slug("onur"))).unwrap();
        assert!(me.is("onur", no_bots));
        assert!(!me.is("developer", no_bots));
        assert!(!me.is("onur", |b| b == "onur"), "a bot named so is the bot");
        assert!(me.is("you", |b| b == "you"), "`you` is never a bot's");
    }
}
