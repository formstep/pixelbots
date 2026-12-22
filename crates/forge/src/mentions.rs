//! Who a message mentions (spec §6.2), as the TUI marks it.

use std::ops::Range;

/// Every `@name` in `text` that mentions someone: where it is in bytes, its
/// `@` too, and the name.
///
/// The client's copy of forge-core's `chat::mentions`, the rule forged asks
/// people and bots by, so your name is marked where it reached you: the
/// client depends on forge-proto only. A test in forged checks the two
/// agree. A mention starts at the beginning or after whitespace or `(`, and
/// its name is lowercase letters, digits and `-`, from a letter to no `-`.
pub fn mentions(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut found = Vec::new();
    // From one `@` to the next, not character by character: the chat reads
    // every bot's message for your name each time it's drawn.
    for (at, _) in text.match_indices('@') {
        let before = text[..at].chars().next_back();
        if before.is_some_and(|b| !b.is_whitespace() && b != '(') {
            continue;
        }
        let rest = &text[at + 1..];
        let named = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let end = rest.find(|c| !named(c)).unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches('-');
        if name.starts_with(|c: char| c.is_ascii_lowercase()) {
            found.push((at..at + 1 + name.len(), name));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::mentions;
    use std::ops::Range;

    /// [`mentions`] read character by character, as forge-core reads a
    /// message: what it must give.
    fn mentions_by_character(text: &str) -> Vec<(Range<usize>, &str)> {
        let mut found = Vec::new();
        let mut before: Option<char> = None;
        for (at, c) in text.char_indices() {
            let starts = c == '@' && before.is_none_or(|b| b.is_whitespace() || b == '(');
            before = Some(c);
            if !starts {
                continue;
            }
            let rest = &text[at + 1..];
            let named = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            let end = rest.find(|c| !named(c)).unwrap_or(rest.len());
            let name = rest[..end].trim_end_matches('-');
            if name.starts_with(|c: char| c.is_ascii_lowercase()) {
                found.push((at..at + 1 + name.len(), name));
            }
        }
        found
    }

    /// Texts of the pieces that start, end or break a name, in a fixed
    /// order that looks random.
    #[test]
    fn names_are_found_as_if_read_character_by_character() {
        const PIECES: [&str; 16] = [
            "@", "@@", "@you", "@onur-", "@a1", "@1a", "@You", " ", "\n", "(", ")", "é",
            "\u{3000}", "-", "a", "9",
        ];
        let mut state: u32 = 7;
        let mut next = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            usize::try_from(state >> 16).expect("16 bits") % below
        };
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
        let text = "é @you, (@onur-) and @you";
        let found = mentions(text);
        let names: Vec<&str> = found.iter().map(|(_, name)| *name).collect();
        assert_eq!(names, ["you", "onur", "you"]);
        for (at, name) in found {
            assert_eq!(&text[at], format!("@{name}"));
        }
        assert_eq!(mentions("me@you @1st @You @ you"), []);
    }
}
