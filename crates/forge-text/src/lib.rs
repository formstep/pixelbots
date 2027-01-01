//! How names, card numbers, code and Markdown are read in messages
//! (spec §6.2, ADR 33), and what a bot's step did in words. Who a name calls
//! and how text is drawn belong to the callers.

pub mod code;
pub mod markup;
pub mod steps;
pub mod syntax;

use std::ops::Range;

/// What marks bold, italic and struck words. Around a name these hide
/// nothing and start nothing themselves: what's before them does.
pub const EMPHASIS: [char; 3] = ['*', '_', '~'];

/// The most digits a card number has (spec §10.1).
pub const CARD_DIGITS: usize = 12;

/// Whether a name or card number may start right after `before`.
fn may_start(before: &str) -> bool {
    let before = before.trim_end_matches(EMPHASIS).chars().next_back();
    before.is_none_or(|b| b.is_whitespace() || b == '(')
}

/// Every mention, in order, with its byte range (including `@`) and name.
///
/// A mention starts at the beginning, after whitespace or `(`, or after
/// emphasis that starts there. Names start with an ASCII letter and contain
/// ASCII letters, digits and `-`, with no trailing `-`. Code names nobody.
pub fn mention_spans(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut found = Vec::new();
    // From one `@` to the next: the client reads messages on every draw.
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
    code::outside(text, found)
}

/// Every card reference, in order, with its byte range (including `#`).
///
/// References start where mentions may, contain only digits, and end where
/// a word would. Zero, more than [`CARD_DIGITS`] digits, run numbers and
/// anything in code are text. The number fits signed storage ids too.
pub fn card_spans(text: &str) -> Vec<(Range<usize>, u64)> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices('#') {
        if !may_start(&text[..at]) {
            continue;
        }
        let rest = &text[at + 1..];
        let digits = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        let (digits, after) = rest.split_at(digits);
        let after = after.trim_start_matches('_').chars().next();
        let word_goes_on = after.is_some_and(|a| a.is_alphanumeric() || "-#".contains(a));
        if digits.is_empty()
            || digits.len() > CARD_DIGITS
            || word_goes_on
            || before_a_run_number(&text[..at])
        {
            continue;
        }
        if let Ok(n) = digits.parse::<u64>()
            && n > 0
        {
            out.push((at..at + 1 + digits.len(), n));
        }
    }
    code::outside(text, out)
}

/// Whether a `#5` right after `text` is a run's number: `text` ends with
/// the word `run` or `runs`, in any case, and then a space, whatever marks
/// of [`EMPHASIS`] stand between them.
pub fn before_a_run_number(text: &str) -> bool {
    let before = text.trim_end_matches(|c: char| c.is_whitespace() || EMPHASIS.contains(&c));
    let word = before.rsplit(|c: char| !c.is_alphanumeric()).next();
    before.len() < text.len()
        && word.is_some_and(|w| w.eq_ignore_ascii_case("run") || w.eq_ignore_ascii_case("runs"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_numbers_fit_storage_and_keep_their_byte_ranges() {
        let text = "é #999999999999 #000000000001 #9999999999999 #000000000000";
        assert_eq!(card_spans(text), [(3..16, 999_999_999_999), (17..30, 1)]);
        assert!(card_spans("#0 #1234567890123").is_empty());
    }

    #[test]
    fn a_name_is_found_each_time_and_where_it_stands() {
        let text = "é @you, (@onur-) and @Travis";
        let found = mention_spans(text);
        let names: Vec<&str> = found.iter().map(|(_, name)| *name).collect();
        assert_eq!(names, ["you", "onur", "Travis"]);
        for (at, name) in found {
            assert_eq!(&text[at], format!("@{name}"));
        }
        assert_eq!(mention_spans("me@you @1st @éric @ you"), []);
        let text = "`ask @qa` **@you**\n~~~\n@lead\n~~~\n@one";
        assert_eq!(mention_spans(text), [(12..16, "you"), (33..37, "one")]);
    }

    #[test]
    fn mentions_keep_their_spelling_and_repeat_in_order() {
        for (text, expected) in [
            ("@you, (@onur) and @you. again", vec!["you", "onur", "you"]),
            ("me@you @1st @You @ you @-x @", vec!["You"]),
            (
                "@domain-expert- @a--b- @qa2 @qa_x @qaé @@you",
                vec!["domain-expert", "a--b", "qa2", "qa", "qa"],
            ),
            (
                "é @you ünï\t@you\n@you! (@you",
                vec!["you", "you", "you", "you"],
            ),
            ("\"@you\" [@you] x.@you `@you` \u{3000}@you", vec!["you"]),
            (
                "**@you**, _@onur_ (~~@qa~~) a**@lead** \"*@one*\" **@**two",
                vec!["you", "onur", "qa"],
            ),
            (
                "`a @you` @onur ``b ` @qa`` ` @lead\n````\n```\n@one\n````\n@two\n~~~\n@three",
                vec!["onur", "lead", "two"],
            ),
            ("> ```\n> @you\n@onur\n```\n@qa", vec!["onur"]),
            (
                "@Travis, @QA and @qaTwo- @Éric @TRAVIS",
                vec!["Travis", "QA", "qaTwo", "TRAVIS"],
            ),
            ("", vec![]),
        ] {
            let found = mention_spans(text);
            for (at, name) in &found {
                assert_eq!(&text[at.clone()], format!("@{name}"), "{text:?}");
            }
            assert_eq!(
                found.into_iter().map(|(_, name)| name).collect::<Vec<_>>(),
                expected,
                "{text:?}"
            );
        }
    }
}
