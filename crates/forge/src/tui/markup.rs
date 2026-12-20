//! What a bot marks up in its message: bold, inline code, list items and
//! code blocks, each with where in the message it came from. Anything else,
//! and any mark that doesn't close, is text as written. Only a bot's own
//! message is read this way: an ask never is. How a piece looks on screen
//! is the view's to decide, not this module's.

use std::collections::HashMap;
use std::ops::Range;

/// The columns a tab that starts a line takes.
const TAB: usize = 4;
/// The fewest backticks that open a code block.
const FENCE: usize = 3;
/// The most digits of a list item's number.
const DIGITS: usize = 9;
/// A line this many columns past its list item's words keeps its own
/// spaces: it's set in on purpose.
const SET_IN: usize = 4;

/// What a stretch of a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Text,
    Bold,
    /// A list item's marker, or the backticks around code.
    Mark,
}

/// A stretch of a line, by its bytes in the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub at: Range<usize>,
    pub look: Look,
}

/// A line of the message outside code blocks. A blank one has no pieces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    /// The columns before its first word.
    pub indent: usize,
    /// The columns before the words it wraps to the rows below.
    pub hang: usize,
    pub pieces: Vec<Piece>,
}

/// A code block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    /// Its opening line, without the spaces before it.
    pub opening: Range<usize>,
    /// The language it names; empty if it names none.
    pub language: Range<usize>,
    /// Each line of code, without the spaces the opening line has too.
    pub code: Vec<Range<usize>>,
    /// Its closing line; `None` if the message ends first.
    pub closing: Option<Range<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Line(Line),
    Fence(Fence),
}

/// What `text` marks up, in order: a block for each line and code block.
pub fn read(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut items = Vec::new();
    let mut lines = lines(text);
    while let Some(at) = lines.next() {
        let block = match fence(text, &at, &mut lines) {
            Some(fence) => Block::Fence(fence),
            None => Block::Line(line(text, at, &mut items)),
        };
        blocks.push(block);
    }
    blocks
}

/// The lines of `text` with nothing read in them.
pub fn as_written(text: &str) -> Vec<Line> {
    lines(text)
        .map(|at| {
            let (blanks, indent) = indentation(&text[at.clone()]);
            written(at.start + blanks..at.end, indent)
        })
        .collect()
}

/// Where each line of `text` is, without its line break.
fn lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut from = 0;
    text.split('\n').map(move |line| {
        let at = from..from + line.len();
        from = at.end + 1;
        at
    })
}

/// A line of the one stretch `at`, set in by `indent`.
fn written(at: Range<usize>, indent: usize) -> Line {
    if at.is_empty() {
        return Line::default();
    }
    let pieces = vec![Piece {
        at,
        look: Look::Text,
    }];
    Line {
        indent,
        hang: indent,
        pieces,
    }
}

/// The blanks `line` starts with: their bytes, and the columns they take.
fn indentation(line: &str) -> (usize, usize) {
    let blanks = line.bytes().take_while(|b| matches!(b, b' ' | b'\t'));
    blanks.fold((0, 0), |(bytes, columns), b| {
        (bytes + 1, columns + if b == b'\t' { TAB } else { 1 })
    })
}

/// How many backticks `text` starts with.
fn ticks(text: &str) -> usize {
    text.bytes().take_while(|b| *b == b'`').count()
}

/// The code block the line at `at` opens, if it does, its lines taken from
/// `rest`.
fn fence(
    text: &str,
    at: &Range<usize>,
    rest: &mut impl Iterator<Item = Range<usize>>,
) -> Option<Fence> {
    let (blanks, _) = indentation(&text[at.clone()]);
    let opening = at.start + blanks..at.end;
    let marks = ticks(&text[opening.clone()]);
    let named = &text[opening.start + marks..at.end];
    if marks < FENCE || named.contains('`') {
        return None;
    }
    let start = at.end - named.trim_start().len();
    let language = start..start + named.trim().len();
    let mut code = Vec::new();
    let mut closing = None;
    for line in rest {
        let words = text[line.clone()].trim();
        if ticks(words) >= marks && ticks(words) == words.len() {
            closing = Some(line);
            break;
        }
        let (own, _) = indentation(&text[line.clone()]);
        code.push(line.start + own.min(blanks)..line.end);
    }
    Some(Fence {
        opening,
        language,
        code,
        closing,
    })
}

/// A list item later lines may go on from: the columns before its marker
/// and before its words.
struct Item {
    indent: usize,
    hang: usize,
}

