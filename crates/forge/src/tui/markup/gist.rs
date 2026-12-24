//! What a reply says first: the sentence a line about it has room for, its
//! marks left out. Which words of a reply matter most isn't judged: bots say
//! what came of their work before the rest.

use super::{Block, Line, Look, Reply, Rule, Voice, read};

/// The first sentence of a reply that says something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gist<'a> {
    /// Its words, as they're read.
    pub words: String,
    /// What the reply goes on with after it.
    pub rest: &'a str,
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
pub fn gist(reply: &str) -> Option<Gist<'_>> {
    let blocks = read(reply, Reply::Whole);
    let lines = || {
        blocks.iter().filter_map(|block| match block {
            Block::Line(line) if line.rule != Some(Rule::Across) => Some(line),
            Block::Line(_) | Block::Fence(_) | Block::Table(_) => None,
        })
    };
    let said = || {
        let said = lines().filter(|line| !line.is_heading());
        said.flat_map(|line| sentences(reply, line))
    };
    said()
        .find(|gist| gist.words.contains(' '))
        .or_else(|| said().next())
        .or_else(|| lines().flat_map(|line| sentences(reply, line)).next())
}

/// The sentences of a line of `reply`, in order.
fn sentences<'a>(reply: &'a str, line: &Line) -> Vec<Gist<'a>> {
    let drawn = drawn(reply, line);
    let mut found = Vec::new();
    let mut start = 0;
    for at in 0..drawn.len() {
        let last = at + 1 == drawn.len();
        if !last && !ends(&drawn, at) {
            continue;
        }
        let words: String = drawn[start..=at].iter().map(|d| d.c).collect();
        let rest = if last {
            // The marks that close its last words are a part of its line.
            let after = &reply[drawn[at].to..];
            after.split_once('\n').map_or("", |(_, rest)| rest)
        } else {
            reply[drawn[at + 1].from..].trim_start()
        };
        let words = words.trim();
        if !words.is_empty() {
            let words = words.to_string();
            found.push(Gist { words, rest });
        }
        start = at + 1;
    }
    found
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
        match p.look.voice {
            Voice::Words | Voice::Heading | Voice::Link | Voice::Code => {
                let chars = reply[p.at.clone()].char_indices();
                drawn.extend(chars.map(|(i, c)| {
                    let from = p.at.start + i;
                    of(from, from + c.len_utf8(), c)
                }));
            }
            Voice::Blank => drawn.push(of(p.at.start, p.at.end, ' ')),
            Voice::Ticks | Voice::Marker | Voice::Mark | Voice::Address => {}
        }
    }
    drawn
}

/// Whether a sentence ends at `at`, with more of its line after it: at a
/// stop before a blank and what may start another. Not within a stretch
/// that's marked up, which would cut its marks apart.
fn ends(drawn: &[Drawn], at: usize) -> bool {
    let closes = |c: char| matches!(c, '"' | '\'' | ')' | '”' | '’');
    let before = drawn[..=at].iter().rev().find(|d| !closes(d.c));
    let stops =
        before.is_some_and(|d| matches!(d.c, '.' | '!' | '?' | '…') && d.look.voice != Voice::Code);
    let next = &drawn[at + 1];
    let marked = next.piece == drawn[at].piece && next.look != Look::TEXT;
    let after = drawn[at + 1..].iter().find(|d| !d.c.is_whitespace());
    stops && !marked && next.c.is_whitespace() && after.is_none_or(|d| !d.c.is_lowercase())
}

#[cfg(test)]
mod tests {
    use super::gist;

    fn said(reply: &str) -> (String, &str) {
        let gist = gist(reply).expect("it says something");
        (gist.words, gist.rest)
    }

    /// Each as a bot wrote it, in other words.
    #[test]
    fn a_reply_begins_with_what_came_of_the_work() {
        for (reply, words, rest) in [
            (
                "I saw 13 threads and made one card.\n\n- **#2:** a form.",
                "I saw 13 threads and made one card.",
                "\n- **#2:** a form.",
            ),
            (
                "I ran `cargo test. All` in `core.rs`, twice. It exited with 0.",
                "I ran cargo test. All in core.rs, twice.",
                "It exited with 0.",
            ),
            ("Hi! I read all five files.", "I read all five files.", ""),
            ("Done.\n\nThe export is in.", "The export is in.", ""),
            ("Done.", "Done.", ""),
            (
                "## Review\n\nTwo findings, e.g. a race. Both small.",
                "Two findings, e.g. a race.",
                "Both small.",
            ),
            ("# All tests pass\n", "All tests pass", ""),
            (
                "- [x] Fixed [the race](http://x.y)\n- Two",
                "Fixed the race",
                "- Two",
            ),
            ("```\nls\n```\nIt lists files", "It lists files", ""),
        ] {
            assert_eq!(said(reply), (words.to_string(), rest), "{reply}");
        }
    }

    /// What's left reads as it was marked up: no mark is cut from its other
    /// half.
    #[test]
    fn a_sentence_never_ends_inside_a_marked_stretch() {
        let (words, rest) = said("**All good. Nothing broke.** It took a day.");
        assert_eq!(words, "All good. Nothing broke.");
        assert_eq!(rest, "It took a day.");
        let (_, rest) = said("It's in. **Two things** are left.");
        assert_eq!(rest, "**Two things** are left.");
    }

    #[test]
    fn a_reply_without_words_has_none() {
        for reply in ["", "\n\n", "---", "```\nls\n```"] {
            assert_eq!(gist(reply), None, "{reply:?}");
        }
    }
}
