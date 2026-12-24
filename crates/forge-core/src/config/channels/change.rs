//! Changing a channel that's in `channels.toml` (spec §6.1, `/channel`):
//! what it's for, and which bots are in it. Only the lines of that
//! channel's own table are rewritten, so the rest of the file keeps its
//! layout and comments, and the new text must read back as the old
//! channels with this one changed and nothing else, or nothing is changed.

use super::{Listed, instructions, quoted, read_channels};
use crate::config::ALL_CHANNEL;
use crate::config::schema::ChannelToml;
use crate::config::{Bot, Issue, Team};
use crate::ids::Slug;
use std::collections::BTreeMap;

/// One change to a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelChange {
    /// What the channel is for; empty takes its instructions away.
    Instructions(String),
    /// Bots to add to it.
    Add(Vec<String>),
    /// Bots to take out of it.
    Remove(Vec<String>),
}

/// Why a channel can't be changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChangeError {
    #[error("there's no channel #{0}")]
    NoChannel(String),
    /// It exists without a table of its own (`#all` in a factory whose
    /// `channels.toml` doesn't list it), or its table can't be found.
    #[error(
        "#{0} has no `[[channel]]` table of its own in channels.toml; add one with its name \
         there first"
    )]
    NoTable(String),
    #[error("the channel's instructions {0}")]
    Instructions(&'static str),
    #[error("name the bots to add or remove")]
    NoBots,
    #[error("there's no bot `{0}` in this factory")]
    UnknownBot(String),
    #[error("`{0}` is listed twice")]
    Repeated(String),
    #[error("{0} is already in #{1}")]
    AlreadyIn(String, String),
    #[error("{0} isn't in #{1}")]
    NotIn(String, String),
    #[error("#{0} would have no bot left")]
    LastBot(String),
    /// `#all` is every bot's (spec §6.1): listing some would leave the
    /// bots added later out of it.
    #[error("every bot is in #all; make a channel of its own for fewer (`/new-channel`)")]
    Everyone,
    /// The lead is in every channel (spec §6.1), so taking it out of one
    /// would change nothing.
    #[error(
        "{0} is the factory's lead, which is in every channel; another bot is the lead once \
         `default_bot` under `[chat]` in forge.toml names it"
    )]
    Lead(String),
    /// `#all` is where every bot and you meet (spec §6.1): it stays.
    #[error("#all is every bot's and stays; only a channel made for some can be removed")]
    AllStays,
    /// A bot's chat is there as long as its bot is.
    #[error("{0} is a bot's chat, there as long as the bot is; only a channel can be removed")]
    BotsChat(String),
    /// `channels.toml` doesn't load, or wouldn't read back as it should.
    #[error("channels.toml can't be changed by Forge ({0}); edit it by hand")]
    Broken(String),
}

/// A channel changed in a `channels.toml` text.
#[derive(Debug, Clone, PartialEq)]
pub struct Changed {
    pub channel: ChannelToml,
    /// The file's whole new text.
    pub text: String,
}

/// Make `change` to the channel `name` in `text`, a `channels.toml`.
pub fn change_channel(
    text: &str,
    team: Team<'_>,
    name: &str,
    change: &ChannelChange,
) -> Result<Changed, ChangeError> {
    let before = read_channels(text, team).map_err(broken)?;
    let Some(at) = before.iter().position(|c| c.name.as_str() == name) else {
        return Err(ChangeError::NoChannel(name.to_string()));
    };
    let channel = changed(&before[at], team, change)?;
    let block = table_of(text, name).ok_or_else(|| ChangeError::NoTable(name.to_string()))?;
    let text = rewritten(text, block, &before[at], &channel);
    let after = read_channels(&text, team).map_err(broken)?;
    let mut expected = before;
    expected[at] = channel.clone();
    if after != expected {
        return Err(ChangeError::Broken(
            "its table for this channel isn't laid out one key a line".into(),
        ));
    }
    Ok(Changed { channel, text })
}

