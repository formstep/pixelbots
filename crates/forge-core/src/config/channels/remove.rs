//! Taking a channel out of `channels.toml` (spec §4.1, `/remove-channel`):
//! the lines of its own table go, from its header to its last key, and the
//! rest of the file keeps its layout and comments. A comment above the
//! table stays, as Forge can't tell whose it is. The new text must read
//! back as the old channels without this one, or nothing is changed.
//! `#all` and a bot's chat stay; what else keeps a channel (a routine
//! that posts there) is the daemon's to check, with the whole factory.

use super::change::{ChangeError, broken, table_of};
use super::read_channels;
use crate::chat::Place;
use crate::config::schema::ChannelToml;
use crate::config::{ALL_CHANNEL, Team};

/// A channel taken out of a `channels.toml` text.
#[derive(Debug, Clone, PartialEq)]
pub struct Removed {
    /// The channel as it was.
    pub channel: ChannelToml,
    /// The file's whole new text.
    pub text: String,
}

/// Take the channel `name` out of `text`, a `channels.toml`.
pub fn remove_channel(text: &str, team: Team<'_>, name: &str) -> Result<Removed, ChangeError> {
    if let Some(Place::Bot(_)) = Place::read(name) {
        return Err(ChangeError::BotsChat(name.to_string()));
    }
    if name == ALL_CHANNEL {
        return Err(ChangeError::AllStays);
    }
    let mut expected = read_channels(text, team).map_err(broken)?;
    let Some(at) = expected.iter().position(|c| c.name.as_str() == name) else {
        return Err(ChangeError::NoChannel(name.to_string()));
    };
    let block = table_of(text, name).ok_or_else(|| ChangeError::NoTable(name.to_string()))?;
    let text = cut(text, block);
    let after = read_channels(&text, team).map_err(broken)?;
    let channel = expected.remove(at);
    if after != expected {
        return Err(ChangeError::Broken(
            "its table for this channel isn't one `[[channel]]` table of its own".into(),
        ));
    }
    Ok(Removed { channel, text })
}

/// `text` without the table at `block`: its header to its last line that
/// sets something (a comment after that may belong to the next table),
/// and the blank lines that would be left doubled, or at the end.
fn cut(text: &str, block: std::ops::Range<usize>) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let blank = |at: usize| lines[at].trim().is_empty();
    let mut end = (block.start..block.end)
        .rfind(|at| !blank(*at) && !lines[*at].trim_start().starts_with('#'))
        .map_or(block.start + 1, |at| at + 1);
    let mut start = block.start;
    if start == 0 || blank(start - 1) {
        while end < lines.len() && blank(end) {
            end += 1;
        }
    }
    if end == lines.len() {
        while start > 0 && blank(start - 1) {
            start -= 1;
        }
    }
    let kept: Vec<&str> = lines[..start]
        .iter()
        .chain(&lines[end..])
        .copied()
        .collect();
    if kept.is_empty() {
        return String::new();
    }
    let nl = super::line_end(text);
    let mut out = kept.join(nl);
    out.push_str(nl);
    out
}

#[cfg(test)]
mod tests {
    use super::super::tests::{bots, no_lead};
    use super::*;
    use crate::config::Bot;
    use crate::ids::Slug;
    use std::collections::BTreeMap;

    const FILE: &str = "# Who talks where.\n[[channel]]\nname = \"all\"\ndefault_bot = \"po\"\n\n\
                        [[channel]]   # the ops room\nname = \"ops\"\nmembers = [\"ops\", \"qa\"]\n\
                        # on call: ops\ndefault_bot = \"ops\"\n\n# Wins, weekly.\n[[channel]]\n\
                        name = \"wins\"\nmembers = [\"po\"]\n";

    fn known() -> BTreeMap<Slug, Bot> {
        bots(&["po", "ops", "qa"])
    }

    fn remove_channel(
        text: &str,
        known: &BTreeMap<Slug, Bot>,
        name: &str,
    ) -> Result<Removed, ChangeError> {
        super::remove_channel(text, no_lead(known), name)
    }

    fn remove(name: &str) -> Result<Removed, ChangeError> {
        remove_channel(FILE, &known(), name)
    }

    #[test]
    fn a_channels_own_table_goes_and_the_rest_stays_as_it_was() {
        let ops = remove("ops").unwrap();
        assert_eq!(
            ops.text,
            "# Who talks where.\n[[channel]]\nname = \"all\"\ndefault_bot = \"po\"\n\n\
             # Wins, weekly.\n[[channel]]\nname = \"wins\"\nmembers = [\"po\"]\n",
            "its lines and a blank one go; the next table's comment stays"
        );
        assert_eq!(ops.channel.name.as_str(), "ops");
        assert_eq!(ops.channel.members.len(), 2, "as it was");
        let wins = remove("wins").unwrap();
        assert_eq!(
            wins.text,
            FILE.replace("[[channel]]\nname = \"wins\"\nmembers = [\"po\"]\n", ""),
            "the last: a comment above stays, as Forge can't tell whose it is"
        );
        let both = remove_channel(&ops.text, &known(), "wins").unwrap();
        assert_eq!(
            both.text,
            "# Who talks where.\n[[channel]]\nname = \"all\"\ndefault_bot = \"po\"\n\n\
             # Wins, weekly.\n"
        );
        let only = "[[channel]]\nname = \"ops\"\nmembers = [\"ops\"]\n";
        assert_eq!(
            remove_channel(only, &known(), "ops").unwrap().text,
            "",
            "#all without a table needs none"
        );
    }

    #[test]
    fn a_file_with_crlf_line_ends_keeps_them() {
        let crlf = FILE.replace('\n', "\r\n");
        let removed = remove_channel(&crlf, &known(), "ops").unwrap();
        assert_eq!(
            removed.text,
            remove("ops").unwrap().text.replace('\n', "\r\n")
        );
    }

    #[test]
    fn refuses_all_a_bots_chat_and_a_channel_that_isnt_there() {
        assert_eq!(remove("all"), Err(ChangeError::AllStays));
        assert_eq!(
            remove_channel("", &known(), "all"),
            Err(ChangeError::AllStays),
            "#all without a table too"
        );
        for chat in ["@po", "@ghost"] {
            assert_eq!(remove(chat), Err(ChangeError::BotsChat(chat.into())));
        }
        for name in ["nope", "OPS", "#ops", "", "../ops"] {
            assert_eq!(remove(name), Err(ChangeError::NoChannel(name.into())));
        }
    }

    #[test]
    fn refuses_a_file_it_cant_cut_a_table_from_and_leaves_it() {
        let inline = "channel = [{ name = \"ops\", members = [\"ops\"] }]\n";
        assert_eq!(
            remove_channel(inline, &known(), "ops"),
            Err(ChangeError::NoTable("ops".into()))
        );
        // A value over several lines goes whole.
        for text in [
            "[[channel]]\nname = \"ops\"\nmembers = [\n  \"ops\",\n]\n",
            "[[channel]]\nname = \"ops\"\ninstructions = \"\"\"\nold\"\"\"\n",
        ] {
            assert_eq!(
                remove_channel(text, &known(), "ops").map(|r| r.text),
                Ok(String::new()),
                "{text:?}"
            );
        }
        for text in [
            "[[channel]\nname = \"ops\"",
            "[[channel]]\nname = \"ops\"\nmembers = [\"ghost\"]\n",
        ] {
            assert!(matches!(
                remove_channel(text, &known(), "ops"),
                Err(ChangeError::Broken(_))
            ));
        }
    }
}
