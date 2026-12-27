//! Where code stands in a message: what opens and closes a code block, the
//! quotes one may be in, and the code between backticks in a line. How code
//! looks is the TUI's to decide, not this module's.

use std::collections::HashMap;
use std::ops::Range;

/// The columns a tab that starts a line takes.
const TAB: usize = 4;
/// A line set in by this many columns more than what it's in keeps its own
/// spaces: it's set in on purpose.
pub const SET_IN: usize = 4;
/// The fewest marks that open a code block.
const FEWEST: usize = 3;

/// The blanks `line` starts with: their bytes, and the columns they take.
pub fn indentation(line: &str) -> (usize, usize) {
    let blanks = line.bytes().take_while(|b| matches!(b, b' ' | b'\t'));
    blanks.fold((0, 0), |(bytes, columns), b| {
        (bytes + 1, columns + if b == b'\t' { TAB } else { 1 })
    })
}

/// The quote `words` start with: its levels, and the bytes of its `>`s and
/// the spaces after them.
pub fn quotes(words: &str) -> Option<(usize, usize)> {
    let mut levels = 0;
    let mut marks = 0;
    loop {
        let (blanks, columns) = indentation(&words[marks..]);
        let Some(after) = words[marks + blanks..].strip_prefix('>') else {
            break;
        };
        let space = usize::from(after.starts_with(' '));
        if columns >= SET_IN || (space == 0 && !after.is_empty() && !after.starts_with('>')) {
            break;
        }
        levels += 1;
        marks += blanks + 1 + space;
    }
    (levels > 0).then_some((levels, marks))
}

/// The marks that open a code block, which as many close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marks {
    mark: char,
    count: usize,
}

impl Marks {
    /// The marks of the code block `words`, a line without the spaces
    /// before it, opens, if it does.
    pub fn opening(words: &str) -> Option<Self> {
        let mark = words.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let count = leading(words, mark);
        (count >= FEWEST && !words[count..].contains(mark)).then_some(Self { mark, count })
    }

    /// Whether `line` closes the block these opened.
    pub fn closed_by(self, line: &str) -> bool {
        let words = line.trim();
        let count = leading(words, self.mark);
        count >= self.count && count == words.len()
    }

    /// How many there are, a byte each.
    pub fn count(self) -> usize {
        self.count
    }
}

/// How many of the one-byte `mark` `words` starts with.
fn leading(words: &str, mark: char) -> usize {
    words.len() - words.trim_start_matches(mark).len()
}

/// Whether a line is all there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Ended,
    /// Its bot is still writing it: a mark that's open may still close.
    Open,
}

/// Code between backticks in a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inline {
    /// Where it is, its backticks too.
    pub at: Range<usize>,
    /// How many backticks stand on a side.
    pub ticks: usize,
    /// Whether they stand after it too.
    pub closed: bool,
}

/// The code in the line of `text` at `at`: from some backticks to the next
/// as many, and in a line that's still open, from some that don't close to
/// its end.
pub fn inline(text: &str, at: &Range<usize>, end: End) -> Vec<Inline> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    let mut from = at.start;
    while let Some(found) = text[from..at.end].find('`') {
        let start = from + found;
        let ticks = text[start..at.end].bytes().take_while(|b| *b == b'`');
        from = start + ticks.count();
        runs.push(start..from);
    }
    // Where the next run as long as each one ends, read from the last, so
    // a line of backticks that never close is read once. After a backslash
    // the first backtick of a run opens nothing.
    let mut later: HashMap<usize, usize> = HashMap::new();
    let mut opens: Vec<(usize, Option<usize>)> = runs
        .iter()
        .rev()
        .map(|run| {
            let ticks = run.len() - usize::from(is_escaped(&text[at.start..run.start]));
            let close = later.get(&ticks).copied();
            later.insert(run.len(), run.end);
            (ticks, close)
        })
        .collect();
    opens.reverse();
    let mut codes: Vec<Inline> = Vec::new();
    for (run, (ticks, close)) in runs.iter().zip(opens) {
        let inside = codes.last().is_some_and(|code| run.start < code.at.end);
        if inside || ticks == 0 {
            continue;
        }
        let start = run.end - ticks;
        if let Some(end) = close {
            codes.push(Inline {
                at: start..end,
                ticks,
                closed: true,
            });
        } else if end == End::Open {
            codes.push(Inline {
                at: start..at.end,
                ticks,
                closed: false,
            });
            break;
        }
    }
    codes
}

/// Whether a backslash ends `before` that isn't after one itself.
fn is_escaped(before: &str) -> bool {
    before.bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1
}
