//! Chat rules that don't need the daemon (spec §6).

use std::ops::Range;

str_enum!(
    /// Who sees a message (spec §6.2, §6.5).
    Visibility {
        /// Everyone, bots included.
        All => "all",
        /// You only, until you share it: your shell output.
        Humans => "humans",
    }
);

str_enum!(
    /// Where a piece of content came from, and so how far it's trusted
    /// (spec §16.1).
    Trust {
        /// Typed by you.
        You => "you",
        /// Committed definitions of the factory.
        Factory => "factory",
        /// Written by a bot.
        Bot => "bot",
        /// From outside: email, web, MCP results, logs, errors.
        External => "external",
    }
);

/// What every bot may write to mention you, the person (spec §6.2), so no
/// bot may have it as its id.
pub const YOU: &str = "you";

/// What you write to ask every bot in a channel at once (spec §6.2), so no
/// bot may have it as its id.
pub const EVERYONE: &str = "all";

/// The `@bot-id` mentions in a message, in order, without duplicates.
///
/// A mention starts at the beginning or after whitespace or `(`, and is made
/// of lowercase letters, digits and `-`. Trailing `-` and punctuation are not
/// part of it, so `@qa,` and `@qa.` mention `qa`. Email addresses don't count.
pub fn mentions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c != '@' {
            continue;
        }
        let at_boundary = i == 0 || chars[i - 1].is_whitespace() || chars[i - 1] == '(';
        if !at_boundary {
            continue;
        }
        let name: String = chars[i + 1..]
            .iter()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || **c == '-')
            .collect();
        let name = name.trim_end_matches('-').to_string();
        if name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The most cards one message refers to that count (spec §6.2): more is
/// a list, not a request, and the rest are plain text.
pub const MAX_CARD_REFS: usize = 5;

/// The cards a message refers to as `#62`, in order, without duplicates,
/// at most [`MAX_CARD_REFS`]: [`card_spans`]' numbers.
pub fn card_refs(text: &str) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::new();
    for (_, n) in card_spans(text) {
        if out.len() == MAX_CARD_REFS {
            break;
        }
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// Every `#62` in `text` that names a card, with where it is in bytes:
/// what forged reads a message's cards from and what the TUI draws as a
/// link, so the two agree.
///
/// A reference starts where a mention may (the beginning, after
/// whitespace or `(`) and is digits only, ending where a word would: so
/// `page#62`, `#62abc`, `#62-x` and `##62` are text, and `#62,` and `#62.`
/// refer to 62. A channel is never digits only (its name starts with a
/// letter), so `#all` is a channel and `#62` a card. A run is written the
/// same way, so a number after the word `run` or `runs` is a run's. Zero
/// and numbers too long to be a card are text.
pub fn card_spans(text: &str) -> Vec<(Range<usize>, i64)> {
    let mut out = Vec::new();
    let mut before: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let starts = c == '#' && before.is_none_or(|b| b.is_whitespace() || b == '(');
        before = Some(c);
        if !starts {
            continue;
        }
        let mut end = at + 1;
        while let Some((i, d)) = chars.peek().copied().filter(|(_, d)| d.is_ascii_digit()) {
            end = i + d.len_utf8();
            before = Some(d);
            chars.next();
        }
        let digits = &text[at + 1..end];
        let word_goes_on = chars
            .peek()
            .is_some_and(|(_, a)| a.is_alphanumeric() || "-_#".contains(*a));
        if digits.is_empty()
            || digits.len() > 12
            || word_goes_on
            || before_a_run_number(&text[..at])
        {
            continue;
        }
        if let Ok(n) = digits.parse::<i64>()
            && n > 0
        {
            out.push((at..end, n));
        }
    }
    out
}

/// Whether a `#5` right after `text` is a run's number: `text` ends with
/// the word `run` or `runs`, in any case, and then a space.
pub fn before_a_run_number(text: &str) -> bool {
    let before = text.trim_end();
    let word = before.rsplit(|c: char| !c.is_alphanumeric()).next();
    before.len() < text.len()
        && word.is_some_and(|w| w.eq_ignore_ascii_case("run") || w.eq_ignore_ascii_case("runs"))
}

/// A bot's own chat is the channel `@<bot-id>`.
pub fn bot_chat(bot: &str) -> String {
    format!("@{bot}")
}

/// The bot whose chat this is, if `channel` is a bot chat.
pub fn bot_of_chat(channel: &str) -> Option<&str> {
    channel.strip_prefix('@')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_card_references_where_a_word_would_start() {
        assert_eq!(
            card_refs("#62 then (#7), #61. and #62 again"),
            [62, 7, 61],
            "in order, once each"
        );
        for text in [
            "page#62",
            "#62abc",
            "#62-x",
            "#62_x",
            "#all",
            "#",
            "#0",
            "# 62",
            "&#62;",
            "#1234567890123",
            "##62",
            "#62#",
            "run #62",
            "Runs  #62",
            "(run\n#62)",
        ] {
            assert_eq!(card_refs(text), [] as [i64; 0], "{text:?}");
        }
        assert_eq!(card_refs("see #62\n#63!"), [62, 63]);
        assert_eq!(
            card_refs("overrun #5 run: #8 rerun #9"),
            [5, 8, 9],
            "only the word run"
        );
        assert_eq!(
            card_spans("é #62, #62"),
            [(3..6, 62), (8..11, 62)],
            "in bytes"
        );
        let many = (1..=9)
            .map(|n| format!("#{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(card_refs(&many), [1, 2, 3, 4, 5], "the rest are text");
    }

    #[test]
    fn finds_mentions() {
        assert_eq!(
            mentions("@developer fix it, then @qa."),
            ["developer", "qa"]
        );
        assert_eq!(mentions("(@qa) and @qa again"), ["qa"]);
        assert_eq!(
            mentions("mail me at onur@example.com"),
            Vec::<String>::new()
        );
        assert_eq!(mentions("@ nobody @1bad @Upper"), Vec::<String>::new());
        assert_eq!(
            mentions("@domain-expert- what's an order?"),
            ["domain-expert"]
        );
    }

    #[test]
    fn bot_chats() {
        assert_eq!(bot_chat("qa"), "@qa");
        assert_eq!(bot_of_chat("@qa"), Some("qa"));
        assert_eq!(bot_of_chat("all"), None);
    }
}
