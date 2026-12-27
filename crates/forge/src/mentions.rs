//! Who a message mentions (spec §6.2), as the TUI marks it.

use crate::code::outside;
use forge_proto::BotInfo;
use std::ops::Range;

/// What marks bold, italic and struck words. Around a name these hide
/// nothing and start nothing themselves: what's before them does.
pub(crate) const EMPHASIS: [char; 3] = ['*', '_', '~'];

/// Whether an `@name` or a card's `#62` may start right after `before`: at
/// the beginning, after whitespace or `(`, or after marks of [`EMPHASIS`]
/// that start there.
pub(crate) fn may_start(before: &str) -> bool {
    let before = before.trim_end_matches(EMPHASIS).chars().next_back();
    before.is_none_or(|b| b.is_whitespace() || b == '(')
}

/// Every `@name` in `text` that mentions someone: where it is in bytes, its
/// `@` too, and the name.
///
/// The client's copy of forge-core's `chat::mentions`, the rule forged asks
/// people and bots by, so your name is marked where it reached you: the
/// client depends on forge-proto only. A test in forged checks the two
/// agree. A mention starts where [`may_start`] says, and its name is letters,
/// digits and `-`, from a letter to no `-`. In code none does.
pub fn mentions(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut found = Vec::new();
    // From one `@` to the next, not character by character: the chat reads
    // every bot's message for your name each time it's drawn.
    for (at, _) in text.match_indices('@') {
        if !may_start(&text[..at]) {
            continue;
        }
        let rest = &text[at + 1..];
        let named = |c: char| c.is_ascii_alphanumeric() || c == '-';
        let end = rest.find(|c| !named(c)).unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches('-');
        if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            found.push((at..at + 1 + name.len(), name));
        }
    }
    outside(text, found)
}

/// The one of `bots` that `word` calls after an `@`, by its id or, in upper
/// or lower case, its name; `handle` is yours, if you have one.
///
/// The client's copy of forge-core's `Team::called`, tested beside
/// [`mentions`]: a name calls nobody if two bots have it, or if it's another
/// bot's id or a word with a meaning of its own.
pub fn called<'a>(word: &str, bots: &'a [BotInfo], handle: Option<&str>) -> Option<&'a str> {
    let by_id = |id: &str| bots.iter().find(|bot| bot.id == id);
    if let Some(bot) = by_id(word) {
        return Some(&bot.id);
    }
    let name = word.to_ascii_lowercase();
    if ["you", "all", "forge"].contains(&name.as_str()) || handle == Some(&name) {
        return None;
    }
    let mut named = bots
        .iter()
        .filter(|bot| bot.name.eq_ignore_ascii_case(&name));
    let (bot, another) = (named.next()?, named.next());
    let anothers_id = by_id(&name).is_some_and(|other| other.id != bot.id);
    (another.is_none() && !anothers_id).then_some(&bot.id)
}

#[cfg(test)]
mod tests {
    use super::{mentions, outside};
    use std::ops::Range;

    /// [`mentions`] read character by character, as forge-core reads a
    /// message: what it must give.
    fn mentions_by_character(text: &str) -> Vec<(Range<usize>, &str)> {
        let mut found = Vec::new();
        let mut before: Option<char> = None;
        for (at, c) in text.char_indices() {
            let starts = c == '@' && before.is_none_or(|b| b.is_whitespace() || b == '(');
            if !"*_~".contains(c) {
                before = Some(c);
            }
            if !starts {
                continue;
            }
            let rest = &text[at + 1..];
            let named = |c: char| c.is_ascii_alphanumeric() || c == '-';
            let end = rest.find(|c| !named(c)).unwrap_or(rest.len());
            let name = rest[..end].trim_end_matches('-');
            if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                found.push((at..at + 1 + name.len(), name));
            }
        }
        outside(text, found)
    }

    /// Texts of the pieces that start, end or break a name, in a fixed
    /// order that looks random.
    #[test]
    fn names_are_found_as_if_read_character_by_character() {
        const PIECES: [&str; 19] = [
            "@", "@@", "@you", "@onur-", "@a1", "@1a", "@You", " ", "\n", "(", ")", "é",
            "\u{3000}", "-", "a", "9", "**", "_", "~",
        ];
        let mut next = forge_testkit::random::numbers(7);
        let mut found = 0;
        for _ in 0..20_000 {
            let text: String = (0..=next(12)).map(|_| PIECES[next(PIECES.len())]).collect();
            let names = mentions(&text);
            assert_eq!(names, mentions_by_character(&text), "{text:?}");
            found += names.len();
        }
        assert!(found > 2_000, "{found}");
    }

    #[test]
    fn a_name_is_found_each_time_and_where_it_stands() {
        let text = "é @you, (@onur-) and @Travis";
        let found = mentions(text);
        let names: Vec<&str> = found.iter().map(|(_, name)| *name).collect();
        assert_eq!(names, ["you", "onur", "Travis"]);
        for (at, name) in found {
            assert_eq!(&text[at], format!("@{name}"));
        }
        assert_eq!(mentions("me@you @1st @éric @ you"), []);
        let text = "`ask @qa` **@you**\n~~~\n@lead\n~~~\n@one";
        assert_eq!(mentions(text), [(12..16, "you"), (33..37, "one")]);
    }
}
