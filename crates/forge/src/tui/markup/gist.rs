//! What a reply says first: the sentence a line about it has room for, its
//! marks left out but for `~~`. Which words matter most isn't judged: bots say
//! what came of their work before the rest.

use super::{Block, Line, Look, Reply, Rule, Voice, brief, read};
use std::ops::Range;

/// The first sentence of a reply that says something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gist {
    /// Its words, as they're read.
    pub words: String,
    /// The reply without it: all the others, marked up as they were.
    pub others: String,
}

/// A drawn character: its bytes in the reply, and the piece it's in.
struct Drawn {
    c: char,
    from: usize,
    to: usize,
    piece: usize,
    look: Look,
}

/// The gist of `reply`. A heading, a table and code are passed over for the
/// words after them, and so is a sentence of one word, as `Hi!` is, if
/// there's another. Nothing of a reply without words.
pub fn gist(reply: &str) -> Option<Gist> {
    let blocks = read(reply, Reply::Whole);
    let lines = || {
        blocks.iter().filter_map(|block| match block {
            Block::Line(line) if line.rule != Some(Rule::Across) => Some(line),
            Block::Line(_) | Block::Fence(_) | Block::Table(_) => None,
        })
    };
    let said = || {
        let said = lines().filter(|line| !line.heading);
        said.flat_map(|line| sentences(reply, line))
    };
    said()
        .find(|gist| gist.words.contains(' '))
        .or_else(|| said().next())
        .or_else(|| lines().flat_map(|line| sentences(reply, line)).next())
}

/// The sentences of a line of `reply`, in order.
fn sentences(reply: &str, line: &Line) -> Vec<Gist> {
    let drawn = drawn(reply, line);
    let mut found = Vec::new();
    let mut start = 0;
    for at in 0..drawn.len() {
        let last = at + 1 == drawn.len();
        if !last && !ends(&drawn, at) {
            continue;
        }
        let words: String = drawn[start..=at].iter().map(|d| d.c).collect();
        let words = words.trim();
        if !words.is_empty() {
            let words = words.to_string();
            let others = without(reply, &drawn, start..at + 1);
            found.push(Gist { words, others });
        }
        start = at + 1;
    }
    found
}

/// `reply` without the sentence that's `cut` from its line, `drawn`. The
/// marks that open a line stay with the words after it, and go with it if
/// there are none.
fn without(reply: &str, drawn: &[Drawn], cut: Range<usize>) -> String {
    /// What may open a stretch that's marked up, right before its words.
    const OPENS: [char; 7] = ['*', '_', '~', '`', '[', '<', '\\'];
    let mut words = drawn[cut.clone()].iter();
    let from = match cut.start {
        // After the blank that sets a list's marker off.
        0 => words.find(|d| !d.c.is_whitespace()),
        _ => words.next(),
    };
    let from = from.map_or(drawn[cut.start].from, |d| d.from);
    let line = reply[..from].rfind('\n').map_or(0, |at| at + 1);
    let to = drawn[cut.end - 1].to;
    let end = reply[to..].find('\n').map_or(reply.len(), |at| to + at);
    let next = drawn.get(cut.end).map(|d| &reply[d.from..]);
    match (cut.start, next) {
        // The whole line goes, with the break that ends it and one of the
        // two blank lines it stood between.
        (0, None) => {
            let (before, after) = (&reply[..line], reply[end..].trim_start_matches('\r'));
            let after = after.strip_prefix('\n').unwrap_or_default();
            let blank = before.is_empty() || before.ends_with("\n\n");
            let after = after.strip_prefix('\n').filter(|_| blank).unwrap_or(after);
            format!("{before}{after}")
        }
        (0, Some(next)) => {
            let opened = reply[..from].trim_end_matches(OPENS);
            format!("{opened}{}", next.trim_start())
        }
        (_, None) => format!("{}{}", reply[..from].trim_end(), &reply[end..]),
        (_, Some(next)) => format!("{}{next}", &reply[..from]),
    }
}

/// The characters of `line` that are words of it.
fn drawn(reply: &str, line: &Line) -> Vec<Drawn> {
    let mut drawn = Vec::new();
    for (piece, p) in line.pieces.iter().enumerate() {
        let of = |from, to, c| Drawn {
            c,
            from,
            to,
            piece,
            look: p.look,
        };
        let source = &reply[p.at.clone()];
        if brief::keeps(p, source) {
            drawn.extend(source.char_indices().map(|(i, c)| {
                let from = p.at.start + i;
                of(from, from + c.len_utf8(), c)
            }));
        } else if p.look.voice == Voice::Blank {
            drawn.push(of(p.at.start, p.at.end, ' '));
        }
    }
    drawn
}

/// Whether a sentence ends at `at`, with more of its line after it: at a
/// stop before a blank and what may start another. Not within a stretch
/// that's marked up, which would cut its marks apart, and never within
/// struck words, however many pieces they're in: the rest would read as if
/// it stood. Their closing `~~` isn't struck itself, so one may end there.
fn ends(drawn: &[Drawn], at: usize) -> bool {
    if drawn[at].look.struck {
        return false;
    }
    let closes = |c: char| matches!(c, '"' | '\'' | ')' | '”' | '’');
    let before = drawn[..=at]
        .iter()
        .rev()
        .find(|d| !(closes(d.c) || d.look.voice == Voice::Mark && d.c == '~'));
    let stops =
        before.is_some_and(|d| matches!(d.c, '.' | '!' | '?' | '…') && d.look.voice != Voice::Code);
    let next = &drawn[at + 1];
    let marked = next.piece == drawn[at].piece && next.look != Look::TEXT;
    let after = drawn[at + 1..].iter().find(|d| !d.c.is_whitespace());
    stops && !marked && next.c.is_whitespace() && after.is_none_or(|d| !d.c.is_lowercase())
}

