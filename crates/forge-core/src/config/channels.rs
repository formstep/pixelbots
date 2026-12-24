//! The channels of `channels.toml` texts, the factory's and its templates',
//! and the checks loading makes on them. Adding a channel (spec §6.1,
//! `/new-channel`): the checks, and the file's new text with the channel
//! appended, so what was there keeps its layout and comments. Reading the
//! files from disk is the loader's; writing one is the daemon's. Changing a
//! channel that's there (its instructions, its bots) is in `change`, and
//! taking one out in `remove`.

mod change;
mod remove;

pub use change::{ChangeError, Changed, ChannelChange, change_channel};
pub use remove::{Removed, remove_channel};

use super::load::{Issues, parse};
use super::schema::{ChannelToml, ChannelsToml};
use super::{ALL_CHANNEL, Bot, Issue, Team};
use crate::ids::Slug;
use crate::text::{Lines, unseen};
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
    #[error("name its bots too")]
    NoBots,
    #[error("there's no bot `{0}` in this factory")]
    UnknownBot(String),
    #[error("`{0}` is listed twice")]
    Repeated(String),
    /// `channels.toml` as it is doesn't load; nothing is added to it.
    #[error("channels.toml doesn't load as it is ({0}); fix it first")]
    Broken(String),
    #[error("the channel's instructions {0}")]
    Instructions(&'static str),
}

/// The longest a channel's instructions get, in characters: a line or two
/// that every run in the channel reads.
pub const MAX_INSTRUCTIONS: usize = 500;

/// A channel's instructions as they're kept: one paragraph of plain text,
/// trimmed. Why not, otherwise, to follow `the channel's instructions`.
pub fn instructions(text: &str) -> Result<&str, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("are empty");
    }
    if text.chars().count() > MAX_INSTRUCTIONS {
        return Err("are longer than 500 characters; say what the channel is for in a line or two");
    }
    // One paragraph: no line breaks, tabs, escape sequences, or characters
    // that hide or reorder text.
    if unseen(text, Lines::One).is_some() {
        return Err(
            "must be one paragraph of plain text, without line breaks or control characters",
        );
    }
    Ok(text)
}

/// The channels a `channels.toml` text holds, checked as loading checks
/// them against `team` (`#all` included); every problem otherwise.
pub(super) fn read_channels(text: &str, team: Team<'_>) -> Result<Vec<ChannelToml>, Vec<Issue>> {
    let mut issues = Issues::default();
    let file: ChannelsToml = parse("channels.toml", text, &mut issues).unwrap_or_default();
    let channels = check_channels(vec![(None, file)], team, &mut issues);
    issues.into_result(channels)
}

/// The channels of `files`, each a `channels.toml` by the installed
/// template it's of: the factory's first, then each template's. A channel
/// a later file names again is refused there (ADR 21), as is a template's
/// `#all`, which is the factory's.
pub(super) fn check_channels(
    files: Vec<(Option<Slug>, ChannelsToml)>,
    team: Team<'_>,
    issues: &mut Issues,
) -> Vec<ChannelToml> {
    let mut seen = BTreeMap::<Slug, String>::new();
    let mut channels = Vec::new();
    for (template, file) in files {
        for ch in file.channels {
            let ch = ChannelToml {
                template: template.clone(),
                ..ch
            };
            let rel = ch.file();
            let rel = rel.as_str();
            if template.is_some() && ch.name.as_str() == ALL_CHANNEL {
                issues.push(
                    rel,
                    "#all is the factory's: a template's channels are its own",
                );
                continue;
            }
            if let Some(first) = seen.get(&ch.name) {
                let said = if first == rel {
                    format!("channel `{}` is defined twice", ch.name)
                } else {
                    format!("channel `{}` is also in {first}: rename this one", ch.name)
                };
                issues.push(rel, said);
                continue;
            }
            seen.insert(ch.name.clone(), rel.to_string());
            check_channel(rel, &ch, team, issues);
            channels.push(ch);
        }
    }
    if !seen.keys().any(|n| n.as_str() == ALL_CHANNEL) {
        let all = Slug::new(ALL_CHANNEL).expect("`all` is a valid slug");
        channels.insert(
            0,
            ChannelToml {
                name: all,
                members: Vec::new(),
                default_bot: None,
                instructions: None,
                template: None,
            },
        );
    }
    channels
}

