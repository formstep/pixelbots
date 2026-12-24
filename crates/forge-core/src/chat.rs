//! Chat rules that don't need the daemon (spec §6).

use crate::config::Factory;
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
/// whitespace or `(`), or after the stars of bold that starts there, as in
/// `**#62, the export**`. It's digits only, ending where a word would: so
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
        // Stars start nothing themselves: what's before them does.
        if c != '*' {
            before = Some(c);
        }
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
/// the word `run` or `runs`, in any case, and then a space, whatever stars
/// of bold stand between them.
pub fn before_a_run_number(text: &str) -> bool {
    let before = text.trim_end_matches(|c: char| c.is_whitespace() || c == '*');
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

/// Who wrote words that may ask bots (spec §5.5, §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer<'a> {
    /// You, in the channel named: `@all` asks every bot in it, and with no
    /// mention a bot chat's own bot answers.
    YouIn(&'a str),
    /// You, commenting on a card: a comment has no channel, so `@all`
    /// asks nobody.
    YouOnCard,
    /// The bot with this id: it never asks itself, and `@all` from a bot
    /// asks nobody.
    Bot(&'a str),
}

/// Who words ask: the bots, in the order named, each once; whether they
/// name you; and the mentions that ask nobody (a name that's no bot's or
/// yours, or your `@all` on a card).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Asked {
    pub bots: Vec<String>,
    pub you: bool,
    pub unknown: Vec<String>,
}

/// Who `text`, written by `by`, asks among `factory`'s bots; `is_you`
/// says whether a name that's no bot's is you.
pub fn asked(
    factory: &Factory,
    text: &str,
    by: Writer<'_>,
    is_you: impl Fn(&str) -> bool,
) -> Asked {
    let mut asked = Asked::default();
    let ask = |bot: &str, bots: &mut Vec<String>| {
        if Writer::Bot(bot) != by && !bots.iter().any(|b| b == bot) {
            bots.push(bot.to_string());
        }
    };
    for m in mentions(text) {
        if factory.bots.contains_key(m.as_str()) {
            ask(&m, &mut asked.bots);
        } else if m == EVERYONE {
            match by {
                Writer::YouIn(channel) => {
                    for bot in factory.members_of(channel) {
                        ask(bot.as_str(), &mut asked.bots);
                    }
                }
                Writer::YouOnCard => asked.unknown.push(m),
                Writer::Bot(_) => {}
            }
        } else if is_you(&m) {
            asked.you = true;
        } else {
            asked.unknown.push(m);
        }
    }
    if let Writer::YouIn(channel) = by
        && asked.bots.is_empty()
    {
        asked
            .bots
            .extend(factory.default_bot_for(channel).map(ToString::to_string));
    }
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn your_message_asks_the_bots_it_names_all_of_the_channel_or_a_bot_chats_bot() {
        let dir = forge_testkit::temp_factory();
        let f = crate::config::load_factory(dir.path()).unwrap();
        let you = |m: &str| m == "you" || m == "onur";
        let ask = |channel: &str, text: &str| {
            let a = asked(&f, text, Writer::YouIn(channel), you);
            (a.bots, a.unknown)
        };
        let names = |n: &[&str]| n.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            ask("all", "@developer and @ghost, fix it"),
            (names(&["developer"]), names(&["ghost"]))
        );
        assert_eq!(
            ask("all", "no mention here"),
            (vec![], vec![]),
            "every bot reads it; none answers"
        );
        assert_eq!(ask("@developer", "hi"), (names(&["developer"]), vec![]));
        assert_eq!(
            ask("all", "@you and @onur: note to self"),
            (vec![], vec![]),
            "you start no run and aren't strangers"
        );
        let every: Vec<String> = f.bots.keys().map(ToString::to_string).collect();
        assert_eq!(ask("all", "@all stand-up, please").0, every);
        let both = ask("all", "@developer first, then @all").0;
        assert_eq!(both[0], "developer", "each bot once, in the order asked");
        assert_eq!(both.len(), every.len());
        assert_eq!(
            ask("@developer", "@all hi").0,
            ["developer"],
            "a bot chat has only its bot"
        );
        assert_eq!(
            ask("incidents", "@all who's on it?").0,
            ["developer"],
            "only the channel's members"
        );
    }

    #[test]
    fn a_comment_of_yours_asks_each_bot_it_names_and_all_is_nobody() {
        let dir = forge_testkit::temp_factory();
        let f = crate::config::load_factory(dir.path()).unwrap();
        let you = |m: &str| m == "you" || m == "onur";
        let a = asked(
            &f,
            "@developer, @all and @ghost: @developer again, @you",
            Writer::YouOnCard,
            you,
        );
        assert_eq!(a.bots, ["developer"]);
        assert_eq!(a.unknown, ["all", "ghost"]);
        assert!(a.you);
        assert_eq!(
            asked(&f, "@onur look", Writer::YouOnCard, you),
            Asked {
                bots: vec![],
                you: true,
                unknown: vec![]
            }
        );
    }

    #[test]
    fn a_bots_words_ask_the_other_bots_they_name_and_you_never_itself_or_all() {
        let dir = forge_testkit::temp_factory();
        let f = crate::config::load_factory(dir.path()).unwrap();
        let you = |m: &str| m == "you";
        let a = asked(
            &f,
            "@developer @all @lead and @you, @ghost",
            Writer::Bot("developer"),
            you,
        );
        assert_eq!(a.bots, ["lead"], "not itself, and @all is nobody");
        assert!(a.you);
        assert_eq!(a.unknown, ["ghost"]);
        assert!(
            asked(&f, "@developer", Writer::Bot("developer"), you)
                .bots
                .is_empty()
        );
    }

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
            card_refs("- **#62, r/nocode**: (*#63*), ***#64*** and **see #65**"),
            [62, 63, 64, 65],
            "bold and slanted"
        );
        for text in [
            "page*#62",
            "a**#62**",
            "run **#62**",
            "**run** #62",
            "**Runs** **#62**",
        ] {
            assert_eq!(card_refs(text), [] as [i64; 0], "{text:?}");
        }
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