#[cfg(test)]
mod tests {
    use super::{Block, Reply, drawn, gist, read};

    fn said(reply: &str) -> (String, String) {
        let gist = gist(reply).expect("it says something");
        (gist.words, gist.others)
    }

    /// The words of `reply` outside tables and code, one after the other.
    fn words(reply: &str) -> Vec<String> {
        let blocks = read(reply, Reply::Whole);
        let lines = blocks.iter().filter_map(|block| match block {
            Block::Line(line) => Some(line),
            Block::Fence(_) | Block::Table(_) => None,
        });
        let chars = lines.map(|line| drawn(reply, line).iter().map(|d| d.c).collect::<String>());
        let words: Vec<String> = chars.collect();
        words
            .join(" ")
            .split_whitespace()
            .map(String::from)
            .collect()
    }

    /// Each as a bot wrote it, in other words.
    #[test]
    fn a_reply_begins_with_what_came_of_the_work() {
        for (reply, words, others) in [
            (
                "I saw 13 threads and made one card.\n\n- **#2:** a form.",
                "I saw 13 threads and made one card.",
                "- **#2:** a form.",
            ),
            (
                "I ran `cargo test. All` in `core.rs`, twice. It exited with 0.",
                "I ran cargo test. All in core.rs, twice.",
                "It exited with 0.",
            ),
            (
                "Hi! I read all five files.",
                "I read all five files.",
                "Hi!",
            ),
            (
                "Done.\n\nThe export is in.",
                "The export is in.",
                "Done.\n\n",
            ),
            ("Done.", "Done.", ""),
            (
                "## Review\n\nTwo findings, e.g. a race. Both small.",
                "Two findings, e.g. a race.",
                "## Review\n\nBoth small.",
            ),
            ("# All tests pass\n", "All tests pass", ""),
            (
                "- [x] Fixed [the race](http://x.y)\n- Two",
                "Fixed the race",
                "- Two",
            ),
            (
                "- **Fixed it.** Tests pass.\n- Two",
                "Fixed it.",
                "- Tests pass.\n- Two",
            ),
            (
                "```\nls\n```\nIt lists files",
                "It lists files",
                "```\nls\n```\n",
            ),
        ] {
            let expected = (words.to_string(), others.to_string());
            assert_eq!(said(reply), expected, "{reply}");
        }
    }

    /// What a detail leaves out, its line says: nothing else is lost,
    /// wherever in the reply that sentence stands.
    #[test]
    fn a_reply_without_its_gist_has_all_its_other_words() {
        for reply in [
            "Hi! I read all five files. Two are **stale**.\n\nMore on `a.rs`.",
            "OK.\n\n> **Quoted words.** And more.\n\n1. One\n2. Two",
            "| a | b |\n|---|---|\n| 1 | 2 |\n\nThe table says it. All of it.",
            "**Done.** _All of it works._ Next: `ls`.",
            "Hey! [The report](http://x.y) is in.\nIt has two pages.",
            "# Report\n\nNo.\n\n* **Two things** are left.\n* One is big.",
        ] {
            let (gist, others) = said(reply);
            let cut: Vec<&str> = gist.split_whitespace().collect();
            let mut left = words(reply);
            let at = left.windows(cut.len()).position(|w| w == cut);
            let at = at.expect("the reply has its gist");
            left.drain(at..at + cut.len());
            assert_eq!(words(&others), left, "{reply}\n->\n{others}");
        }
    }

    /// What's left reads as it was marked up: no mark is cut from its other
    /// half.
    #[test]
    fn a_sentence_never_ends_inside_a_marked_stretch() {
        let (words, others) = said("**All good. Nothing broke.** It took a day.");
        assert_eq!(words, "All good. Nothing broke.");
        assert_eq!(others, "It took a day.");
        let (_, others) = said("It's in. **Two things** are left.");
        assert_eq!(others, "**Two things** are left.");
    }

    /// What forged tells the factory's lead of a run, too.
    #[test]
    fn the_first_sentence_is_the_one_the_lead_is_told() {
        for (reply, sentence) in forge_testkit::overview::FIRST_SENTENCES {
            let words = gist(reply).map(|gist| gist.words);
            assert_eq!(words.as_deref(), *sentence, "{reply:?}");
        }
    }

    #[test]
    fn a_struck_sentence_keeps_its_meaning_and_balanced_marks() {
        for (source, words, others) in [
            ("~~Ship today~~", "~~Ship today~~", ""),
            (
                "~~Ship today.~~ Ship tomorrow.",
                "~~Ship today.~~",
                "Ship tomorrow.",
            ),
            (
                "~~Ship today. Not tomorrow.~~ Wait for review.",
                "~~Ship today. Not tomorrow.~~",
                "Wait for review.",
            ),
            (
                "~~Ship **today.** Not tomorrow.~~ Wait for review.",
                "~~Ship today. Not tomorrow.~~",
                "Wait for review.",
            ),
            // The address leaves its blank, which the page flows into one.
            (
                "~~Read [the plan.](/plan) Not `the spec`. Ship.~~ Wait for review.",
                "~~Read the plan.  Not the spec. Ship.~~",
                "Wait for review.",
            ),
            ("**~~Ship today~~**", "~~Ship today~~", ""),
            ("- [x] ~~Ship today~~", "~~Ship today~~", ""),
        ] {
            assert_eq!(said(source), (words.into(), others.into()), "{source}");
        }
    }

    #[test]
    fn a_reply_without_words_has_none() {
        for reply in ["", "\n\n", "---", "```\nls\n```"] {
            assert_eq!(gist(reply), None, "{reply:?}");
        }
    }
}
