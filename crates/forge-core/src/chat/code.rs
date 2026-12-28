//! Where code stands in a message (spec §6.2): what's in it is text, so it
//! names nobody, no card, and stops nothing (ADR 33). Only what's fenced or
//! between backticks is code here; how it's drawn is the client's.

use std::collections::HashMap;
use std::ops::Range;

mod table;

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
    let text = before_page_card(text);
    let mut spans = Vec::new();
    let mut block: Option<Block> = None;
    let mut next = 0;
    let mut lists = Lists::default();
    let mut written_to = 0;
    let mut table_to = 0;
    let last_comment = text.rfind("-->").map_or(0, |at| at + 3);
    for line in text.split('\n') {
        let start = next;
        next += line.len() + 1;
        if start < table_to {
            continue;
        }
        let (levels, words) = unquoted(line, lists.limit(line));
        if let Some(open) = &block {
            // The outer list still follows indentation while a quoted
            // fence is open, including its continuation and closing lines.
            if open.levels > 0 {
                lists.line(line);
            }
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
        if start < written_to {
            // Comments and sparse tables still place each covered line,
            // but read no list markers in its literal prefix.
            lists.place(indentation(line).1);
            if written_to < start + line.len() {
                spans.extend(line_code(
                    text,
                    start..start + line.len(),
                    &mut written_to,
                    last_comment,
                ));
            }
            continue;
        }
        let indent = indentation(line).1;
        if indent < lists.limit(line)
            && let Some(table) = table::read(text, start, |row| inline(row).collect())
        {
            lists.place(indent);
            let cells = match table.rows {
                table::Rows::Parsed(cells) => cells,
                table::Rows::Literal => {
                    written_to = table.end;
                    continue;
                }
            };
            table_to = table.end;
            spans.extend(cells.into_iter().flat_map(|cell| cell_code(text, cell)));
            continue;
        }
        // Even a quote dedented out of a list ends that list, including
        // one that opens a quoted fence.
        if levels > 0 {
            lists.line(line);
        }
        if let Some(fence) = Fence::opening(words) {
            block = Some(Block {
                from: start,
                levels,
                fence,
            });
        } else {
            if levels == 0 {
                lists.line(line);
            }
            if literal_row(words) {
                continue;
            }
            spans.extend(line_code(
                text,
                start..start + line.len(),
                &mut written_to,
                last_comment,
            ));
        }
    }
    spans.extend(block.map(|open| open.from..text.len()));
    spans
}

/// Code within one parsed cell: its comments cannot cross cell boundaries.
fn cell_code(text: &str, cell: Range<usize>) -> impl Iterator<Item = Range<usize>> {
    let words = &text[cell.clone()];
    let mut comment_to = 0;
    line_code(
        words,
        0..words.len(),
        &mut comment_to,
        words.rfind("-->").map_or(0, |at| at + 3),
    )
    .into_iter()
    .map(move |at| cell.start + at.start..cell.start + at.end)
}

/// Fresh literal rows never enter the drawing's inline reader. After a
/// comment closes, however, the remainder resumes inline regardless of
/// the row's prefix.
fn literal_row(words: &str) -> bool {
    let words = words.trim_start();
    let definition = words.strip_prefix('[').and_then(|s| s.split_once("]:"));
    words.starts_with('|')
        || definition.is_some_and(|(label, rest)| {
            let address = rest.split_whitespace().next().unwrap_or_default();
            !label.is_empty()
                && !label.contains(['[', ']'])
                && (label.starts_with('^') || address.contains(['/', '.', ':', '#']))
        })
}

