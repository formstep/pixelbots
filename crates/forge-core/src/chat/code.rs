//! Where code stands in a message (spec §6.2): what's in it is text, so it
//! names nobody, no card, and stops nothing (ADR 33). Only what's fenced or
//! between backticks is code here; how it's drawn is the client's.

use std::collections::HashMap;
use std::ops::Range;

/// The fewest marks that open a code block.
const FEWEST: usize = 3;
/// The columns before a `>` from which on it's no quote's.
const SET_IN: usize = 4;

/// Where code is in `text`, in order: each code block with the lines that
/// open and close it, and what's between backticks in any other line, with
/// them.
///
/// A block ends at a line of at least as many of the marks that opened it,
/// or with the quote it's in, or with the message.
pub(super) fn spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut block: Option<Block> = None;
    let mut next = 0;
    for line in text.split('\n') {
        let start = next;
        next += line.len() + 1;
        let (levels, words) = unquoted(line);
        if let Some(open) = &block {
            // Outside a quote, a `>` is code like the rest.
            let inside = match open.levels {
                0 => Some(line),
                its => (its == levels).then_some(words),
            };
            match inside {
                Some(code) if open.fence.closed_by(code) => {
                    spans.push(open.from..start + line.len());
                    block = None;
                    continue;
                }
                Some(_) => continue,
                None => {
                    spans.push(open.from..start);
                    block = None;
                }
            }
        }
        match Fence::opening(words) {
            Some(fence) => {
                block = Some(Block {
                    from: start,
                    levels,
                    fence,
                });
            }
            None => spans.extend(inline(line).map(|at| start + at.start..start + at.end)),
        }
    }
    spans.extend(block.map(|open| open.from..text.len()));
    spans
}

/// Those of `found`, each with where it is in `text`, that no code has.
pub(super) fn outside<T>(text: &str, mut found: Vec<(Range<usize>, T)>) -> Vec<(Range<usize>, T)> {
    if !found.is_empty() {
        let code = spans(text);
        found.retain(|(at, _)| {
            let next = code.partition_point(|code| code.end <= at.start);
            code.get(next).is_none_or(|code| !code.contains(&at.start))
        });
    }
    found
}

/// A code block that hasn't ended.
struct Block {
    from: usize,
    /// How many quotes it's in.
    levels: usize,
    fence: Fence,
}

/// The marks that open a code block.
struct Fence {
    mark: char,
    count: usize,
}

impl Fence {
    /// Those `line` opens one with, if it does. Backticks that close in
    /// their own line are code in it.
    fn opening(line: &str) -> Option<Self> {
        let words = line.trim_start_matches(BLANKS);
        let mark = words.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let after = words.trim_start_matches(mark);
        let count = words.len() - after.len();
        (count >= FEWEST && !after.contains(mark)).then_some(Self { mark, count })
    }

    fn closed_by(&self, line: &str) -> bool {
        let words = line.trim();
        words.len() >= self.count && words.chars().all(|c| c == self.mark)
    }
}

const BLANKS: [char; 2] = [' ', '\t'];

/// How many quotes `line` is in, and what it says right of their `>`s.
fn unquoted(line: &str) -> (usize, &str) {
    let (mut levels, mut words) = (0, line);
    loop {
        let after = words.trim_start_matches(BLANKS);
        let blanks = &words[..words.len() - after.len()];
        // Only between two `>`s: a list may set in the first by any.
        let far = levels > 0 && (blanks.len() >= SET_IN || blanks.contains('\t'));
        let Some(quoted) = after.strip_prefix('>').filter(|_| !far) else {
            return (levels, words);
        };
        words = match quoted.strip_prefix(' ') {
            Some(words) => words,
            None if quoted.is_empty() || quoted.starts_with('>') => quoted,
            None => return (levels, words),
        };
        levels += 1;
    }
}

