//! Adding a channel to `channels.toml` (spec §6.1, `/new-channel`): the
//! checks, and the file's new text with the channel appended, so what was
//! there keeps its layout and comments. Writing the file is the daemon's.

use super::load::read_channels;
use super::schema::ChannelToml;
use super::{Bot, Issue};
use crate::ids::Slug;
use std::collections::BTreeMap;
use std::fmt::Write;

/// Why a channel can't be added.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NewChannelError {
    #[error(
        "`{0}` can't be a channel's name: use lowercase letters, digits and `-`, starting with a \
         letter"
    )]
    Name(String),
    #[error("#{0} already exists")]
    Exists(String),
    #[error("name its bots too: the first answers messages without an @mention")]
    NoBots,
    #[error("there's no bot `{0}` in this factory")]
    UnknownBot(String),
    #[error("`{0}` is listed twice")]
    Repeated(String),
    /// `channels.toml` as it is doesn't load; nothing is added to it.
    #[error("channels.toml doesn't load as it is ({0}); fix it first")]
    Broken(String),
}

/// A channel added to a `channels.toml` text.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub channel: ChannelToml,
    /// The file's whole new text.
    pub text: String,
}

/// Add the channel `name` to `text`, a `channels.toml` (empty if there's
/// none), with `bots` as its members; the first one listed is its default
/// bot. Every bot must be one of `known`, listed once.
pub fn add_channel(
    text: &str,
    known: &BTreeMap<Slug, Bot>,
    name: &str,
    bots: &[String],
) -> Result<Added, NewChannelError> {
    let name = Slug::new(name).map_err(|_bad| NewChannelError::Name(name.to_string()))?;
    let members = members(known, bots)?;
    let before = read_channels(text, known).map_err(broken)?;
    if before.iter().any(|c| c.name == name) {
        return Err(NewChannelError::Exists(name.to_string()));
    }
    let channel = ChannelToml {
        default_bot: members.first().cloned(),
        name,
        members,
    };
    let text = appended(text, &channel);
    // The file must read back as it was, plus this channel and nothing else.
    let after = read_channels(&text, known).map_err(broken)?;
    let mut expected = before;
    expected.push(channel.clone());
    if after != expected {
        return Err(NewChannelError::Broken(
            "it doesn't read back as it was with the channel added".into(),
        ));
    }
    Ok(Added { channel, text })
}

/// The listed bots as ids, each a bot of the factory, each once.
fn members(known: &BTreeMap<Slug, Bot>, bots: &[String]) -> Result<Vec<Slug>, NewChannelError> {
    if bots.is_empty() {
        return Err(NewChannelError::NoBots);
    }
    let mut members: Vec<Slug> = Vec::with_capacity(bots.len());
    for bot in bots {
        let Some((id, _)) = known.get_key_value(bot.as_str()) else {
            return Err(NewChannelError::UnknownBot(bot.clone()));
        };
        if members.contains(id) {
            return Err(NewChannelError::Repeated(bot.clone()));
        }
        members.push(id.clone());
    }
    Ok(members)
}

/// `text` with the channel's table after it. Every value is a [`Slug`], so
/// it needs no escaping.
fn appended(text: &str, channel: &ChannelToml) -> String {
    let mut out = text.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
    let members: Vec<String> = channel.members.iter().map(|m| format!("\"{m}\"")).collect();
    let _ = write!(
        out,
        "[[channel]]\nname = \"{}\"\nmembers = [{}]\n",
        channel.name,
        members.join(", ")
    );
    if let Some(bot) = &channel.default_bot {
        let _ = writeln!(out, "default_bot = \"{bot}\"");
    }
    out
}