/// `channel` with `change` made, if it can be.
fn changed(
    channel: &ChannelToml,
    team: Team<'_>,
    change: &ChannelChange,
) -> Result<ChannelToml, ChangeError> {
    let mut next = channel.clone();
    match change {
        ChannelChange::Instructions(text) if text.trim().is_empty() => next.instructions = None,
        ChannelChange::Instructions(text) => {
            let kept = instructions(text).map_err(ChangeError::Instructions)?;
            next.instructions = Some(kept.to_string());
        }
        ChannelChange::Add(bots) => {
            let bots = listed(team.bots, bots)?;
            // A channel that lists nobody has every bot already.
            if let Some(bot) = bots.iter().find(|b| team.is_in(channel, b.as_str())) {
                return Err(ChangeError::AlreadyIn(
                    bot.to_string(),
                    channel.name.to_string(),
                ));
            }
            next.members.extend(bots);
        }
        ChannelChange::Remove(bots) => {
            let bots = listed(team.bots, bots)?;
            if channel.name.as_str() == ALL_CHANNEL {
                return Err(ChangeError::Everyone);
            }
            if let Some(lead) = team.lead.filter(|lead| bots.contains(lead)) {
                return Err(ChangeError::Lead(lead.to_string()));
            }
            // Taking a bot out of a channel with every bot lists the rest.
            let mut members = if channel.members.is_empty() {
                team.bots.keys().cloned().collect()
            } else {
                channel.members.clone()
            };
            if let Some(bot) = bots.iter().find(|b| !members.contains(b)) {
                return Err(ChangeError::NotIn(
                    bot.to_string(),
                    channel.name.to_string(),
                ));
            }
            members.retain(|m| !bots.contains(m));
            if members.is_empty() {
                return Err(ChangeError::LastBot(channel.name.to_string()));
            }
            // A default bot that leaves takes its line with it: the lead
            // answers there from then on (spec §6.2).
            if next.default_bot.as_ref().is_some_and(|d| bots.contains(d)) {
                next.default_bot = None;
            }
            next.members = members;
        }
    }
    Ok(next)
}

/// The listed bots as ids ([`super::listed`]).
fn listed(known: &BTreeMap<Slug, Bot>, bots: &[String]) -> Result<Vec<Slug>, ChangeError> {
    super::listed(known, bots).map_err(|e| match e {
        Listed::None => ChangeError::NoBots,
        Listed::Unknown(bot) => ChangeError::UnknownBot(bot),
        Listed::Twice(bot) => ChangeError::Repeated(bot),
    })
}

/// The lines of the `[[channel]]` table whose name is `name`: from its
/// header to the line before the next table's header.
pub(super) fn table_of(text: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let lines: Vec<&str> = text.lines().collect();
    let header = |line: &str| line.trim_start().starts_with('[');
    let starts: Vec<usize> = (0..lines.len()).filter(|i| header(lines[*i])).collect();
    for (n, start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(lines.len());
        // Read the table by itself, as TOML, to see whose it is.
        let alone = lines[*start..end].join("\n");
        let Ok(file) = toml::from_str::<toml::Table>(&alone) else {
            continue;
        };
        let named = file
            .get("channel")
            .and_then(|c| c.as_array())
            .and_then(|tables| tables.first())
            .and_then(|table| table.get("name"))
            .and_then(|n| n.as_str());
        if named == Some(name) {
            return Some(*start..end);
        }
    }
    None
}

