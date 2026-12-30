//! What a reply says first: the sentence a line about it has room for, its
//! marks left out but for `~~`. Which words matter most isn't judged: bots say
//! what came of their work before the rest (ADR 41). The terminal shows it,
//! and forged tells it to the factory's lead.

use super::{Block, Line, Look, Reply, Rule, Voice, brief, read};
use crate::code::{indentation, quotes};

/// The first sentence of a reply, with any of one word before it. What that
/// is, `forge_testkit::overview::FIRST_SENTENCES` says for all who show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gist {
    /// Its words, as they're read.
    pub words: String,
    /// The reply without it: all the others, marked up as they were.
    pub others: String,
}

/// Lines that are read as one, never none: a heading, or what goes on from
/// one line to the next.
type Paragraph<'a> = Vec<&'a Line>;

/// A drawn character: its bytes in the reply, and how it looks. A line's
/// end is a blank that goes on to the next line's words.
struct Drawn {
    c: char,
    from: usize,
    to: usize,
    look: Look,
}

/// The gist of `reply`. Nothing of a reply without words.
pub fn gist(reply: &str) -> Option<Gist> {
    let blocks = read(reply, Reply::Whole);
    let paragraphs = paragraphs(&blocks);
    let said = paragraphs.iter().filter(|lines| !lines[0].heading);
    first(reply, said).or_else(|| paragraphs.iter().find_map(|lines| first(reply, [lines])))
}

/// The lines of `blocks` outside tables and code, by paragraph.
fn paragraphs(blocks: &[Block]) -> Vec<Paragraph<'_>> {
    let mut found: Vec<Paragraph<'_>> = Vec::new();
    let mut above: Option<&Line> = None;
    for block in blocks {
        let line = match block {
            Block::Line(line) if line.rule != Some(Rule::Across) && !line.is_blank() => line,
            Block::Line(_) | Block::Fence(_) | Block::Table(_) => {
                above = None;
                continue;
            }
        };
        match found.last_mut() {
            Some(lines) if above.is_some_and(|above| goes_on(above, line)) => lines.push(line),
            _ => found.push(vec![line]),
        }
        above = Some(line);
    }
    found
}

/// Whether `line`, right under `above`, is in the same paragraph.
fn goes_on(above: &Line, line: &Line) -> bool {
    let quote = |line: &Line| line.quote.as_ref().map(|q| (q.indent, q.levels));
    let item = line.pieces.iter().any(|p| p.look.voice == Voice::Marker);
    !above.heading && !line.heading && !item && quote(above) == quote(line)
}

/// The sentences `paragraphs` start with, up to one of more than a word.
fn first<'a>(reply: &str, paragraphs: impl IntoIterator<Item = &'a Paragraph<'a>>) -> Option<Gist> {
    let mut words = String::new();
    let mut cuts = Vec::new();
    for lines in paragraphs {
        let drawn = drawn(reply, lines);
        let (mut end, mut long) = (0, false);
        while end < drawn.len() && !long {
            let from = end;
            let last = (from..drawn.len() - 1).find(|at| ends(&drawn, *at));
            end = last.map_or(drawn.len(), |at| at + 1);
            let sentence: String = drawn[from..end].iter().map(|d| d.c).collect();
            let before = words.len();
            for word in sentence.split_whitespace() {
                long = words.len() > before;
                if !words.is_empty() {
                    words.push(' ');
                }
                words.push_str(word);
            }
        }
        cuts.push((drawn, end));
        if long {
            break;
        }
    }
    if words.is_empty() {
        return None;
    }
    cuts.retain(|(_, end)| *end > 0);
    let others = without(reply, &cuts);
    Some(Gist { words, others })
}

