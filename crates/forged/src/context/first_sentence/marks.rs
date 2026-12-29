//! The words of a paragraph without what marks them up, each with the
//! stretch it was marked up in. How marks look is the clients' to decide.

use forge_text::code::{End, inline};
use std::ops::Range;

/// What stands on both sides of words it marks up.
const MARKS: [&str; 6] = ["~~", "***", "**", "*", "__", "_"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Char {
    pub c: char,
    pub code: bool,
    /// The outermost stretch it's in: a number of its own.
    pub stretch: Option<usize>,
    /// In code or after a backslash, where it marks nothing up.
    literal: bool,
}

impl Char {
    fn is(self, mark: char) -> bool {
        self.c == mark && !self.literal
    }
}

/// The words of `lines`, a blank between each two. A mark closes on the line
/// it opens on, or it's none and stays.
pub(super) fn read(lines: &[&str]) -> Vec<Char> {
    let mut out = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        if row > 0 {
            out.push(Char {
                c: ' ',
                code: false,
                stretch: None,
                literal: true,
            });
        }
        unmarked(&characters(line), None, &mut out);
    }
    out
}

/// The characters of `line`, without the backticks around code and the
/// backslashes that keep a mark as written.
fn characters(line: &str) -> Vec<Char> {
    let mut found = Vec::new();
    let mut from = 0;
    for code in inline(line, &(0..line.len()), End::Ended) {
        outside_code(&line[from..code.at.start], &mut found);
        let words = code.at.start + code.ticks..code.at.end - code.ticks;
        found.extend(line[words].chars().map(|c| Char {
            c,
            code: true,
            stretch: None,
            literal: true,
        }));
        from = code.at.end;
    }
    outside_code(&line[from..], &mut found);
    found
}

fn outside_code(words: &str, found: &mut Vec<Char>) {
    let mut chars = words.chars().peekable();
    while let Some(c) = chars.next() {
        let kept = match c {
            '\\' => chars.next_if(|c| r"*_~[]<>#\|`".contains(*c)),
            _ => None,
        };
        found.push(Char {
            c: kept.unwrap_or(c),
            code: false,
            stretch: None,
            literal: c == '\\',
        });
    }
}

/// Adds `words`, which are in `stretch`, to `out` without their marks. A
/// `~~` stays: without it struck words would say the opposite.
fn unmarked(words: &[Char], stretch: Option<usize>, out: &mut Vec<Char>) {
    // Those that close nowhere further on, so each is looked for once.
    let mut unclosed = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let inside = stretch.or(Some(out.len()));
        let before = at.checked_sub(1).map(|before| words[before].c);
        let opens = before.is_none_or(|c| c.is_whitespace() || "([\"'".contains(c));
        let picture = usize::from(words[at].is('!'));
        if (opens || picture > 0)
            && let Some((label, len)) = link(&words[at + picture..])
        {
            let from = at + picture;
            unmarked(&words[from + label.start..from + label.end], inside, out);
            at = from + len;
        } else if opens && let Some((mark, inner)) = marked(words, at, &mut unclosed) {
            let tildes = |out: &mut Vec<Char>| {
                let struck = words[at..at + mark.len()].iter().filter(|c| c.c == '~');
                out.extend(struck.map(|c| Char {
                    stretch: inside,
                    ..*c
                }));
            };
            tildes(out);
            unmarked(&words[inner.clone()], inside, out);
            tildes(out);
            at = inner.end + mark.len();
        } else {
            out.push(Char {
                stretch,
                ..words[at]
            });
            at += 1;
        }
    }
}

