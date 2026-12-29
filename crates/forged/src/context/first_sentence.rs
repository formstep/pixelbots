//! What a bot's reply says first: bots say what came of their work before the
//! rest, so its first sentence stands for it (ADR 41). The TUI's factory page
//! and the iPhone app find the same one, by the marks they draw. What it is,
//! `forge_testkit::overview::FIRST_SENTENCES` says for all three.

mod marks;

use forge_text::code::{Marks, after_lists, quotes};
use marks::Char;

/// The first sentence of `reply`, with any of one word before it, without
/// its marks but for `~~`. `None` for a reply without words.
pub(super) fn first_sentence(reply: &str) -> Option<String> {
    let paragraphs = paragraphs(reply);
    let said = paragraphs.iter().filter(|p| p.kind != Kind::Heading);
    first(said).or_else(|| paragraphs.iter().find_map(|p| first([p])))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Heading,
    /// Words in this many quotes.
    Words(usize),
}

/// Lines that are read as one, without what opens them.
struct Paragraph<'a> {
    kind: Kind,
    lines: Vec<&'a str>,
}

/// The paragraphs of `reply` outside tables and code blocks.
fn paragraphs(reply: &str) -> Vec<Paragraph<'_>> {
    let mut found: Vec<Paragraph<'_>> = Vec::new();
    let mut code: Option<(usize, Marks)> = None;
    let mut goes_on = false;
    for line in reply.lines().map(str::trim) {
        let (levels, marks) = quotes(line).unwrap_or_default();
        let words = line[marks..].trim();
        if let Some((around, open)) = code {
            // Code in a quote ends with it.
            if around == 0 || around == levels {
                let line = if around == 0 { line } else { words };
                code = (!open.closed_by(line)).then_some((around, open));
                continue;
            }
        }
        let item = after_lists(words);
        code = Marks::opening(item).map(|marks| (levels, marks));
        if code.is_some() || words.is_empty() || words.starts_with('|') || is_rule(words) {
            goes_on = false;
            continue;
        }
        let kind = Kind::Words(levels);
        if let Some(title) = heading(words) {
            let (kind, lines) = (Kind::Heading, vec![title]);
            found.push(Paragraph { kind, lines });
            goes_on = false;
            continue;
        }
        let is_item = item.len() < words.len();
        match found.last_mut() {
            Some(above) if goes_on && !is_item && above.kind == kind => above.lines.push(words),
            _ => {
                let lines = vec![if is_item { after_box(item) } else { words }];
                found.push(Paragraph { kind, lines });
            }
        }
        goes_on = true;
    }
    found
}

fn is_rule(words: &str) -> bool {
    let dashes = words.len() >= 3 && words.bytes().all(|b| b == b'-');
    dashes || matches!(words, "***" | "___")
}

/// The title of the heading `words` are, if they are one: `#61` isn't.
fn heading(words: &str) -> Option<&str> {
    let title = words.trim_start_matches('#');
    let level = words.len() - title.len();
    ((1..=6).contains(&level) && title.starts_with(' ')).then(|| title.trim())
}

/// A list item's words without its task's box.
fn after_box(item: &str) -> &str {
    let boxes = ["[ ] ", "[x] ", "[X] "];
    let after = boxes.iter().find_map(|b| item.strip_prefix(b));
    after.unwrap_or(item)
}

/// The sentences `paragraphs` start with, up to one of more than a word.
fn first<'a>(paragraphs: impl IntoIterator<Item = &'a Paragraph<'a>>) -> Option<String> {
    let mut found: Vec<String> = Vec::new();
    for paragraph in paragraphs {
        let words = marks::read(&paragraph.lines);
        let mut rest = words.as_slice();
        while !rest.is_empty() {
            let last = (0..rest.len() - 1).find(|at| ends(rest, *at));
            let (sentence, after) = rest.split_at(last.map_or(rest.len(), |at| at + 1));
            rest = after;
            let sentence: String = sentence.iter().map(|c| c.c).collect();
            let words = found.len();
            found.extend(sentence.split_whitespace().map(String::from));
            if found.len() > words + 1 {
                return Some(found.join(" "));
            }
        }
    }
    (!found.is_empty()).then(|| found.join(" "))
}

/// Whether a sentence ends at `at`, with more words after it: at a stop
/// before a blank and what may start another, but never within a stretch
/// that's marked up. Struck words cut apart would read as if they stood.
fn ends(words: &[Char], at: usize) -> bool {
    let next = words[at + 1];
    let within = next.stretch.is_some() && next.stretch == words[at].stretch;
    if within || !next.c.is_whitespace() {
        return false;
    }
    let closes = |c: &Char| {
        matches!(c.c, '"' | '\'' | ')' | '”' | '’') || (c.c == '~' && c.stretch.is_some())
    };
    let last = words[..=at].iter().rev().find(|c| !closes(c));
    let stops = last.is_some_and(|c| matches!(c.c, '.' | '!' | '?' | '…') && !c.code);
    let after = words[at + 1..].iter().find(|c| !c.c.is_whitespace());
    stops && after.is_none_or(|c| !c.c.is_lowercase())
}

#[cfg(test)]
mod tests {
    use super::first_sentence;

    /// The factory page and the iPhone app show the same one.
    #[test]
    fn a_reply_is_told_by_its_first_sentence_that_says_something() {
        for (reply, sentence) in forge_testkit::overview::FIRST_SENTENCES {
            assert_eq!(first_sentence(reply).as_deref(), *sentence, "{reply:?}");
        }
    }

    #[test]
    fn code_in_a_quote_ends_with_it() {
        for reply in [
            "> ```\n> ls -la\n> ```\n> It lists files",
            "> ```\n> ls -la\nIt lists files",
            "```\n> ```\nls -la\n```\nIt lists files",
            "- ```\n  ls -la\n  ```\n  It lists files",
        ] {
            let told = first_sentence(reply);
            assert_eq!(told.as_deref(), Some("It lists files"), "{reply:?}");
        }
    }
}