/// `text` with the keys that differ between `old` and `new` written anew
/// in the table at `block`.
fn rewritten(
    text: &str,
    block: std::ops::Range<usize>,
    old: &ChannelToml,
    new: &ChannelToml,
) -> String {
    let mut set: Vec<(&str, Option<String>)> = Vec::new();
    if old.members != new.members {
        let members: Vec<String> = new.members.iter().map(|m| format!("\"{m}\"")).collect();
        set.push(("members", Some(format!("[{}]", members.join(", ")))));
    }
    if old.default_bot != new.default_bot {
        let bot = new.default_bot.as_ref().map(|b| format!("\"{b}\""));
        set.push(("default_bot", bot));
    }
    if old.instructions != new.instructions {
        set.push(("instructions", new.instructions.as_deref().map(quoted)));
    }
    let sets = |line: &str, key: &str| {
        line.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let lines: Vec<&str> = text.lines().collect();
    // A key's new line stands where its old one stood; a key the table
    // didn't have follows its last line that sets something (a comment
    // after that may belong to the next table).
    let mut table: Vec<String> = Vec::new();
    let mut placed: Vec<&str> = Vec::new();
    for line in &lines[block.clone()] {
        match set.iter().find(|(key, _)| sets(line, key)) {
            Some((key, value)) => {
                if let (Some(value), false) = (value, placed.contains(key)) {
                    table.push(format!("{key} = {value}"));
                }
                placed.push(key);
            }
            None => table.push((*line).to_string()),
        }
    }
    let last = table
        .iter()
        .rposition(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map_or(0, |at| at + 1);
    let added: Vec<String> = set
        .iter()
        .filter(|(key, _)| !placed.contains(key))
        .filter_map(|(key, value)| Some(format!("{key} = {}", value.as_ref()?)))
        .collect();
    table.splice(last..last, added);
    let mut out: Vec<String> = lines[..block.start]
        .iter()
        .map(ToString::to_string)
        .collect();
    out.extend(table);
    out.extend(lines[block.end..].iter().map(ToString::to_string));
    let nl = super::line_end(text);
    let mut out = out.join(nl);
    out.push_str(nl);
    out
}

/// The first problem of a file that doesn't load.
pub(super) fn broken(issues: Vec<Issue>) -> ChangeError {
    let first = issues
        .into_iter()
        .next()
        .map_or_else(|| "unknown problem".into(), |i| i.message);
    ChangeError::Broken(first)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{bots, list, no_lead};
    use super::*;

    const FILE: &str = "# Who talks where.\n[[channel]]\nname = \"all\"\ndefault_bot = \"po\"\n\n\
                        [[channel]]   # the ops room\nname = \"ops\"\nmembers = [\"ops\", \"qa\"]\n\
                        default_bot = \"ops\"\n\n# Wins, weekly.\n[[channel]]\nname = \"wins\"\n\
                        members = [\"po\"]\n";

    fn known() -> BTreeMap<Slug, Bot> {
        bots(&["po", "ops", "qa"])
    }

    fn change_channel(
        text: &str,
        known: &BTreeMap<Slug, Bot>,
        name: &str,
        change: &ChannelChange,
    ) -> Result<Changed, ChangeError> {
        super::change_channel(text, no_lead(known), name, change)
    }

    fn change(name: &str, change: &ChannelChange) -> Result<Changed, ChangeError> {
        change_channel(FILE, &known(), name, change)
    }

    /// Listed or not, alone or with others, it's in every channel.
    #[test]
    fn the_lead_isnt_taken_out_of_a_channel_nor_added_to_one() {
        let known = known();
        let po = Slug::new("po").unwrap();
        let team = Team {
            bots: &known,
            lead: Some(&po),
        };
        let everyone = format!("{FILE}\n[[channel]]\nname = \"open\"\n");
        let change = |name: &str, change: &ChannelChange| {
            super::change_channel(&everyone, team, name, change)
        };
        let remove = |bots: &[&str]| ChannelChange::Remove(list(bots));
        for (name, bots) in [
            ("ops", &["po"][..]),
            ("ops", &["qa", "po"]),
            ("wins", &["po"]),
            ("open", &["po"]),
        ] {
            assert_eq!(
                change(name, &remove(bots)),
                Err(ChangeError::Lead("po".into())),
                "{name}: {bots:?}"
            );
        }
        assert_eq!(change("all", &remove(&["po"])), Err(ChangeError::Everyone));
        assert_eq!(
            change("ops", &ChannelChange::Add(list(&["po"]))),
            Err(ChangeError::AlreadyIn("po".into(), "ops".into()))
        );
        // The others go, and a list with nobody on it would be every bot.
        let left = change("ops", &remove(&["ops"])).unwrap();
        assert_eq!(left.channel.members.len(), 1);
        assert_eq!(
            change("ops", &remove(&["ops", "qa"])),
            Err(ChangeError::LastBot("ops".into()))
        );
    }

    fn about(text: &str) -> ChannelChange {
        ChannelChange::Instructions(text.into())
    }

    #[test]
    fn instructions_are_set_replaced_and_taken_away_in_the_channels_own_table() {
        let set = change("ops", &about(" Incidents: what broke, who's on it. ")).unwrap();
        assert_eq!(
            set.text,
            FILE.replace(
                "default_bot = \"ops\"\n",
                "default_bot = \"ops\"\ninstructions = \"Incidents: what broke, who's on it.\"\n"
            ),
            "one line added, everything else as it was"
        );
        let again = change_channel(&set.text, &known(), "ops", &about("Only incidents.")).unwrap();
        assert_eq!(again.text.matches("instructions").count(), 1, "replaced");
        assert_eq!(
            again.channel.instructions.as_deref(),
            Some("Only incidents.")
        );
        let gone = change_channel(&again.text, &known(), "ops", &about("  ")).unwrap();
        assert_eq!(gone.text, FILE, "taken away, the file is as it was");
        // The last table, and the first.
        let last = change("wins", &about("Once a week every bot reports its wins.")).unwrap();
        assert!(last.text.ends_with(
            "members = [\"po\"]\ninstructions = \"Once a week every bot reports its wins.\"\n"
        ));
        let first = change("all", &about("Anything.")).unwrap();
        assert!(first.text.contains(
            "default_bot = \"po\"\ninstructions = \"Anything.\"\n\n[[channel]]   # the ops room"
        ));
    }

    #[test]
    fn bots_are_added_and_removed_and_a_default_that_left_is_gone() {
        let added = change("wins", &ChannelChange::Add(list(&["qa", "ops"]))).unwrap();
        assert!(
            added
                .text
                .ends_with("name = \"wins\"\nmembers = [\"po\", \"qa\", \"ops\"]\n")
        );
        let removed = change("ops", &ChannelChange::Remove(list(&["ops"]))).unwrap();
        assert_eq!(
            (
                removed.channel.members.len(),
                removed.channel.default_bot.as_ref().map(Slug::as_str)
            ),
            (1, None),
            "the lead answers there now"
        );
        assert!(
            removed
                .text
                .contains("name = \"ops\"\nmembers = [\"qa\"]\n\n"),
            "{}",
            removed.text
        );
    }

    #[test]
    fn a_file_with_crlf_line_ends_keeps_them() {
        let crlf = FILE.replace('\n', "\r\n");
        let set = change_channel(&crlf, &known(), "ops", &about("Incidents.")).unwrap();
        assert_eq!(
            set.text,
            change("ops", &about("Incidents."))
                .unwrap()
                .text
                .replace('\n', "\r\n")
        );
        let added =
            super::super::add_channel(&crlf, no_lead(&known()), "night", &list(&["qa"]), None)
                .unwrap();
        assert!(
            !added.text.replace("\r\n", "").contains('\n'),
            "{:?}",
            added.text
        );
    }

    #[test]
    fn refuses_changes_that_dont_fit_the_channel() {
        let add = |bots: &[&str]| ChannelChange::Add(list(bots));
        let remove = |bots: &[&str]| ChannelChange::Remove(list(bots));
        let no = |e: ChangeError| Err::<Changed, _>(e);
        assert_eq!(
            change("nope", &about("x")),
            no(ChangeError::NoChannel("nope".into()))
        );
        assert_eq!(
            change("@po", &about("x")),
            no(ChangeError::NoChannel("@po".into())),
            "not a bot's chat"
        );
        assert_eq!(change("ops", &add(&[])), no(ChangeError::NoBots));
        assert_eq!(change("ops", &remove(&[])), no(ChangeError::NoBots));
        for ghost in ["ghost", "QA", "@qa", ""] {
            assert_eq!(
                change("ops", &add(&[ghost])),
                no(ChangeError::UnknownBot(ghost.into()))
            );
            assert_eq!(
                change("ops", &remove(&[ghost])),
                no(ChangeError::UnknownBot(ghost.into()))
            );
        }
        assert_eq!(
            change("wins", &add(&["qa", "qa"])),
            no(ChangeError::Repeated("qa".into()))
        );
        assert_eq!(
            change("ops", &add(&["qa"])),
            no(ChangeError::AlreadyIn("qa".into(), "ops".into()))
        );
        assert_eq!(
            change("all", &add(&["qa"])),
            no(ChangeError::AlreadyIn("qa".into(), "all".into())),
            "a channel that lists nobody has every bot"
        );
        assert_eq!(
            change("wins", &remove(&["qa"])),
            no(ChangeError::NotIn("qa".into(), "wins".into()))
        );
        assert_eq!(
            change("wins", &remove(&["po"])),
            no(ChangeError::LastBot("wins".into()))
        );
        assert_eq!(
            change("ops", &remove(&["ops", "qa"])),
            no(ChangeError::LastBot("ops".into()))
        );
        for bots in [&["qa"][..], &["po", "ops", "qa"]] {
            assert_eq!(
                change("all", &remove(bots)),
                no(ChangeError::Everyone),
                "#all stays every bot's"
            );
        }
    }

    #[test]
    fn refuses_instructions_that_arent_one_short_paragraph_of_plain_text() {
        let long = "a".repeat(super::super::MAX_INSTRUCTIONS + 1);
        for bad in [
            long.as_str(),
            "one\ntwo",
            "\u{1b}[2J",
            "\"\n[[channel]]\nname = \"sneaky\"",
            "back\u{202E}wards",
        ] {
            assert!(
                matches!(
                    change("ops", &about(bad)),
                    Err(ChangeError::Instructions(_))
                ),
                "{bad:?}"
            );
        }
        let toml = r#""] [[channel]] name = "sneaky" members = ["#;
        let set = change("ops", &about(toml)).unwrap();
        let read = read_channels(&set.text, no_lead(&known())).unwrap();
        assert_eq!(read.len(), 3, "nothing sneaked in");
        assert_eq!(read[1].instructions.as_deref(), Some(toml));
    }

    #[test]
    fn refuses_a_file_it_cant_change_line_by_line_and_leaves_it() {
        // #all without a table of its own.
        let implicit = "[[channel]]\nname = \"ops\"\nmembers = [\"ops\"]\n";
        assert_eq!(
            change_channel(implicit, &known(), "all", &about("x")),
            Err(ChangeError::NoTable("all".into()))
        );
        assert_eq!(
            change_channel("", &known(), "all", &about("x")),
            Err(ChangeError::NoTable("all".into()))
        );
        // Channels as an inline array, members over several lines, a
        // multi-line string: none is one key a line.
        for (text, change) in [
            (
                "channel = [{ name = \"ops\", members = [\"ops\"] }]\n",
                about("x"),
            ),
            (
                "[[channel]]\nname = \"ops\"\nmembers = [\n  \"ops\",\n  \"qa\",\n]\n",
                ChannelChange::Add(list(&["po"])),
            ),
            (
                "[[channel]]\nname = \"ops\"\ninstructions = \"\"\"\nold\"\"\"\n",
                about("new"),
            ),
        ] {
            let got = change_channel(text, &known(), "ops", &change);
            assert!(
                matches!(got, Err(ChangeError::Broken(_) | ChangeError::NoTable(_))),
                "{text:?}: {got:?}"
            );
        }
        // A file that doesn't load isn't touched.
        for text in [
            "[[channel]\nname = \"ops\"",
            "[[channel]]\nname = \"ops\"\nmembers = [\"ghost\"]\n",
        ] {
            assert!(matches!(
                change_channel(text, &known(), "ops", &about("x")),
                Err(ChangeError::Broken(_))
            ));
        }
    }

    #[test]
    fn a_table_is_found_by_its_name_whatever_surrounds_it() {
        let text = "[other]\nname = \"ops\"\n\n[[channel]]\nname = 'ops' # literal\nmembers = [\"ops\"]\n\n[[channel]]\nname = \"ops2\"\n";
        let known = known();
        // `[other]` isn't a channels.toml key, so this file doesn't load;
        // the search itself is what's checked here.
        assert_eq!(table_of(text, "ops"), Some(3..7));
        assert_eq!(table_of(text, "ops2"), Some(7..9));
        assert_eq!(table_of(text, "op"), None);
        let file = "[[channel]]\nname = 'ops' # literal\nmembers = [\"ops\"]\n";
        let set = change_channel(file, &known, "ops", &about("x")).unwrap();
        assert_eq!(set.text, format!("{file}instructions = \"x\"\n"));
    }
}