/// `reply` without `cuts`: of each paragraph, in order, its first so many
/// characters. The marks that open its line stay with the words after them,
/// and go with them if there are none.
fn without(reply: &str, cuts: &[(Vec<Drawn>, usize)]) -> String {
    /// What may open a stretch that's marked up, right before its words.
    const OPENS: [char; 8] = ['*', '_', '~', '`', '!', '[', '<', '\\'];
    let mut before = reply;
    // What stays after the cuts made so far, its last character first: a
    // reply may be thousands of single words, and each cut takes some off
    // its start.
    let mut after: Vec<char> = Vec::new();
    for (drawn, cut) in cuts.iter().rev() {
        // A list item's words begin with the blank after its marker, which
        // stays.
        let first = drawn[..*cut].iter().find(|d| !d.c.is_whitespace());
        let from = first.map_or(drawn[0].from, |d| d.from);
        if let Some(next) = drawn.get(*cut) {
            let next = if next.c == '\n' { next.to } else { next.from };
            after.extend(before[next..].chars().rev());
            while after.pop_if(|c| c.is_whitespace()).is_some() {}
            before = before[..from].trim_end_matches(OPENS);
            continue;
        }
        // All its lines go, with the break that ends them and one of the two
        // blank lines they stood between.
        let to = drawn[*cut - 1].to;
        let end = before[to..].find('\n').map_or(before.len(), |at| to + at);
        after.extend(before[end..].chars().rev());
        before = &before[..before[..from].rfind('\n').map_or(0, |at| at + 1)];
        after.pop_if(|c| *c == '\n');
        if before.is_empty() || before.ends_with("\n\n") {
            after.pop_if(|c| *c == '\n');
        }
    }
    before.chars().chain(after.into_iter().rev()).collect()
}

/// The characters of `lines` that are words of them, and the line ends
/// between them.
fn drawn(reply: &str, lines: &[&Line]) -> Vec<Drawn> {
    let mut drawn = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        if row > 0 {
            drawn.extend(line_end(reply, line));
        }
        for piece in &line.pieces {
            let source = &reply[piece.at.clone()];
            if !brief::keeps(piece, source) {
                continue;
            }
            drawn.extend(source.char_indices().map(|(i, c)| Drawn {
                c,
                from: piece.at.start + i,
                to: piece.at.start + i + c.len_utf8(),
                look: piece.look,
            }));
        }
    }
    drawn
}

/// The line end before `line`, with the marks of the quote it's in.
fn line_end(reply: &str, line: &Line) -> Option<Drawn> {
    let from = reply[..line.pieces.first()?.at.start].rfind('\n')?;
    let (blanks, _) = indentation(&reply[from + 1..]);
    let words = from + 1 + blanks;
    let marks = line.quote.as_ref().and_then(|_| quotes(&reply[words..]));
    Some(Drawn {
        c: '\n',
        from,
        to: words + marks.map_or(0, |(_, marks)| marks),
        look: Look::TEXT,
    })
}

/// Whether two characters side by side are in one stretch that's marked up.
fn in_one_stretch(a: Look, b: Look) -> bool {
    (a.bold && b.bold) || (a.italic && b.italic) || (a.voice == b.voice && a.voice != Voice::Words)
}

/// Whether a sentence ends at `at`, with more of its paragraph after it: at
/// a stop before a blank and what may start another. Not within a stretch
/// that's marked up, which would cut its marks apart, and never within
/// struck words, however many pieces they're in: the rest would read as if
/// it stood. Their closing `~~` isn't struck itself, so one may end there.
fn ends(drawn: &[Drawn], at: usize) -> bool {
    let next = &drawn[at + 1];
    if drawn[at].look.struck || !next.c.is_whitespace() || in_one_stretch(drawn[at].look, next.look)
    {
        return false;
    }
    let closes = |c: char| matches!(c, '"' | '\'' | ')' | '”' | '’');
    let before = drawn[..=at]
        .iter()
        .rev()
        .find(|d| !(closes(d.c) || d.look.voice == Voice::Mark && d.c == '~'));
    let stops =
        before.is_some_and(|d| matches!(d.c, '.' | '!' | '?' | '…') && d.look.voice != Voice::Code);
    // Looked for only after a stop: a run of blanks is long at each of them.
    let after = || drawn[at + 1..].iter().find(|d| !d.c.is_whitespace());
    stops && after().is_none_or(|d| !d.c.is_lowercase())
}