/// One channel's problems, as `rel` defines it.
fn check_channel(rel: &str, ch: &ChannelToml, team: Team<'_>, issues: &mut Issues) {
    if ch.name.as_str() == ALL_CHANNEL && !ch.members.is_empty() {
        issues.push(
            rel,
            "#all is every bot's: it lists no members; make a channel of its own for fewer",
        );
    }
    for m in &ch.members {
        if !team.bots.contains_key(m) {
            issues.push(
                rel,
                format!("#{}: member `{m}` isn't a bot in bots/", ch.name),
            );
        }
    }
    if let Some(d) = &ch.default_bot {
        if !team.bots.contains_key(d) {
            issues.push(
                rel,
                format!("#{}: default_bot `{d}` isn't a bot in bots/", ch.name),
            );
        } else if !team.is_in(ch, d.as_str()) {
            issues.push(
                rel,
                format!("#{}: default_bot `{d}` must be a member", ch.name),
            );
        }
    }
    if let Some(Err(why)) = ch.instructions.as_deref().map(instructions) {
        issues.push(rel, format!("#{}: its instructions {why}", ch.name));
    }
}

/// A channel added to a `channels.toml` text.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub channel: ChannelToml,
    /// The file's whole new text.
    pub text: String,
}

/// Add the channel `name` to `text`, a `channels.toml` (empty if there's
/// none), with `bots` as its members: each one of `team`, listed once.
///
/// It gets no default bot, so the lead answers there (spec §6.2).
///
/// `about` is what the channel is for, if you said.
pub fn add_channel(
    text: &str,
    team: Team<'_>,
    name: &str,
    bots: &[String],
    about: Option<&str>,
) -> Result<Added, NewChannelError> {
    let name = Slug::new(name).map_err(|_bad| NewChannelError::Name(name.to_string()))?;
    let members = members(team.bots, bots)?;
    let about = about
        .map(instructions)
        .transpose()
        .map_err(NewChannelError::Instructions)?;
    let before = read_channels(text, team).map_err(broken)?;
    if before.iter().any(|c| c.name == name) {
        return Err(NewChannelError::Exists(name.to_string()));
    }
    let channel = ChannelToml {
        default_bot: None,
        name,
        members,
        instructions: about.map(String::from),
        template: None,
    };
    let text = appended(text, &channel);
    // The file must read back as it was, plus this channel and nothing else.
    let after = read_channels(&text, team).map_err(broken)?;
    let mut expected = before;
    expected.push(channel.clone());
    if after != expected {
        return Err(NewChannelError::Broken(
            "it doesn't read back as it was with the channel added".into(),
        ));
    }
    Ok(Added { channel, text })
}

/// Why a list of bots isn't one.
enum Listed {
    None,
    Unknown(String),
    Twice(String),
}

/// The listed bots as ids: at least one, each a bot of `known`, once.
fn listed(known: &BTreeMap<Slug, Bot>, bots: &[String]) -> Result<Vec<Slug>, Listed> {
    if bots.is_empty() {
        return Err(Listed::None);
    }
    let mut ids: Vec<Slug> = Vec::with_capacity(bots.len());
    for bot in bots {
        let Some((id, _)) = known.get_key_value(bot.as_str()) else {
            return Err(Listed::Unknown(bot.clone()));
        };
        if ids.contains(id) {
            return Err(Listed::Twice(bot.clone()));
        }
        ids.push(id.clone());
    }
    Ok(ids)
}

/// The listed bots as members of a new channel ([`listed`]).
fn members(known: &BTreeMap<Slug, Bot>, bots: &[String]) -> Result<Vec<Slug>, NewChannelError> {
    listed(known, bots).map_err(|e| match e {
        Listed::None => NewChannelError::NoBots,
        Listed::Unknown(bot) => NewChannelError::UnknownBot(bot),
        Listed::Twice(bot) => NewChannelError::Repeated(bot),
    })
}

/// The line end a file uses: `\r\n` if its lines end so, else `\n`.
fn line_end(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// `text` with the channel's table after it, in the file's line ends. A
/// new channel has no default bot (spec §6.2). Every value but the
/// instructions is a [`Slug`], so it needs no escaping.
fn appended(text: &str, channel: &ChannelToml) -> String {
    let nl = line_end(text);
    let mut out = text.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push_str(nl);
        }
        out.push_str(nl);
    }
    let members: Vec<String> = channel.members.iter().map(|m| format!("\"{m}\"")).collect();
    let _ = write!(
        out,
        "[[channel]]{nl}name = \"{}\"{nl}members = [{}]{nl}",
        channel.name,
        members.join(", ")
    );
    if let Some(about) = &channel.instructions {
        let _ = write!(out, "instructions = {}{nl}", quoted(about));
    }
    out
}

