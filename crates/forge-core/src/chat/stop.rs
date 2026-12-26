//! Your message that's only a stop (spec §6.2), told from one that asks for
//! something by a fixed list of words: nothing guesses what you meant. What
//! a stop ends is the daemon's.

use super::{EVERYONE, Place, mention_spans};
use crate::config::Factory;

/// The words that may stand beside `stop` without asking for anything.
const BESIDE: [&str; 7] = [
    "guys",
    "all",
    "everyone",
    "everybody",
    "please",
    "now",
    "it",
];

/// Whose runs in a place a stop is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    Everyone,
    /// These bots', in the order named.
    Bots(Vec<String>),
}

/// Whom `text`, written by you in `place`, tells to stop; `None` for a
/// message that says anything else.
///
/// It's a stop if `stop` is in it, and nothing but [`BESIDE`], mentions of
/// `factory`'s bots or of everyone, and punctuation. `is_you` says whether a
/// name is yours, and so no bot's.
pub fn stop(
    factory: &Factory,
    place: &str,
    text: &str,
    is_you: impl Fn(&str) -> bool,
) -> Option<Stop> {
    let text = without_page_line(text);
    let (mut everyone, mut bots) = (false, Vec::new());
    let mut words = Vec::new();
    let mut from = 0;
    for (at, name) in mention_spans(text) {
        words.extend(words_of(&text[from..at.start]));
        from = at.end;
        if name == EVERYONE {
            everyone = true;
            continue;
        }
        let called = factory.team().called(name, &is_you)?.as_str();
        if !bots.iter().any(|bot| bot == called) {
            bots.push(called.to_string());
        }
    }
    words.extend(words_of(&text[from..]));
    let stops = |word: &String| word == "stop";
    if !words.iter().any(stops)
        || !(words.iter()).all(|word| stops(word) || BESIDE.contains(&word.as_str()))
    {
        return None;
    }
    Some(match Place::read(place) {
        _ if !bots.is_empty() && !everyone => Stop::Bots(bots),
        // Everyone in a bot's chat is its bot, and those you name there.
        Some(Place::Bot(own)) => {
            if !bots.iter().any(|bot| bot == own) {
                bots.push(own.to_string());
            }
            Stop::Bots(bots)
        }
        Some(Place::Lead | Place::Project(_) | Place::Card(_)) | None => Stop::Everyone,
    })
}

/// The words of `text` in lower case, without the blanks and punctuation
/// between them.
fn words_of(text: &str) -> impl Iterator<Item = String> {
    let between = |c: char| c.is_whitespace() || is_punctuation(c);
    let words = text.split(between).filter(|word| !word.is_empty());
    words.map(str::to_lowercase)
}

fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation() || "…–—‘’“”«»¡¿、。，！？".contains(c)
}

/// `text` without the last line the TUI adds to what you write under a page
/// (spec §17.3), such as `from projects · #61`: you didn't write it.
fn without_page_line(text: &str) -> &str {
    match text.trim_end().rsplit_once('\n') {
        Some((yours, last)) if is_page_line(last) => yours,
        _ => text,
    }
}