/// Inline code outside literal comments, resuming after any comment from
/// above. A comment starting its line can cross blocks; one within words
/// ends within its paragraph instead.
fn line_code(text: &str, line: Range<usize>, until: &mut usize, last: usize) -> Vec<Range<usize>> {
    let from = line.start.max(*until).min(line.end);
    let mut codes: Vec<_> = inline(&text[from..line.end])
        .map(|at| from + at.start..from + at.end)
        .collect();
    let mut comments: Vec<Range<usize>> = Vec::new();
    let mut codes_left = codes.as_slice();
    let mut tags = true;
    let mut pos = from;
    let bytes = text.as_bytes();
    // Follow the inline drawing in order: code and escapes first, then
    // comments and tags. A comment mark in a tag's interior is just text.
    while pos < line.end {
        while let Some((code, rest)) = codes_left.split_first()
            && code.start <= pos
        {
            if code.start == pos {
                pos = code.end;
            }
            codes_left = rest;
        }
        if pos >= line.end {
            break;
        }
        match bytes[pos] {
            b'\\' => {
                let next = bytes[pos + 1..line.end].first();
                pos += 1 + usize::from(next.is_some_and(u8::is_ascii_punctuation));
                continue;
            }
            b'<' => {
                if let Some(end) = comment_end(text, &line, pos, last) {
                    comments.push(pos..end);
                    *until = end;
                    pos = end;
                    continue;
                }
                let next = bytes[pos + 1..line.end].first();
                if tags && next.is_some_and(|c| c.is_ascii_alphabetic() || b"/!?".contains(c)) {
                    match tag_end(text, pos..line.end, codes_left) {
                        Some(end) => {
                            pos = end;
                            continue;
                        }
                        None => tags = false,
                    }
                }
            }
            _ => {}
        }
        pos += 1;
    }
    codes.retain(|at| {
        let next = comments.partition_point(|comment| comment.end <= at.start);
        comments
            .get(next)
            .is_none_or(|comment| !comment.contains(&at.start))
    });
    codes
}

/// Where a comment here may end, following the drawing's block boundaries.
fn comment_end(text: &str, line: &Range<usize>, start: usize, last: usize) -> Option<usize> {
    if start + 7 > last || !text[start..].starts_with("<!--") {
        return None;
    }
    let first = text[line.start..start].trim().is_empty();
    let words = text[line.clone()].trim_start();
    let hashes = words.len() - words.trim_start_matches('#').len();
    let heading = (1..=6).contains(&hashes) && words[hashes..].starts_with(' ');
    let limit = if first {
        last
    } else if heading {
        line.end
    } else {
        let mut end = line.end;
        for next in text[line.end..].split('\n').skip(1) {
            if starts_paragraph(next) {
                break;
            }
            end += 1 + next.len();
        }
        end
    };
    text[start + 4..limit]
        .find("-->")
        .map(|end| start + 4 + end + 3)
}

/// A tag ends at the first `>` outside code, not at one within backticks.
fn tag_end(text: &str, at: Range<usize>, codes: &[Range<usize>]) -> Option<usize> {
    let mut codes = codes.iter().peekable();
    let mut from = at.start;
    loop {
        let end = from + text[from..at.end].find('>')?;
        while codes.next_if(|code| code.end <= end).is_some() {}
        match codes.peek() {
            Some(code) if code.contains(&end) => from = code.end,
            _ => return Some(end + 1),
        }
    }
}