/// `text` as a TOML basic string. [`instructions`] let no control
/// character through, so the quote and the backslash are all there is to
/// escape.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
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

    pub(super) fn bots(ids: &[&str]) -> BTreeMap<Slug, Bot> {
        ids.iter()
            .map(|id| {
                let toml = format!("[bot]\nid = \"{id}\"\nname = \"{id}\"\n");
                let config: BotToml = toml::from_str(&toml).unwrap();
                let bot = Bot {
                    config,
                    system_prompt: String::new(),
                    skills: Vec::new(),
                    template: None,
                };
                (Slug::new(*id).unwrap(), bot)
            })
            .collect()
    }

    /// `known` as a factory without a lead has them.
    pub(super) fn no_lead(known: &BTreeMap<Slug, Bot>) -> Team<'_> {
        Team {
            bots: known,
            lead: None,
        }
    }

    fn read_channels(
        text: &str,
        known: &BTreeMap<Slug, Bot>,
    ) -> Result<Vec<ChannelToml>, Vec<Issue>> {
        super::read_channels(text, no_lead(known))
    }

    fn add_channel(
        text: &str,
        known: &BTreeMap<Slug, Bot>,
        name: &str,
        bots: &[String],
        about: Option<&str>,
    ) -> Result<Added, NewChannelError> {
        super::add_channel(text, no_lead(known), name, bots, about)
    }

    /// A channel added without saying what it's for.
    fn add(
        text: &str,
        known: &BTreeMap<Slug, Bot>,
        name: &str,
        bots: &[String],
    ) -> Result<Added, NewChannelError> {
        add_channel(text, known, name, bots, None)
    }

    pub(super) fn list(bots: &[&str]) -> Vec<String> {
        bots.iter().map(ToString::to_string).collect()
    }

    pub(super) const FILE: &str =
        "# Who talks where.\n[[channel]]\nname = \"all\"\ndefault_bot = \"po\"";

    #[test]
    fn a_channel_is_appended_with_its_bots_and_no_default() {
        let known = bots(&["po", "ops", "qa"]);
        let added = add(FILE, &known, "ops-room", &list(&["ops", "qa"])).unwrap();
        assert_eq!(
            added.text,
            "# Who talks where.\n[[channel]]\nname = \"all\"\ndefault_bot = \"po\"\n\n\
             [[channel]]\nname = \"ops-room\"\nmembers = [\"ops\", \"qa\"]\n",
            "a default_bot above stays as it was"
        );
        assert_eq!(added.channel.default_bot, None, "the lead answers");

        let fresh = add("", &known, "qa", &list(&["qa"])).unwrap();
        assert_eq!(
            fresh.text, "[[channel]]\nname = \"qa\"\nmembers = [\"qa\"]\n",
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
            "[factory]\nid = \"acme\"\nname = \"ACME\"\nschema_version = 3\n",
        );
        write(
            "bots/developer/bot.toml",
            "[bot]\nid = \"developer\"\nname = \"Dev\"\n",
        );
        write("bots/developer/system.md", "Fix things.");
        write("channels.toml", FILE.replace("po", "developer").as_str());
        let factory = load_factory(dir.path()).unwrap();
        let text = std::fs::read_to_string(dir.path().join("channels.toml")).unwrap();
        let added = add(&text, &factory.bots, "night", &list(&["developer"])).unwrap();
        write("channels.toml", &added.text);
        let loaded = load_factory(dir.path()).unwrap();
        assert_eq!(loaded.channel("night"), Some(&added.channel));
        assert_eq!(loaded.default_bot_for("night"), None, "no lead, no default");
        let own = loaded.default_bot_for("all").map(Slug::as_str);
        assert_eq!(own, Some("developer"), "a channel's own needs no lead");
        let members: Vec<&str> = loaded
            .members_of("night")
            .into_iter()
            .map(Slug::as_str)
            .collect();
        assert_eq!(members, ["developer"]);
    }

    /// Any other bot has to be listed to answer there.
    #[test]
    fn the_lead_may_be_a_channels_default_bot_without_being_listed() {
        let known = bots(&["po", "ops", "qa"]);
        let po = Slug::new("po").unwrap();
        let team = Team {
            bots: &known,
            lead: Some(&po),
        };
        let text = |default: &str| {
            format!("[[channel]]\nname = \"x\"\nmembers = [\"ops\"]\ndefault_bot = \"{default}\"\n")
        };
        super::read_channels(&text("po"), team).unwrap();
        let issues = super::read_channels(&text("qa"), team).unwrap_err();
        assert_eq!(issues[0].message, "#x: default_bot `qa` must be a member");
    }

    #[test]
    fn refuses_a_name_that_isnt_a_slug() {
        let known = bots(&["po"]);
        for name in [
            "", "Ops", "ops room", "#ops", "@po", "-ops", "ops-", "ops/x", "öps",
            // Digits only would read as a card: `#62` is card 62.
            "62", "6-2",
        ] {
            assert_eq!(
                add(FILE, &known, name, &list(&["po"])),
                Err(NewChannelError::Name(name.into())),
                "{name:?}"
            );
        }
        let long = "a".repeat(64);
        assert!(matches!(
            add(FILE, &known, &long, &list(&["po"])),
            Err(NewChannelError::Name(_))
        ));
    }

    #[test]
    fn refuses_a_name_taken_all_included() {
        let known = bots(&["po"]);
        assert_eq!(
            add(FILE, &known, "all", &list(&["po"])),
            Err(NewChannelError::Exists("all".into()))
        );
        assert_eq!(
            add("", &known, "all", &list(&["po"])),
            Err(NewChannelError::Exists("all".into())),
            "#all exists without a file too"
        );
        let two = add(FILE, &known, "ops", &list(&["po"])).unwrap();
        assert_eq!(
            add(&two.text, &known, "ops", &list(&["po"])),
            Err(NewChannelError::Exists("ops".into()))
        );
    }

    #[test]
    fn refuses_no_bots_unknown_bots_and_bots_listed_twice() {
        let known = bots(&["po", "qa"]);
        assert_eq!(add(FILE, &known, "ops", &[]), Err(NewChannelError::NoBots));
        for ghost in ["ghost", "QA", "@qa", ""] {
            assert_eq!(
                add(FILE, &known, "ops", &list(&["qa", ghost])),
                Err(NewChannelError::UnknownBot(ghost.into())),
                "{ghost:?}"
            );
        }
        assert_eq!(
            add(FILE, &known, "ops", &list(&["qa", "po", "qa"])),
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
                    add(text, &known, "ops", &list(&["po"])),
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
            add(inline, &known, "ops", &list(&["po"])),
            Err(NewChannelError::Broken(_))
        ));
    }

    #[test]
    fn a_channel_keeps_what_it_is_for_escaped_as_toml() {
        let known = bots(&["po", "qa"]);
        let about = r#"  Once a week every bot reports its "wins" \ losses  "#;
        let added = add_channel(FILE, &known, "friday-wins", &list(&["qa"]), Some(about)).unwrap();
        assert!(
            added.text.ends_with(
                "members = [\"qa\"]\ninstructions = \"Once a week every bot reports its \
                 \\\"wins\\\" \\\\ losses\"\n"
            ),
            "{}",
            added.text
        );
        assert_eq!(
            added.channel.instructions.as_deref(),
            Some(r#"Once a week every bot reports its "wins" \ losses"#),
            "trimmed, and read back as written"
        );
    }

    #[test]
    fn refuses_instructions_that_arent_one_short_paragraph_of_plain_text() {
        let known = bots(&["po"]);
        let long = "a".repeat(MAX_INSTRUCTIONS + 1);
        for bad in [
            "",
            "   ",
            long.as_str(),
            "line one\nline two",
            "a\ttab",
            "clear \u{1b}[2J the screen",
            "\"\n[[channel]]\nname = \"sneaky\"",
            "back\u{202E}wards",
            "zero\u{200B}width",
            "tag\u{E0041}letters",
            "soft\u{00AD}hyphen",
            "nul\0",
        ] {
            assert!(
                matches!(
                    add_channel(FILE, &known, "ops", &list(&["po"]), Some(bad)),
                    Err(NewChannelError::Instructions(_))
                ),
                "{bad:?}"
            );
        }
        let most = "a".repeat(MAX_INSTRUCTIONS);
        add_channel(FILE, &known, "ops", &list(&["po"]), Some(&most)).unwrap();
        // Text that looks like TOML is only text.
        let toml = r#""] [[channel]] name = "sneaky" members = ["#;
        let added = add_channel(FILE, &known, "ops", &list(&["po"]), Some(toml)).unwrap();
        let read = read_channels(&added.text, &known).unwrap();
        assert_eq!(read.len(), 2, "all and ops, nothing sneaked in");
        assert_eq!(read[1].instructions.as_deref(), Some(toml));
    }

    #[test]
    fn a_file_whose_instructions_break_the_rules_doesnt_load() {
        let known = bots(&["po"]);
        let text = "[[channel]]\nname = \"x\"\ninstructions = \"a\\nb\"\n";
        let issues = read_channels(text, &known).unwrap_err();
        assert!(
            issues[0]
                .message
                .contains("#x: its instructions must be one paragraph"),
            "{issues:?}"
        );
    }
}