fn is_page_line(line: &str) -> bool {
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    let Some(page) = line.strip_prefix("from ") else {
        return false;
    };
    match page.split_once(" · ") {
        // `board` and `files` are an older TUI's.
        None => [
            "projects",
            "board",
            "knowledge",
            "files",
            "factory",
            "settings",
        ]
        .contains(&page),
        Some(("projects", file)) if file.starts_with("file ") => {
            file.strip_prefix("file ").is_some_and(number)
        }
        Some(("projects" | "board", card)) => card.strip_prefix('#').is_some_and(number),
        Some(("factory", "runs" | "log")) => true,
        Some(("factory", run)) => run.strip_prefix("run #").is_some_and(number),
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(place: &str, text: &str) -> Option<Stop> {
        let dir = forge_testkit::temp_factory();
        let factory = crate::config::load_factory(dir.path()).unwrap();
        stop(&factory, place, text, |name| name == "you")
    }

    fn bots(names: &[&str]) -> Stop {
        Stop::Bots(names.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn a_message_of_nothing_but_these_words_is_a_stop() {
        for text in [
            "stop",
            "Stop guys",
            "STOP",
            "stop stop stop",
            "stop all",
            "Everyone, stop!",
            "everybody stop",
            "please stop",
            "Stop now.",
            "stop it",
            "Stop… please — now!!",
            "(stop)",
            "“Stop”",
            "\n stop,\nplease \n",
            "@all stop",
            "@all: stop, please",
            "@all @developer stop",
        ] {
            assert_eq!(told("all", text), Some(Stop::Everyone), "{text:?}");
            assert_eq!(told("#80", text), Some(Stop::Everyone), "{text:?} on #80");
            assert_eq!(told("shop", text), Some(Stop::Everyone), "{text:?} in shop");
        }
    }

    #[test]
    fn a_message_that_says_anything_else_isnt_one() {
        for text in [
            "",
            "please",
            "@all",
            "@developer",
            "guys, now!",
            "@developer stop using unwrap",
            "stop the login form from flashing",
            "stop guys, the build is red",
            "@all stop the deploy",
            "don't stop",
            "never stop",
            "stopped",
            "stops",
            "nonstop",
            "stop 158",
            "stop #62",
            "stop run #5",
            "stop 🛑",
            "stop\u{200b}",
            "@ghost stop",
            "@you stop",
            "@Ghost stop",
            "@All stop",
            "@You stop",
            "mail@developer stop",
            "On card #62: stop",
            "$ stop\n[exit code 0]",
        ] {
            assert_eq!(told("all", text), None, "{text:?}");
        }
    }

    #[test]
    fn it_ends_the_named_bots_runs_and_in_a_bots_chat_its_bots() {
        for (place, text, whose) in [
            ("all", "@developer stop", bots(&["developer"])),
            // By its name, `Developer`.
            ("all", "@Developer stop", bots(&["developer"])),
            ("all", "please stop, @lead", bots(&["lead"])),
            (
                "all",
                "@lead @developer @lead: stop all",
                bots(&["lead", "developer"]),
            ),
            ("@developer", "stop", bots(&["developer"])),
            ("@developer", "@all stop", bots(&["developer"])),
            ("@developer", "stop everyone", bots(&["developer"])),
            ("@developer", "@developer stop", bots(&["developer"])),
            ("@developer", "@lead stop", bots(&["lead"])),
            (
                "@developer",
                "@all @lead stop",
                bots(&["lead", "developer"]),
            ),
        ] {
            assert_eq!(told(place, text), Some(whose), "{place}: {text}");
        }
    }

    /// The TUI's own last line isn't yours; the same words anywhere else
    /// are.
    #[test]
    fn a_stop_written_under_a_page_is_one() {
        for line in forge_testkit::PAGE_LINES {
            let stop = format!("@all stop\n{line}");
            assert_eq!(told("all", &stop), Some(Stop::Everyone), "{line}");
            let asks = format!("@all stop the deploy\n{line}");
            assert_eq!(told("all", &asks), None, "{line}");
            assert_eq!(told("all", line), None, "{line}");
        }
        // A TUI from before a project was one page (ADR 54) writes these, and
        // one from before the tab was `knowledge` (ADR 55) the last.
        for line in ["from board", "from board · #61", "from files"] {
            let stop = format!("@all stop\n{line}");
            assert_eq!(told("all", &stop), Some(Stop::Everyone), "{line}");
        }
        for text in [
            "@all stop\nfrom projects · #",
            "@all stop\nfrom projects · csv-export",
            "@all stop\nfrom projects · file",
            "@all stop\nfrom projects · file ",
            "@all stop\nfrom projects · file x",
            "@all stop\nfrom projects · file websites.md",
            "@all stop\nfrom projects · file 7 version 3",
            "@all stop\nfrom projects · file #7",
            "@all stop\nfrom projects · 7",
            "@all stop\nfrom board · file 7",
            "@all stop\nfrom files · file 7",
            "@all stop from board",
            "@all stop\nfrom board · #61 please",
            "@all stop\nfrom board · #61\nplease",
            "@all stop\nfrom board · #",
            "@all stop\nfrom board · the export",
            "@all stop\nfrom files · log",
            "@all stop\nfrom knowledge · 7",
            "@all stop\nfrom knowledge · Glossary",
            "@all stop\nfrom knowledge base",
            "@all stop\nfrom factory · run #x",
            "@all stop\nfrom the board",
            "@all stop\nfrom board\nfrom board",
        ] {
            assert_eq!(told("all", text), None, "{text:?}");
        }
    }
}