/// The first problem of a file that doesn't load.
fn broken(issues: Vec<Issue>) -> NewChannelError {
    let first = issues
        .into_iter()
        .next()
        .map_or_else(|| "unknown problem".into(), |i| i.message);
    NewChannelError::Broken(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BotToml, load_factory};

    fn bots(ids: &[&str]) -> BTreeMap<Slug, Bot> {
        ids.iter()
            .map(|id| {
                let toml = format!("[bot]\nid = \"{id}\"\nname = \"{id}\"\n");
                let config: BotToml = toml::from_str(&toml).unwrap();
                let bot = Bot {
                    config,
                    system_prompt: String::new(),
                };
                (Slug::new(*id).unwrap(), bot)
            })
            .collect()
    }

    fn list(bots: &[&str]) -> Vec<String> {
        bots.iter().map(ToString::to_string).collect()
    }

    const FILE: &str = "# Who talks where.\n[[channel]]\nname = \"all\"\ndefault_bot = \"po\"";

    #[test]
    fn a_channel_is_appended_with_its_first_bot_as_default() {
        let known = bots(&["po", "ops", "qa"]);
        let added = add_channel(FILE, &known, "ops-room", &list(&["ops", "qa"])).unwrap();
        assert_eq!(
            added.text,
            "# Who talks where.\n[[channel]]\nname = \"all\"\ndefault_bot = \"po\"\n\n\
             [[channel]]\nname = \"ops-room\"\nmembers = [\"ops\", \"qa\"]\ndefault_bot = \"ops\"\n"
        );
        assert_eq!(added.channel.default_bot.as_ref().unwrap().as_str(), "ops");

        let fresh = add_channel("", &known, "qa", &list(&["qa"])).unwrap();
        assert_eq!(
            fresh.text, "[[channel]]\nname = \"qa\"\nmembers = [\"qa\"]\ndefault_bot = \"qa\"\n",
            "a channel named like a bot is fine: a bot's chat is `@qa`"
        );
    }

    #[test]
    fn the_new_file_loads_as_a_factory() {
        let dir = tempfile::tempdir().unwrap();
        let write = |rel: &str, text: &str| {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "forge.toml",
            "[factory]\nid = \"acme\"\nname = \"ACME\"\nschema_version = 2\n",
        );
        write(
            "bots/developer/bot.toml",
            "[bot]\nid = \"developer\"\nname = \"Dev\"\n",
        );
        write("bots/developer/system.md", "Fix things.");
        write("channels.toml", FILE.replace("po", "developer").as_str());
        let factory = load_factory(dir.path()).unwrap();
        let text = std::fs::read_to_string(dir.path().join("channels.toml")).unwrap();
        let added = add_channel(&text, &factory.bots, "night", &list(&["developer"])).unwrap();
        write("channels.toml", &added.text);
        let loaded = load_factory(dir.path()).unwrap();
        assert_eq!(loaded.channel("night"), Some(&added.channel));
        assert_eq!(
            loaded.default_bot_for("night").map(Slug::as_str),
            Some("developer")
        );
    }

    #[test]
    fn refuses_a_name_that_isnt_a_slug() {
        let known = bots(&["po"]);
        for name in [
            "", "Ops", "ops room", "#ops", "@po", "-ops", "ops-", "ops/x", "öps",
        ] {
            assert_eq!(
                add_channel(FILE, &known, name, &list(&["po"])),
                Err(NewChannelError::Name(name.into())),
                "{name:?}"
            );
        }
        let long = "a".repeat(64);
        assert!(matches!(
            add_channel(FILE, &known, &long, &list(&["po"])),
            Err(NewChannelError::Name(_))
        ));
    }

    #[test]
    fn refuses_a_name_taken_all_included() {
        let known = bots(&["po"]);
        assert_eq!(
            add_channel(FILE, &known, "all", &list(&["po"])),
            Err(NewChannelError::Exists("all".into()))
        );
        assert_eq!(
            add_channel("", &known, "all", &list(&["po"])),
            Err(NewChannelError::Exists("all".into())),
            "#all exists without a file too"
        );
        let two = add_channel(FILE, &known, "ops", &list(&["po"])).unwrap();
        assert_eq!(
            add_channel(&two.text, &known, "ops", &list(&["po"])),
            Err(NewChannelError::Exists("ops".into()))
        );
    }

    #[test]
    fn refuses_no_bots_unknown_bots_and_bots_listed_twice() {
        let known = bots(&["po", "qa"]);
        assert_eq!(
            add_channel(FILE, &known, "ops", &[]),
            Err(NewChannelError::NoBots)
        );
        for ghost in ["ghost", "QA", "@qa", ""] {
            assert_eq!(
                add_channel(FILE, &known, "ops", &list(&["qa", ghost])),
                Err(NewChannelError::UnknownBot(ghost.into())),
                "{ghost:?}"
            );
        }
        assert_eq!(
            add_channel(FILE, &known, "ops", &list(&["qa", "po", "qa"])),
            Err(NewChannelError::Repeated("qa".into()))
        );
    }

    #[test]
    fn refuses_to_add_to_a_file_that_doesnt_load() {
        let known = bots(&["po"]);
        for text in [
            "[[channel]\nname = \"x\"",
            "[[channel]]\nname = \"x\"\nmembers = [\"ghost\"]\n",
            "[[channel]]\nname = \"x\"\n[[channel]]\nname = \"x\"\n",
            "[[channel]]\nname = \"x\"\ncolour = \"red\"\n",
            "[[channel]]\nname = \"x\"\n[extra]\n",
        ] {
            assert!(
                matches!(
                    add_channel(text, &known, "ops", &list(&["po"])),
                    Err(NewChannelError::Broken(_))
                ),
                "{text:?}"
            );
        }
    }

    #[test]
    fn refuses_text_that_wouldnt_read_back_with_the_channel() {
        let known = bots(&["po"]);
        // Channels as an inline array load, but a `[[channel]]` table after
        // them is a second definition of the key.
        let inline = "channel = [{ name = \"x\" }]\n";
        read_channels(inline, &known).unwrap();
        assert!(matches!(
            add_channel(inline, &known, "ops", &list(&["po"])),
            Err(NewChannelError::Broken(_))
        ));
    }
}