/// Reads the line at `at`, after the open list `items`.
fn line(text: &str, at: Range<usize>, items: &mut Vec<Item>) -> Line {
    let (blanks, indent) = indentation(&text[at.clone()]);
    let at = at.start + blanks..at.end;
    let words = &text[at.clone()];
    if words.is_empty() {
        return Line::default();
    }
    // Only an item this line is set in from holds it.
    items.retain(|item| item.indent < indent);
    let mut pieces = Vec::new();
    if let Some(marker) = marker(words) {
        let spaces = words[marker..].len() - words[marker..].trim_start_matches(' ').len();
        let hang = indent + marker + spaces;
        items.push(Item { indent, hang });
        let end = at.start + marker;
        pieces.push(Piece {
            at: at.start..end,
            look: Look::Mark,
        });
        inline(text, end..at.end, &mut pieces);
        return Line {
            indent,
            hang,
            pieces,
        };
    }
    let indent = match items.last() {
        Some(item) if indent < item.hang + SET_IN => item.hang,
        _ => indent,
    };
    // A table's columns line up only as it's written.
    if words.starts_with('|') {
        return written(at, indent);
    }
    inline(text, at, &mut pieces);
    Line {
        indent,
        hang: indent,
        pieces,
    }
}

/// The length of the list marker `words` starts with, if a space and then
/// words follow it.
fn marker(words: &str) -> Option<usize> {
    let digits = words.bytes().take_while(u8::is_ascii_digit).count();
    let end = match digits {
        0 if words.starts_with(['-', '*', '+']) => 1,
        1..=DIGITS if words[digits..].starts_with(['.', ')']) => digits + 1,
        _ => return None,
    };
    let after = &words[end..];
    (after.starts_with(' ') && !after.trim().is_empty()).then_some(end)
}

/// Code in a line: all of it, and how many backticks stand on each side.
struct Code {
    at: Range<usize>,
    ticks: usize,
}

/// The code in the line at `at`: from some backticks to the next as many.
fn codes(text: &str, at: &Range<usize>) -> Vec<Code> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    let mut from = at.start;
    while let Some(found) = text[from..at.end].find('`') {
        let start = from + found;
        from = start + ticks(&text[start..at.end]);
        runs.push(start..from);
    }
    // Where the next run as long as each one ends, read from the last, so
    // a line of backticks that never close is read once.
    let mut later: HashMap<usize, usize> = HashMap::new();
    let mut closes: Vec<Option<usize>> = runs
        .iter()
        .rev()
        .map(|run| later.insert(run.len(), run.end))
        .collect();
    closes.reverse();
    let mut codes: Vec<Code> = Vec::new();
    for (run, close) in runs.iter().zip(closes) {
        let inside = codes.last().is_some_and(|code| run.start < code.at.end);
        if let Some(end) = close.filter(|_| !inside) {
            codes.push(Code {
                at: run.start..end,
                ticks: run.len(),
            });
        }
    }
    codes
}

/// Adds the pieces of the words at `at`: bold, code and the text between.
fn inline(text: &str, at: Range<usize>, pieces: &mut Vec<Piece>) {
    let codes = codes(text, &at);
    let mut from = at.start;
    let mut pos = at.start;
    while let Some(found) = text[pos..at.end].find("**") {
        let open = pos + found;
        if let Some(code) = around(&codes, open) {
            pos = code.at.end;
            continue;
        }
        if !opens(text, &at, open) {
            pos = open + 1;
            continue;
        }
        // Where nothing closes it, nothing closes a later one either.
        let Some(close) = closing(text, open + 2..at.end, &codes) else {
            break;
        };
        stretch(from..open, Look::Text, &codes, pieces);
        stretch(open + 2..close, Look::Bold, &codes, pieces);
        pos = close + 2;
        from = pos;
    }
    stretch(from..at.end, Look::Text, &codes, pieces);
}

/// The code `at` is in, if it's in any.
fn around(codes: &[Code], at: usize) -> Option<&Code> {
    let next = codes.partition_point(|code| code.at.end <= at);
    codes.get(next).filter(|code| code.at.contains(&at))
}

/// Whether the `**` at `open` in the line at `line` can start bold: at the
/// line's start or after a space or an opening mark, with a word next.
fn opens(text: &str, line: &Range<usize>, open: usize) -> bool {
    let before = text[line.start..open].chars().next_back();
    let next = text[open + 2..line.end].chars().next();
    before.is_none_or(|c| c.is_whitespace() || "([\"'".contains(c))
        && next.is_some_and(|c| c.is_alphanumeric() || "`#@\"'(".contains(c))
}