/// Where in `line` code is: from some backticks to the next as many. Those
/// that never close are text, and so is one after a backslash.
fn inline(line: &str) -> impl Iterator<Item = Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    let mut from = 0;
    while let Some(found) = line[from..].find('`') {
        let start = from + found;
        let after = line[start..].trim_start_matches('`');
        from = line.len() - after.len();
        runs.push(start..from);
    }
    // Read from the last, each knows where the next as long ends, so a line
    // of backticks that never close is read once.
    let mut later: HashMap<usize, usize> = HashMap::new();
    let mut codes: Vec<Range<usize>> = Vec::new();
    for run in runs.into_iter().rev() {
        let before = line[..run.start].bytes().rev();
        let escaped = before.take_while(|b| *b == b'\\').count() % 2;
        let start = run.start + escaped;
        if let Some(end) = later.get(&(run.end - start)) {
            codes.push(start..*end);
        }
        later.insert(run.len(), run.end);
    }
    // What starts inside another is that one's.
    let mut until = 0;
    codes.into_iter().rev().filter(move |code| {
        let apart = code.start >= until;
        if apart {
            until = code.end;
        }
        apart
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The code in `text`, each as it's written.
    fn code(text: &str) -> Vec<&str> {
        spans(text).into_iter().map(|at| &text[at]).collect()
    }

    #[test]
    fn a_block_ends_only_at_as_many_of_its_own_marks() {
        for (text, block) in [
            ("a\n```\nb\n```\nc", "```\nb\n```"),
            ("````md\n```\nb\n```\n````\nc", "````md\n```\nb\n```\n````"),
            ("```\nb\n`````  \nc", "```\nb\n`````  "),
            ("~~~\n```\nb\n~~\n~~~\nc", "~~~\n```\nb\n~~\n~~~"),
            ("```\n~~~\nb\n```\nc", "```\n~~~\nb\n```"),
            ("```\nb\n``` c\n```\nd", "```\nb\n``` c\n```"),
            ("```\r\nb\r\n```\r\nc", "```\r\nb\r\n```\r"),
            ("- a\n  ```\n  b\n  ```\nc", "  ```\n  b\n  ```"),
            ("```\n> ```\nb\n```\nc", "```\n> ```\nb\n```"),
        ] {
            assert_eq!(code(text), [block], "{text:?}");
        }
    }

    #[test]
    fn a_block_that_never_ends_goes_on_to_the_end() {
        for text in ["```\nb\n\nc", "~~~ sh\nb\n```\n", "````\nb\n```", "```"] {
            assert_eq!(code(text), [text], "{text:?}");
        }
    }

    #[test]
    fn a_block_in_a_quote_ends_with_it() {
        for (text, block) in [
            ("> ```\n> b\n> ```\n> c", "> ```\n> b\n> ```"),
            ("> ```\n> b\nc", "> ```\n> b\n"),
            (">> ~~~\n> > b\n> c", ">> ~~~\n> > b\n"),
        ] {
            assert_eq!(code(text), [block], "{text:?}");
        }
        assert_eq!(code("> ```\n> b\n```\nc"), ["> ```\n> b\n", "```\nc"]);
    }

    #[test]
    fn in_a_line_code_is_between_as_many_backticks() {
        for (text, codes) in [
            ("a `b` c `d`", &["`b`", "`d`"][..]),
            ("``a ` b`` c", &["``a ` b``"]),
            ("```a``` b", &["```a```"]),
            ("`a `` b` c``", &["`a `` b`"]),
            ("\\`a` b`", &["` b`"]),
            ("\\``a`", &["`a`"]),
            ("\\\\`a`", &["`a`"]),
            ("`a\nb`", &[]),
            ("`a", &[]),
            ("``a`", &[]),
            ("a ``` b", &[]),
            ("~~a~~ ~~~b~~~", &[]),
            ("    a", &[]),
        ] {
            assert_eq!(code(text), codes, "{text:?}");
        }
    }

    /// Read in time with the square of their length, these would take
    /// minutes.
    #[test]
    fn a_long_message_of_open_marks_is_read_once() {
        for piece in [
            "`a ", "` `` ", "\\", "> ", "```\n", "> ```\n", "~~~\n>", "`",
        ] {
            spans(&piece.repeat(200_000));
        }
        let ticks: String = (1..600).map(|n| "`".repeat(n) + " ").collect();
        assert_eq!(spans(&ticks), []);
    }
}