/// The mark that opens at `at` and the words up to where it closes: after a
/// word and not before another. None that's in `unclosed`.
fn marked(
    words: &[Char],
    at: usize,
    unclosed: &mut Vec<&'static str>,
) -> Option<(&'static str, Range<usize>)> {
    let c = words[at].c;
    // Only these are counted: a row of brackets would be at each of them.
    if !matches!(c, '~' | '*' | '_') {
        return None;
    }
    let run = |at: usize| words[at..].iter().take_while(|w| w.is(c)).count();
    let len = run(at);
    let mark = MARKS
        .into_iter()
        .find(|mark| mark.len() == len && mark.starts_with(c))?;
    let from = at + len;
    // Not in `**/*.rs`.
    let first = words.get(from)?;
    let opens = !first.c.is_whitespace() && (first.literal || !"/\\.".contains(first.c));
    if !opens || unclosed.contains(&mark) {
        return None;
    }
    let mut next = from;
    while next < words.len() {
        let closing = run(next);
        let end = next + closing;
        // Three stars close bold words and italic ones in them.
        let fits = closing == len || (closing == 3 && c == '*');
        if fits
            && !words[next - 1].c.is_whitespace()
            && words.get(end).is_none_or(|w| !w.c.is_alphanumeric())
        {
            let inner = from..end - len;
            // `__init__` is a name.
            let is_name = c == '_' && !words[inner.clone()].iter().any(|w| w.c.is_whitespace());
            return (!is_name).then_some((mark, inner));
        }
        next = end.max(next + 1);
    }
    unclosed.push(mark);
    None
}

/// Where the words of the link `words` start with are, and how long it is
/// with its address.
fn link(words: &[Char]) -> Option<(Range<usize>, usize)> {
    let is = |at: usize, mark| words.get(at).is_some_and(|w: &Char| w.is(mark));
    if !is(0, '[') || words.get(1)?.c.is_whitespace() {
        return None;
    }
    let close = (1..words.len()).find(|at| is(*at, '[') || is(*at, ']'))?;
    if close == 1 || !is(close, ']') || !is(close + 1, '(') {
        return None;
    }
    let mut open = 0;
    for at in close + 1..words.len() {
        if is(at, '(') {
            open += 1;
        } else if is(at, ')') {
            open -= 1;
        } else if is(at, '[') {
            return None;
        }
        if open == 0 {
            // Without any of these it's words: `[a](b)`.
            let address = &words[close + 2..at];
            let points = address.iter().any(|w| "/.:#".contains(w.c));
            return points.then_some((1..close, at + 1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::read;

    fn words(line: &str) -> String {
        read(&[line]).iter().map(|c| c.c).collect()
    }

    #[test]
    fn words_lose_their_marks_but_for_tildes() {
        for (line, shown) in [
            ("**a** *b* ***c*** __d e__ _f g_", "a b c d e f g"),
            ("**a *b*** and *c **d***", "a b and c d"),
            ("~~a **b**~~ **~~c~~**", "~~a b~~ ~~c~~"),
            ("`**a**` ``b ` c`` **`.env`**", "**a** b ` c .env"),
            (r"\*a\* \`b\` \~~c~~ \d", r"*a* `b` ~~c~~ \d"),
            ("[a *b*](/c_(d)) ([e](#f)) ![g](h.png)", "a b (e) g"),
        ] {
            assert_eq!(words(line), shown, "{line:?}");
        }
    }

    #[test]
    fn what_only_looks_like_a_mark_stays() {
        for line in [
            "2 * 3 * 4",
            "**/*.rs and *.rs",
            "**never closed",
            "a**b** and __init__",
            "~a~ and ~~~",
            "[a](b) [a][b] [ ](/c) [a](/b",
        ] {
            assert_eq!(words(line), line, "{line:?}");
        }
        let lines: String = read(&["~~a", "b~~"]).iter().map(|c| c.c).collect();
        assert_eq!(lines, "~~a b~~");
        assert!(read(&["~~a", "b~~"]).iter().all(|c| c.stretch.is_none()));
    }

    /// Read in time with the square of their length, these would take
    /// minutes.
    #[test]
    fn a_long_line_of_open_marks_is_read_once() {
        for mark in [
            "**a ", "*a ", "~~a ", "_a ", "[", "[a](", "[a](/b ", "![a", "\\", "*a **b ",
        ] {
            let line = mark.repeat(100_000);
            assert!(!read(&[&line]).is_empty(), "{mark:?}");
        }
    }
}