/// The same paragraph boundaries as the drawing, needed only by comments
/// that start among other words.
fn starts_paragraph(line: &str) -> bool {
    let words = line.trim();
    let hashes = words.len() - words.trim_start_matches('#').len();
    words.is_empty()
        || Fence::opening(words).is_some()
        || unquoted(words, SET_IN).0 > 0
        || ((1..=6).contains(&hashes) && words[hashes..].starts_with(' '))
        || after_lists(words) != words
        || words.starts_with('|')
        || (words.len() >= 3 && words.bytes().all(|b| b == b'-'))
        || matches!(words, "***" | "___")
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

/// A generated card context is separate from the words above it, even
/// when those words left a fence open.
fn before_page_card(text: &str) -> &str {
    let Some((words, last)) = text.trim_end().rsplit_once('\n') else {
        return text;
    };
    let card = last
        .strip_prefix("from projects · #")
        .or_else(|| last.strip_prefix("from board · #"));
    match card {
        Some(n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => words,
        _ => text,
    }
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
        let words = after_lists(line);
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

/// The words after any list markers and their separating blanks.
fn after_lists(mut words: &str) -> &str {
    loop {
        words = words.trim_start_matches(BLANKS);
        let digits = words.bytes().take_while(u8::is_ascii_digit).count();
        let end = match digits {
            0 if words.starts_with(['-', '*', '+']) => 1,
            1..=9 if words[digits..].starts_with(['.', ')']) => digits + 1,
            _ => return words,
        };
        if !words[end..].starts_with(' ') {
            return words;
        }
        words = &words[end..];
    }
}

/// The spaces before a line, in bytes and terminal columns.
fn indentation(line: &str) -> (usize, usize) {
    line.bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .fold((0, 0), |(bytes, columns), b| {
            (bytes + 1, columns + if b == b'\t' { SET_IN } else { 1 })
        })
}

/// The list items a following quote can be set in under, as the drawing
/// keeps them: each item's indentation and its hanging column.
#[derive(Default)]
struct Lists(Vec<(usize, usize)>);

impl Lists {
    fn limit(&self, line: &str) -> usize {
        let indent = indentation(line).1;
        self.0
            .iter()
            .rev()
            .find(|(at, _)| *at < indent)
            .map_or(SET_IN, |(_, hang)| hang + SET_IN)
    }

    fn place(&mut self, indent: usize) {
        while self.0.last().is_some_and(|(at, _)| *at >= indent) {
            self.0.pop();
        }
    }

    fn line(&mut self, line: &str) {
        let (bytes, indent) = indentation(line);
        let words = &line[bytes..];
        if words.is_empty() {
            return;
        }
        self.place(indent);
        let digits = words.bytes().take_while(u8::is_ascii_digit).count();
        let end = match digits {
            0 if words.starts_with(['-', '*', '+']) => 1,
            1..=9 if words[digits..].starts_with(['.', ')']) => digits + 1,
            _ => return,
        };
        let rest = &words[end..];
        if rest.starts_with(' ') && !rest.trim().is_empty() {
            let spaces = rest.len() - rest.trim_start_matches(' ').len();
            let task = &rest[spaces..];
            let boxed = ["[ ] ", "[x] ", "[X] "]
                .iter()
                .any(|mark| task.starts_with(mark))
                && !task[3..].trim().is_empty();
            let from = if boxed { end + spaces + 3 } else { end };
            let spaces = words[from..].len() - words[from..].trim_start_matches(' ').len();
            self.0.push((indent, indent + from + spaces));
        }
    }
}

/// How many quotes `line` is in, and what it says right of their `>`s.
fn unquoted(line: &str, limit: usize) -> (usize, &str) {
    let (mut levels, mut words) = (0, line);
    loop {
        let after = words.trim_start_matches(BLANKS);
        let columns = indentation(words).1;
        let far = columns >= if levels == 0 { limit } else { SET_IN };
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
    fn list_markers_can_open_a_fence() {
        for prefix in ["- ", "1. ", "- 1. ", "\t- "] {
            for close in ["\n   ```\n@after", ""] {
                let text = format!("{prefix}```sh\n@inside{close}");
                let found = outside(
                    &text,
                    vec![(
                        text.find("@inside").unwrap()..text.find("@inside").unwrap() + 7,
                        "inside",
                    )],
                );
                assert!(found.is_empty(), "{text:?}");
                if let Some(at) = text.find("@after") {
                    assert_eq!(
                        outside(&text, vec![(at..at + 6, "after")]).len(),
                        1,
                        "{text:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_block_that_never_ends_goes_on_to_the_end() {
        for text in ["```\nb\n\nc", "~~~ sh\nb\n```\n", "````\nb\n```", "```"] {
            assert_eq!(code(text), [text], "{text:?}");
        }
    }

    #[test]
    fn a_fence_in_a_closed_html_comment_is_literal() {
        for text in [
            "<!--\n```\n-->\n@qa",
            "  <!--\n~~~\n-->\n@qa",
            "<!-- `@qa` -->\n@after",
            "<!--\n--><!-- `@qa` -->\n@after",
        ] {
            assert!(code(text).is_empty(), "{text:?}");
        }
        assert_eq!(code("<!--\n```\n@qa"), ["```\n@qa"]);
        assert_eq!(code("```\n<!--\n```\n@qa\n-->"), ["```\n<!--\n```"]);
    }

    #[test]
    fn a_deep_quote_is_literal_except_under_a_list() {
        for prefix in ["    ", "\t", "        "] {
            let text = format!("{prefix}> ```\n@qa");
            assert!(code(&text).is_empty(), "{text:?}");
        }
        let text = "1. item\n    > ```\n    > @qa\n@after";
        assert_eq!(code(text), ["    > ```\n    > @qa\n"]);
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
