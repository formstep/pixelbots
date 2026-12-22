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

#[cfg(test)]
mod tests {
    use super::mentions;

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