/// Where in `at` the `**` is that ends bold begun right before it: after
/// a word, and before a space, punctuation or the line's end.
fn closing(text: &str, at: Range<usize>, codes: &[Code]) -> Option<usize> {
    let mut pos = at.start;
    while let Some(found) = text[pos..at.end].find("**") {
        let close = pos + found;
        if let Some(code) = around(codes, close) {
            pos = code.at.end;
            continue;
        }
        let before = text[at.start..close].chars().next_back();
        let next = text[close + 2..at.end].chars().next();
        if before.is_some_and(|c| !c.is_whitespace() && c != '*')
            && next.is_none_or(|c| !c.is_alphanumeric() && c != '*')
        {
            return Some(close);
        }
        pos = close + 1;
    }
    None
}

/// Adds the pieces of `at`, words that look like `look` around the code in
/// them.
fn stretch(at: Range<usize>, look: Look, codes: &[Code], pieces: &mut Vec<Piece>) {
    let mut add = |at: Range<usize>, look| {
        if !at.is_empty() {
            pieces.push(Piece { at, look });
        }
    };
    let first = codes.partition_point(|code| code.at.start < at.start);
    let mut from = at.start;
    for code in codes[first..]
        .iter()
        .take_while(|code| code.at.end <= at.end)
    {
        let inner = code.at.start + code.ticks..code.at.end - code.ticks;
        add(from..code.at.start, look);
        add(code.at.start..inner.start, Look::Mark);
        add(inner.clone(), Look::Text);
        add(inner.end..code.at.end, Look::Mark);
        from = code.at.end;
    }
    add(from..at.end, look);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines of `text`, each piece in what stands for its look:
    /// `<bold>`, `{mark}`, and text as it is.
    fn looks(text: &str) -> Vec<String> {
        read(text)
            .into_iter()
            .map(|block| match block {
                Block::Line(line) => line
                    .pieces
                    .iter()
                    .map(|p| {
                        let words = &text[p.at.clone()];
                        match p.look {
                            Look::Text => words.to_string(),
                            Look::Bold => format!("<{words}>"),
                            Look::Mark => format!("{{{words}}}"),
                        }
                    })
                    .collect(),
                Block::Fence(_) => "a fence".into(),
            })
            .collect()
    }

    fn look(text: &str) -> String {
        looks(text).join("\n")
    }

    fn only_fence(text: &str) -> Fence {
        let fences: Vec<Fence> = read(text)
            .into_iter()
            .filter_map(|block| match block {
                Block::Fence(fence) => Some(fence),
                Block::Line(_) => None,
            })
            .collect();
        assert_eq!(fences.len(), 1, "{text:?}");
        fences.into_iter().next().unwrap()
    }

    /// Each line's columns before its first row and before the rest.
    fn set_in(text: &str) -> Vec<(usize, usize)> {
        read(text)
            .into_iter()
            .filter_map(|block| match block {
                Block::Line(line) => Some((line.indent, line.hang)),
                Block::Fence(_) => None,
            })
            .collect()
    }

    #[test]
    fn bold_is_read_where_it_opens_and_closes_around_words() {
        for (text, shown) in [
            ("**Checks:** all", "<Checks:> all"),
            ("is **done**, (**so**) go", "is <done>, (<so>) go"),
            ("**one** and **two**", "<one> and <two>"),
            ("\"**#61**\" **@qa** **(x)**", "\"<#61>\" <@qa> <(x)>"),
            ("**fünf Wörter**…", "<fünf Wörter>…"),
        ] {
            assert_eq!(look(text), shown);
        }
    }

    #[test]
    fn a_mark_that_isnt_one_stays_as_written() {
        for text in [
            "**/*.rs and src/**/*.rs",
            "2**3 and 2 ** 3",
            "**never closed",
            "**over\ntwo lines**",
            "** spaced **",
            "****",
            "***both***",
            "**word**s",
            "*x* __x__ ~~x~~ [a](b) ## x",
            "# A heading",
            "`never closed",
            "``two` then one",
            "| **a** | `b` |",
            "-no space",
            "- ",
            "-",
            "1.5 is a number",
            "1234567890. too long",
        ] {
            assert_eq!(look(text), text, "{text:?}");
        }
    }

    #[test]
    fn code_keeps_its_backticks_and_nothing_in_it_is_bold() {
        for (text, shown) in [
            ("run `cargo test`.", "run {`}cargo test{`}."),
            ("`**a**` and `b`", "{`}**a**{`} and {`}b{`}"),
            ("**see `x ** y` now**", "<see >{`}x ** y{`}< now>"),
            ("**`x`**", "{`}x{`}"),
            ("``a ` b``", "{``}a ` b{``}"),
            ("` `` `", "{`} `` {`}"),
            ("**a `b** c` d", "**a {`}b** c{`} d"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
    }

    #[test]
    fn each_piece_says_where_it_came_from() {
        let text = "é\n- **fix** #61";
        let Block::Line(line) = read(text).remove(1) else {
            panic!("a line");
        };
        let from: Vec<(&str, Look)> = line
            .pieces
            .iter()
            .map(|p| (&text[p.at.clone()], p.look))
            .collect();
        assert_eq!(
            from,
            [
                ("-", Look::Mark),
                (" ", Look::Text),
                ("fix", Look::Bold),
                (" #61", Look::Text)
            ]
        );
    }

    #[test]
    fn what_goes_on_from_a_list_item_hangs_under_its_words() {
        assert_eq!(look("- a\n* b\n+ c\n1. d\n12) e"), {
            "{-} a\n{*} b\n{+} c\n{1.} d\n{12)} e"
        });
        for (text, columns) in [
            ("- a\n  on", vec![(0, 2), (2, 2)]),
            ("- a\n on", vec![(0, 2), (2, 2)]),
            ("1. a\n    on", vec![(0, 3), (3, 3)]),
            ("12)  a", vec![(0, 5)]),
            // A nested item, then a line of each.
            (
                "- a\n  - b\n    of b\n  of a",
                vec![(0, 2), (2, 4), (4, 4), (2, 2)],
            ),
            // Over a blank line, until a line at the edge.
            (
                "- a\n\n  on\nnot\n  plain",
                vec![(0, 2), (0, 0), (2, 2), (0, 0), (2, 2)],
            ),
            // Set in on purpose, its spaces stay.
            ("- a\n      code", vec![(0, 2), (6, 6)]),
            ("    code\n\tcode", vec![(4, 4), (4, 4)]),
        ] {
            assert_eq!(set_in(text), columns, "{text:?}");
        }
    }

    #[test]
    fn a_fence_holds_its_lines_as_they_are() {
        let text = "So:\n```rust\nfn a() {\n\n    **b**\t\n}\n```\nthen";
        assert_eq!(looks(text), ["So:", "a fence", "then"]);
        let fence = only_fence(text);
        let code: Vec<&str> = fence.code.iter().map(|at| &text[at.clone()]).collect();
        assert_eq!(code, ["fn a() {", "", "    **b**\t", "}"]);
        assert_eq!(&text[fence.language], "rust");
        assert_eq!(&text[fence.opening], "```rust");
        assert!(fence.closing.is_some());
    }

    #[test]
    fn a_fence_ends_at_as_many_backticks_or_with_the_message() {
        let text = "````\n```\nx\n```` \ny";
        let fence = only_fence(text);
        let code: Vec<&str> = fence.code.iter().map(|at| &text[at.clone()]).collect();
        assert_eq!(code, ["```", "x"], "fewer don't close it");
        let open = "```sh\nls\n**x**";
        let fence = only_fence(open);
        assert_eq!(fence.closing, None);
        assert_eq!(fence.code.len(), 2, "to the end of the message");
        for not in ["``\nx", "```a`b```", "x ```"] {
            let fences = read(not)
                .iter()
                .any(|block| matches!(block, Block::Fence(_)));
            assert!(!fences, "{not:?}");
        }
    }

    #[test]
    fn a_fence_set_in_under_a_list_item_drops_only_its_own_spaces() {
        let text = "- do\n  ```\n  a\n    b\n c\n  ```";
        let fence = only_fence(text);
        let code: Vec<&str> = fence.code.iter().map(|at| &text[at.clone()]).collect();
        assert_eq!(code, ["a", "  b", "c"]);
    }

    /// A message is read again for each frame: marks that never close
    /// mustn't each be looked for to its end.
    #[test]
    fn a_long_line_of_open_marks_is_read_once() {
        let bold = "**a ".repeat(100_000);
        assert_eq!(look(&bold), bold);
        let ticks: String = (1..600).map(|n| "`".repeat(n) + " ").collect();
        assert_eq!(look(&ticks), ticks);
    }

    #[test]
    fn your_words_are_read_for_no_marks() {
        let lines = as_written("**a** `b`\n\n  - c");
        let pieces: Vec<usize> = lines.iter().map(|line| line.pieces.len()).collect();
        assert_eq!(pieces, [1, 0, 1]);
        assert_eq!(lines[2].indent, 2);
    }
}