#[cfg(test)]
mod tests {
    use super::{Reply, drawn, gist, paragraphs, read};

    fn said(reply: &str) -> (String, String) {
        let gist = gist(reply).expect("it says something");
        (gist.words, gist.others)
    }

    /// The words of `reply` outside tables and code, one after the other.
    fn words(reply: &str) -> Vec<String> {
        let blocks = read(reply, Reply::Whole);
        let chars = |lines: &Vec<_>| drawn(reply, lines).iter().map(|d| d.c).collect();
        let words: Vec<String> = paragraphs(&blocks).iter().map(chars).collect();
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
                "Yes. It touches the export. More.",
                "Yes. It touches the export.",
                "More.",
            ),
            (
                "# Export\n\nDone.\n\n- **It's in.** More.\n- Two",
                "Done. It's in.",
                "# Export\n\n- More.\n- Two",
            ),
            (
                "Checked:\n\n```\nls\n```\n\nIt lists files.\n\nMore.",
                "Checked: It lists files.",
                "```\nls\n```\n\nMore.",
            ),
            ("Done.", "Done.", ""),
            (
                "See [the plan.](/plan) Then ship.",
                "See the plan.",
                "Then ship.",
            ),
            (
                "![The plan.](/plan.png) Then ship.",
                "The plan.",
                "Then ship.",
            ),
            (
                "Semicolons,\nnot commas. **Really** so.\nMore.",
                "Semicolons, not commas.",
                "**Really** so.\nMore.",
            ),
            (
                "> - Fixed the race.\n>   **Tests** pass.\n> - Two",
                "Fixed the race.",
                "> - **Tests** pass.\n> - Two",
            ),
            (
                "Fixed the race,\r\nas asked.\r\n\r\nTests pass.",
                "Fixed the race, as asked.",
                "Tests pass.",
            ),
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
        let (words, others) = said("**See [the plan.](/plan) Then ship.** It took a day.");
        assert_eq!(words, "See the plan. Then ship.");
        assert_eq!(others, "It took a day.");
    }

    /// The iPhone app is held to the same ones.
    #[test]
    fn the_first_sentence_is_the_one_the_examples_say() {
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
            (
                "~~Read [the plan.](/plan) Not `the spec`. Ship.~~ Wait for review.",
                "~~Read the plan. Not the spec. Ship.~~",
                "Wait for review.",
            ),
            ("**~~Ship today~~**", "~~Ship today~~", ""),
            ("- [x] ~~Ship today~~", "~~Ship today~~", ""),
        ] {
            assert_eq!(said(source), (words.into(), others.into()), "{source}");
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
            assert_eq!(said(reply).0, "It lists files", "{reply:?}");
        }
    }

    /// forged reads each one a bot wrote, however long.
    #[test]
    fn a_long_reply_is_read_once() {
        const MANY: usize = 300_000;
        let words = "word\n\n".repeat(MANY);
        let (gist, others) = said(&words);
        assert_eq!(gist.split(' ').count(), MANY);
        assert_eq!(others, "");
        let blanks = format!("One{}two. Three.", " ".repeat(MANY));
        assert_eq!(said(&blanks), ("One two.".into(), "Three.".into()));
    }

    #[test]
    fn whatever_a_bot_writes_can_be_read() {
        let found = forge_testkit::random::card_texts().filter_map(|text| gist(&text));
        assert!(found.count() > 1_000);
    }

    #[test]
    fn a_reply_without_words_has_none() {
        for reply in ["", "\n\n", "---", "```\nls\n```"] {
            assert_eq!(gist(reply), None, "{reply:?}");
        }
    }
}
