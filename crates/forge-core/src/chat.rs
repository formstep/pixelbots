//! Chat rules that don't need the daemon (spec §6).

mod code;
mod place;
mod stop;

pub use place::Place;
pub use stop::{Stop, stop};

use crate::Slug;
use crate::board::{Column, Who};
use crate::config::Factory;
use crate::run::RunMode;
use place::CARD_DIGITS;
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

/// What you write to ask every bot in a chat at once (spec §6.2), so no bot
/// may be called it.
pub const EVERYONE: &str = "all";

/// The name the lead's chat is kept under, here and on the wire, so no
/// project may be called it.
///
/// It was every bot's chat before it was the lead's (ADR 50), and what's
/// stored and what other apps send still says so; no person reads it.
pub const LEAD_CHAT: &str = "all";

/// Forge's own name in chat, so nobody is called by it.
pub const FORGE: &str = "forge";

/// What marks bold, italic and struck words. Around a name these hide
/// nothing and start nothing themselves: what's before them does (ADR 33).
const EMPHASIS: [char; 3] = ['*', '_', '~'];

/// The `@name` mentions in a message as they're written, in order, without
/// duplicates. Whom one calls, if anyone, is [`asked`]'s to say.
///
/// A mention starts at the beginning or after whitespace or `(`, or after the
/// marks of [`EMPHASIS`] that start there, as in `**@qa**`. It's made of
/// letters, digits and `-`, from a letter on. Trailing `-` and punctuation
/// are not part of it, so `@qa,` and `@qa.` mention `qa`. Email addresses
/// don't count, nor does anything in code.
pub fn mentions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, name) in mention_spans(text) {
        if !out.iter().any(|named| named == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// Every mention in `text`, with where it is in bytes, its `@` included.
fn mention_spans(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut out = Vec::new();
    let mut before: Option<char> = None;
    for (at, c) in text.char_indices() {
        let starts = c == '@' && before.is_none_or(|b| b.is_whitespace() || b == '(');
        if !EMPHASIS.contains(&c) {
            before = Some(c);
        }
        if !starts {
            continue;
        }
        let rest = &text[at + 1..];
        let in_name = |c: char| c.is_ascii_alphanumeric() || c == '-';
        let end = rest.find(|c| !in_name(c)).unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches('-');
        if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.push((at..at + 1 + name.len(), name));
        }
    }
    code::outside(text, out)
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
/// A reference starts where a mention may, as in `**#62, the export**`. It's
/// digits only, ending where a word would: so `page#62`, `#62abc`, `#62-x`,
/// `#62_x` and `##62` are text, and `#62,`, `#62.` and `_#62_` refer to 62.
/// A project is never digits only (its name starts with a letter), so
/// `#shop` is a project and `#62` a card. A run is written the
/// same way, so a number after the word `run` or `runs` is a run's. Zero,
/// numbers too long to be a card and what's in code are text.
pub fn card_spans(text: &str) -> Vec<(Range<usize>, i64)> {
    let mut out = Vec::new();
    let mut before: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let starts = c == '#' && before.is_none_or(|b| b.is_whitespace() || b == '(');
        if !EMPHASIS.contains(&c) {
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
        // A `_` may end slanted words, or join two halves of one.
        let after = text[end..].trim_start_matches('_').chars().next();
        let word_goes_on = after.is_some_and(|a| a.is_alphanumeric() || "-#".contains(a));
        if digits.is_empty()
            || digits.len() > CARD_DIGITS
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

/// A place where bots are, with what says which ones: who's in it is
/// [`Team`](crate::config::Team)'s to say. The lead answers there; on a card
/// it depends on the card ([`answers_on_card`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chat<'a> {
    /// The lead's: every bot is in it.
    Lead,
    /// A project's, with the bots it lists.
    Project(&'a [Slug]),
}

/// Who wrote words that may ask bots (spec §5.5, §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer<'a> {
    /// You, in a chat: `@all` calls the roll of its bots, and with no
    /// mention the lead answers.
    YouIn(Chat<'a>),
    /// You, on a card: `@all` asks nobody there, and with no mention the bot
    /// given answers, if one does ([`answers_on_card`]).
    YouOnCard(Option<&'a str>),
    /// The bot with this id: it never asks itself, and `@all` from a bot
    /// asks nobody.
    Bot(&'a str),
}

/// Who words ask.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Asked {
    /// The bots they name, in order, each once.
    pub bots: Vec<String>,
    /// Those only your `@all` reaches: each reads the message and answers
    /// if it has something to say (spec §6.2).
    pub roll_call: Vec<String>,
    /// Whether they name you.
    pub you: bool,
    /// The mentions that ask nobody: a name that's no bot's or yours, or
    /// your `@all` on a card.
    pub unknown: Vec<String>,
}

impl Asked {
    /// The runs your message starts, each with its bot: those it names
    /// first, then the roll call.
    pub fn runs(&self) -> impl Iterator<Item = (&str, RunMode)> {
        let named = self.bots.iter().map(|b| (b.as_str(), RunMode::Interactive));
        let called = self.roll_call.iter();
        named.chain(called.map(|b| (b.as_str(), RunMode::RollCall)))
    }

    /// Whether they're for nobody by name: no bot, not you, and no slip
    /// that somebody was meant by.
    fn names_nobody(&self) -> bool {
        let no_bot = self.bots.is_empty() && self.roll_call.is_empty();
        no_bot && !self.you && self.unknown.is_empty()
    }
}

/// Who `text`, written by `by`, asks among `factory`'s bots, called by their
/// ids or their names ([`Team::called`](crate::config::Team::called));
/// `is_you` says whether a name that's no bot's is you.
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
        if let Some(bot) = factory.team().called(&m, &is_you) {
            ask(bot.as_str(), &mut asked.bots);
        } else if m == EVERYONE {
            match by {
                Writer::YouIn(chat) => {
                    for bot in factory.team().members(chat) {
                        ask(bot.as_str(), &mut asked.roll_call);
                    }
                }
                Writer::YouOnCard(_) => asked.unknown.push(m),
                Writer::Bot(_) => {}
            }
        } else if is_you(&m) {
            asked.you = true;
        } else {
            asked.unknown.push(m);
        }
    }
    // One it also names by itself does what it's asked, wherever `@all` is.
    let Asked {
        bots, roll_call, ..
    } = &mut asked;
    roll_call.retain(|bot| !bots.contains(bot));
    // A name nobody has is a slip and not for somebody else, and your own is
    // a note to yourself.
    let answers = match by {
        Writer::YouIn(_) => Some(factory.team().lead.as_str()),
        Writer::YouOnCard(answers) => answers,
        Writer::Bot(_) => None,
    };
    let unnamed = answers.filter(|_| asked.names_nobody());
    asked.bots.extend(unnamed.map(ToString::to_string));
    asked
}

/// The bot that answers what you write on a card without naming anyone.
///
/// Once its work has begun, and until it's done, that's the bot `assignee`
/// is, or the lead where that's no bot of `factory`'s. Before and after,
/// what you write is a note, and nobody answers.
pub fn answers_on_card<'a>(
    factory: &'a Factory,
    column: Column,
    assignee: Option<&Who>,
) -> Option<&'a Slug> {
    match column {
        Column::Backlog | Column::Ready | Column::Done => None,
        Column::InProgress | Column::Review => {
            let its_bot = assignee.and_then(Who::bot);
            let its_bot = its_bot.and_then(|bot| factory.bots.get_key_value(bot));
            Some(its_bot.map_or(factory.team().lead, |(id, _)| id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_fence_never_hides_the_pages_card() {
        for page in ["projects", "board"] {
            let text = format!("@developer take it\n```log\n#7\nfrom {page} · #61");
            assert_eq!(
                card_spans(&text),
                [(text.find("#61").unwrap()..text.len(), 61)]
            );
        }
    }

    #[test]
    fn your_message_asks_the_bots_it_names_or_who_answers_there() {
        let dir = forge_testkit::temp_factory();
        let f = crate::config::load_factory(dir.path()).unwrap();
        let you = |m: &str| m == "you" || m == "onur";
        let ask = |chat: Chat<'_>, text: &str| {
            let a = asked(&f, text, Writer::YouIn(chat), you);
            (a.bots, a.unknown)
        };
        let names = |n: &[&str]| n.iter().map(ToString::to_string).collect::<Vec<_>>();
        let shop = [Slug::new("developer").unwrap()];
        for chat in [Chat::Lead, Chat::Project(&shop), Chat::Project(&[])] {
            assert_eq!(
                ask(chat, "@developer and @ghost, fix it"),
                (names(&["developer"]), names(&["ghost"])),
                "in it or not"
            );
            assert_eq!(
                ask(chat, "no mention here"),
                (names(&["lead"]), vec![]),
                "every bot of it reads it; the lead answers"
            );
            for slip in ["ghost", "Ghost", "You", "Onur", "All", "Forge"] {
                assert_eq!(
                    ask(chat, &format!("@{slip} look")),
                    (vec![], names(&[slip])),
                    "it isn't sent to someone else"
                );
            }
            assert_eq!(
                ask(chat, "@you and @onur: note to self"),
                (vec![], vec![]),
                "you start no run and aren't strangers"
            );
        }
    }

    /// Who your `@all` calls, and who the message names by itself: such a
    /// bot does what it's asked, and is called to no roll.
    #[test]
    fn your_all_calls_the_roll_of_the_chats_bots_it_doesnt_name() {
        let dir = forge_testkit::temp_factory();
        forge_testkit::write(
            dir.path(),
            "bots/qa/bot.toml",
            "[bot]\nid = \"qa\"\nname = \"QA\"\n",
        );
        forge_testkit::write(dir.path(), "bots/qa/system.md", "Test it.");
        let f = crate::config::load_factory(dir.path()).unwrap();
        let ask = |chat: Chat<'_>, text: &str| {
            let a = asked(&f, text, Writer::YouIn(chat), |m| m == "you");
            assert_eq!(a.unknown, [] as [&str; 0], "all isn't a stranger");
            a
        };
        let everyone = ask(Chat::Lead, "@all stand-up, please");
        assert_eq!(everyone.bots, [] as [&str; 0]);
        assert_eq!(everyone.roll_call, ["developer", "lead", "qa"]);
        let shop = [Slug::new("developer").unwrap()];
        let shop = Chat::Project(&shop);
        let members = ask(shop, "@all who's on it?");
        assert_eq!(
            members.roll_call,
            ["developer", "lead"],
            "only the project's bots, which the lead always is"
        );
        assert_eq!(ask(shop, "@all @you: and @all again"), {
            let you = true;
            Asked { you, ..members }
        });
        for text in ["@developer first, then @all", "@all, and @developer fix it"] {
            let both = ask(shop, text);
            assert_eq!(both.bots, ["developer"], "{text}");
            assert_eq!(both.roll_call, ["lead"], "{text}");
            let runs: Vec<_> = both.runs().collect();
            assert_eq!(
                runs,
                [
                    ("developer", RunMode::Interactive),
                    ("lead", RunMode::RollCall)
                ]
            );
        }
        let outside = ask(shop, "@all, and @qa too");
        assert_eq!(outside.bots, ["qa"], "named, though it isn't in it");
        assert_eq!(outside.roll_call, ["developer", "lead"]);
    }

    #[test]
    fn on_a_card_you_ask_each_bot_you_name_and_all_is_nobody() {
        let dir = forge_testkit::temp_factory();
        let f = crate::config::load_factory(dir.path()).unwrap();
        let you = |m: &str| m == "you" || m == "onur";
        let a = asked(
            &f,
            "@developer, @all and @ghost: @developer again, @you",
            Writer::YouOnCard(None),
            you,
        );
        assert_eq!(a.bots, ["developer"]);
        assert_eq!(a.roll_call, [] as [&str; 0]);
        assert_eq!(a.unknown, ["all", "ghost"]);
        assert!(a.you);
        assert_eq!(
            asked(&f, "@onur look", Writer::YouOnCard(None), you),
            Asked {
                you: true,
                ..Asked::default()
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
        assert_eq!(a.roll_call, [] as [&str; 0], "a bot calls no roll");
        assert!(a.you);
        assert_eq!(a.unknown, ["ghost"]);
        assert!(
            asked(&f, "@developer", Writer::Bot("developer"), you)
                .bots
                .is_empty()
        );
    }

    /// By its name a bot is asked as by its id, once, whoever writes it, and
    /// still not by itself.
    #[test]
    fn a_name_asks_as_the_id_does_and_never_the_bot_that_wrote_it() {
        let dir = forge_testkit::temp_factory();
        let toml = "[bot]\nid = \"lead\"\nname = \"Travis\"\n";
        forge_testkit::write(dir.path(), "bots/lead/bot.toml", toml);
        let f = crate::config::load_factory(dir.path()).unwrap();
        let text = "@Travis, @lead and @TRAVIS: plan it";
        let ask = |by| asked(&f, text, by, |m| m == "you");
        for by in [
            Writer::YouIn(Chat::Lead),
            Writer::YouOnCard(None),
            Writer::Bot("developer"),
        ] {
            assert_eq!(ask(by).bots, ["lead"], "{by:?}");
            assert_eq!(ask(by).unknown, [] as [&str; 0], "{by:?}");
        }
        assert_eq!(ask(Writer::Bot("lead")), Asked::default());
        let unnamed = asked(&f, "plan it", Writer::Bot("developer"), |_| false);
        assert_eq!(unnamed, Asked::default(), "a bot's words are for nobody");
        let on_card = asked(&f, "plan it", Writer::YouOnCard(None), |_| false);
        assert_eq!(on_card, Asked::default(), "a note");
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
        assert_eq!(
            card_refs("_#62_, __#63__ (~~#64~~) **_#65_** ~~run~~ and #66_"),
            [62, 63, 64, 65, 66],
            "with every mark"
        );
        for text in [
            "page*#62",
            "a_#62_",
            "a~~#62~~",
            "_#62_x",
            "#62__x",
            "#62_-x",
            "#62_#63",
            "run _#62_",
            "_run_ #62",
            "~~runs~~ ~~#62~~",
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
        assert_eq!(mentions("@ nobody @1bad @-x @é"), Vec::<String>::new());
        assert_eq!(mentions("@Upper, @qaTwo"), ["Upper", "qaTwo"], "as written");
        assert_eq!(
            mentions("@domain-expert- what's an order?"),
            ["domain-expert"]
        );
    }

    /// Messages that show `@developer`, `@all`, `@you` or `#7` in code, and
    /// outside it name lead and card 62 alone.
    const SHOWN_IN_CODE: [&str; 20] = [
        "@lead `ask @developer` #62",
        "`see @all and @you, #7` @lead #62",
        "@lead ``a ` @developer #7`` #62",
        "@lead **`ask @developer #7`** **#62**",
        "@lead #62\n```\n@developer #7\n```",
        "```\n@developer #7\n```\n@lead #62",
        "````\n```\n@all #7\n```\n@developer\n````\n@lead #62",
        "~~~\n@developer\n```\n#7\n~~~\n@lead #62",
        "```\n@you\n~~~\n@all #7\n```\n**@lead** #62",
        "```sh @developer\n#7\n`````\n@lead #62",
        "@lead #62\n```\n@developer\n\n@all #7",
        "@lead #62\n````\n@developer\n```\n@all #7",
        "> ```\n> @developer #7\n\n@lead #62",
        "- @lead #62\n  ```\n  @developer #7\n  ```",
        "- ```\n  @developer #7\n  ```\n@lead #62",
        "1. ```\n   @developer #7\n   ```\n@lead #62",
        "- 1. ~~~\n@developer #7\n~~~\n@lead #62",
        "@lead #62\n- ```\n@developer #7",
        "@lead #62\n1. ```\n@developer #7",
        "1. item\n    > ```\n    > @developer #7\n@lead #62",
    ];

    /// Whoever writes it: you in a chat or on a card, or a bot, there or in
    /// its comment on a card.
    #[test]
    fn in_code_a_name_asks_nobody_and_a_number_is_no_card() {
        let dir = forge_testkit::temp_factory();
        let f = crate::config::load_factory(dir.path()).unwrap();
        let named = Asked {
            bots: vec!["lead".into()],
            ..Asked::default()
        };
        for text in SHOWN_IN_CODE {
            assert_eq!(mentions(text), ["lead"], "{text:?}");
            assert_eq!(card_refs(text), [62], "{text:?}");
            for by in [
                Writer::YouIn(Chat::Lead),
                Writer::YouIn(Chat::Project(&[])),
                Writer::YouOnCard(Some("developer")),
                Writer::Bot("qa"),
            ] {
                let asked = asked(&f, text, by, |m| m == "you");
                assert_eq!(asked, named, "{by:?}: {text:?}");
            }
        }
    }

    /// With every name in code, a message is one that names nobody: it calls
    /// no roll, and whoever answers there does. A bot's asks nobody.
    #[test]
    fn a_message_with_names_only_in_code_names_nobody() {
        let dir = forge_testkit::temp_factory();
        let f = crate::config::load_factory(dir.path()).unwrap();
        for text in [
            "In #reviews with `see @developer @all`:",
            "```\n@all @developer @you @ghost\n```",
            "~~~\n@all",
        ] {
            let ask = |by| asked(&f, text, by, |m| m == "you");
            let answers = |bot: &str| Asked {
                bots: vec![bot.into()],
                ..Asked::default()
            };
            assert_eq!(ask(Writer::YouIn(Chat::Lead)), answers("lead"), "{text:?}");
            let on_card = ask(Writer::YouOnCard(Some("developer")));
            assert_eq!(on_card, answers("developer"), "{text:?}");
            assert_eq!(ask(Writer::YouOnCard(None)), Asked::default(), "{text:?}");
            assert_eq!(ask(Writer::Bot("lead")), Asked::default(), "{text:?}");
        }
    }

    /// Marks that open no code hide no name after them.
    #[test]
    fn what_only_looks_like_code_hides_no_name() {
        let dir = forge_testkit::temp_factory();
        forge_testkit::write(
            dir.path(),
            "bots/qa/bot.toml",
            "[bot]\nid = \"qa\"\nname = \"QA\"\n",
        );
        forge_testkit::write(dir.path(), "bots/qa/system.md", "Test it.");
        let f = crate::config::load_factory(dir.path()).unwrap();
        for text in [
            "    > ```\n    > @qa #62",
            "\t> ```\n\t> @qa #62",
            "<!--\n```\n-->\n@qa #62",
            "<!-- ` @qa #62 ` -->",
            "it's a ` and @qa #62",
            "\\`see @qa #62`",
            "`` see @qa #62`",
            "`a\n@qa #62 b`",
            "``\n@qa #62\n``",
            "a ```\n@qa #62",
            "~~\n@qa #62\n~~",
            "    @qa #62",
            "> ```\n@qa #62",
        ] {
            assert_eq!(mentions(text), ["qa"], "{text:?}");
            assert_eq!(card_refs(text), [62], "{text:?}");
            for by in [
                Writer::YouIn(Chat::Lead),
                Writer::YouOnCard(Some("developer")),
                Writer::Bot("lead"),
            ] {
                assert_eq!(
                    asked(&f, text, by, |m| m == "you").bots,
                    ["qa"],
                    "{by:?}: {text:?}"
                );
            }
        }
    }

    /// A mark hides no name that could stand where it starts, and makes none
    /// where there was none.
    #[test]
    fn bold_italic_and_struck_marks_hide_no_mention() {
        for text in [
            "**@qa**",
            "*@qa*",
            "***@qa***",
            "_@qa_",
            "__@qa__",
            "~~@qa~~",
            "**_@qa_**",
            "**@qa, look**",
            "(**@qa**)",
            "see **@qa**.",
            "- **@qa**: look",
        ] {
            assert_eq!(mentions(text), ["qa"], "{text:?}");
        }
        for text in [
            "a**@qa**",
            "a_@qa",
            "me~@qa",
            "@*@1",
            "**@**qa",
            "\"**@qa**\"",
            "\\*@qa*",
        ] {
            assert_eq!(mentions(text), [] as [&str; 0], "{text:?}");
        }
    }

    /// Who answers what you write on a card, by where the card is, whose it
    /// is and what you write.
    #[test]
    fn on_a_card_its_bot_answers_what_names_nobody_only_once_its_work_has_begun() {
        let dir = forge_testkit::temp_factory();
        let f = crate::config::load_factory(dir.path()).unwrap();
        let bot = |id: &str| Some(Who::Bot(Slug::new(id).unwrap()));
        let ask = |column, assignee: &Option<Who>, text: &str| {
            let answers = answers_on_card(&f, column, assignee.as_ref()).map(Slug::as_str);
            let a = asked(&f, text, Writer::YouOnCard(answers), |m| m == "you");
            assert_eq!(a.roll_call, [] as [&str; 0], "a card has no roll to call");
            (a.bots, a.unknown)
        };
        let names = |n: &[&str]| n.iter().map(ToString::to_string).collect::<Vec<_>>();
        let nobody = (names(&[]), names(&[]));
        for assignee in [bot("developer"), bot("gone"), Some(Who::You), None] {
            for column in [Column::Backlog, Column::Ready, Column::Done] {
                let note = ask(column, &assignee, "use semicolons");
                assert_eq!(note, nobody, "{column:?} {assignee:?}");
            }
            let theirs = match &assignee {
                Some(Who::Bot(id)) if id.as_str() == "developer" => "developer",
                // It has no bot, or one that left.
                _ => "lead",
            };
            for column in [Column::InProgress, Column::Review] {
                let said = |text| ask(column, &assignee, text);
                let its_bot = (names(&[theirs]), names(&[]));
                assert_eq!(said("use semicolons"), its_bot, "{column:?} {assignee:?}");
                assert_eq!(said("@you: note to self"), nobody, "yours alone");
                assert_eq!(said("@ghost look").0, names(&[]), "a slip");
                assert_eq!(said("@all look"), (names(&[]), names(&["all"])));
            }
            for &column in Column::ALL {
                let lead = ask(column, &assignee, "@lead look").0;
                assert_eq!(lead, names(&["lead"]), "{column:?} {assignee:?}");
            }
        }
    }
}
