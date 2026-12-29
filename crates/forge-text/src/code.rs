//! Where code stands in a message: what opens and closes a code block, the
//! quotes one may be in, and the code between backticks in a line. How code
//! looks is the client's to decide, not this module's.

use std::collections::HashMap;
use std::ops::Range;

pub mod table;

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

/// The words after any list markers and their separating blanks.
pub fn after_lists(mut words: &str) -> &str {
    loop {
        words = words.trim_start_matches([' ', '\t']);
        let Some(end) = marker(words) else {
            return words;
        };
        words = &words[end..];
    }
}

/// A list marker followed by a separating space.
fn marker(words: &str) -> Option<usize> {
    let digits = words.bytes().take_while(u8::is_ascii_digit).count();
    let end = match digits {
        0 if words.starts_with(['-', '*', '+']) => 1,
        1..=9 if words[digits..].starts_with(['.', ')']) => digits + 1,
        _ => return None,
    };
    words[end..].starts_with(' ').then_some(end)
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
    column: usize,
    marks: Marks,
}

/// Lists within consecutive lines of the same quote, independent of its
/// outer list. Changing depth or placement ends that inner list scope.
#[derive(Default)]
struct Quoted {
    place: Option<(usize, usize)>,
    lists: Lists,
}

impl Quoted {
    fn at(&mut self, levels: usize, column: usize) -> Option<&mut Lists> {
        let place = (levels > 0).then_some((levels, column));
        if self.place != place {
            self.place = place;
            self.lists = Lists::default();
        }
        place.map(|_| &mut self.lists)
    }
}

/// Where code is in `text`, in order, with its opening and closing marks.
///
/// Each code block includes its opening and closing lines. In code no name
/// and no card's number counts (spec §6.2).
pub fn spans(text: &str) -> Vec<Range<usize>> {
    scan(text, &mut Lists::default())
}

fn scan(text: &str, lists: &mut Lists) -> Vec<Range<usize>> {
    let text = before_page_card(text);
    let mut spans = Vec::new();
    let mut block: Option<Block> = None;
    let mut next = 0;
    let mut quoted = Quoted::default();
    let mut written_to = 0;
    let mut table_to = 0;
    let last_comment = text.rfind("-->").map_or(0, |at| at + 3);
    for line in text.split('\n') {
        let at = next..next + line.len();
        next = at.end + 1;
        if at.start < table_to {
            continue;
        }
        // An unquoted fence treats everything as code until its close. Do
        // not resolve list placement per code line: a deeply nested opener
        // can leave thousands of items on the retained stack.
        if let Some(open) = &block
            && open.levels == 0
        {
            if open.marks.closed_by(line) {
                spans.push(open.from..at.end);
                block = None;
            }
            continue;
        }
        let (levels, words) = unquoted(line, lists.limit(line));
        let column = lists.column(line);
        let mut inner = quoted.at(levels, column);
        if let Some(open) = &block {
            // The outer list still follows indentation while a quoted
            // fence is open, including its continuation and closing lines.
            lists.line(line);
            if open.levels == levels && open.column == column {
                if open.marks.closed_by(words) {
                    spans.push(open.from..at.end);
                    block = None;
                }
                continue;
            }
            spans.push(open.from..at.start);
            block = None;
        }
        if at.start < written_to {
            // Comments and sparse tables still place each covered line,
            // but read no list markers in its literal prefix.
            lists.place(indentation(line).1);
            if written_to < at.end {
                spans.extend(line_code(text, at, &mut written_to, last_comment));
            }
            continue;
        }
        let indent = indentation(line).1;
        let readable = inner.as_ref().map_or_else(
            || indent < lists.limit(line),
            |inner| indentation(words).1 < inner.limit(words),
        );
        if readable
            && let Some(table) =
                table::read(text, table_lines(text, at.start, levels, column, lists))
        {
            lists.place(indent);
            if let Some(inner) = &mut inner {
                inner.place(indentation(words).1);
            }
            match table.rows {
                table::Rows::Parsed { head, rows, .. } => {
                    table_to = table.end;
                    let cells = head.into_iter().chain(rows.into_iter().flatten());
                    spans.extend(cells.flat_map(|cell| cell_code(text, cell)));
                }
                table::Rows::Literal => written_to = table.end,
            }
            continue;
        }
        // Even a quote dedented out of a list ends that list, including
        // one that opens a quoted fence.
        if levels > 0 {
            lists.line(line);
            if let Some(inner) = &mut inner {
                inner.line(words);
            }
        }
        block = Marks::opening(after_lists(words)).map(|marks| Block {
            from: at.start,
            levels,
            column,
            marks,
        });
        if levels == 0 {
            lists.line(line);
        }
        if block.is_none() && !literal_row(words) {
            spans.extend(line_code(text, at, &mut written_to, last_comment));
        }
    }
    spans.extend(block.map(|open| open.from..text.len()));
    spans
}

/// The trimmed cells of a pipe row, with or without its outer pipes.
///
/// Returns `None` without a real separator. Escapes and inline code cannot
/// split cells. Layout and routing use these same source ranges.
pub fn table_row(text: &str, line: &Range<usize>) -> Option<Vec<Range<usize>>> {
    table::split(text, line)
}

/// Whether a generated name before `text` needs its own line.
///
/// Fences, tables (including sparse ones) and literal pipe/address rows
/// cannot follow prose. Multi-line lists, quotes, headings, footnotes and
/// leading comments also keep their first-line identity: changing it can
/// change which names and card numbers are outside code further below.
/// Ordinary prose and mail keep a same-line prefix, even across source lines.
pub fn prefix_on_own_line(text: &str) -> bool {
    let first = text.split('\n').next().unwrap_or_default();
    let (levels, words) = unquoted(first, SET_IN);
    if Marks::opening(after_lists(words)).is_some() || literal_row(words) {
        return true;
    }
    if text.contains('\n')
        && (levels > 0
            || marker(words).is_some()
            || heading(words.trim_start())
            || footnote(words)
            || words.trim_start().starts_with("<!--"))
    {
        return true;
    }
    indentation(first).1 < SET_IN
        && table::read(
            text,
            table_lines(text, 0, levels, indentation(first).1, &Lists::default()),
        )
        .is_some()
}

/// Candidate rows stay in one quote at one list placement. Both routing
/// and generated prefixes ask the same table reader about these ranges.
fn table_lines<'a>(
    text: &'a str,
    mut start: usize,
    levels: usize,
    column: usize,
    lists: &'a Lists,
) -> impl Iterator<Item = Range<usize>> + 'a {
    text[start..].split('\n').map_while(move |row| {
        let end = start + row.len();
        start = end + 1;
        let (depth, words) = unquoted(row, lists.limit(row));
        (depth == levels && (levels == 0 || lists.column(row) == column))
            .then_some(end - if levels == 0 { row.len() } else { words.len() }..end)
    })
}

/// The list items a following quote can be set in under, as the drawing
/// keeps them: each item's indentation and its hanging column.
#[derive(Default)]
struct Lists(Vec<(usize, usize)>, #[cfg(test)] std::cell::Cell<usize>);

impl Lists {
    fn parent(&self, indent: usize) -> Option<usize> {
        self.0
            .iter()
            .rev()
            .find(|(at, _)| {
                #[cfg(test)]
                self.1.set(self.1.get() + 1);
                *at < indent
            })
            .map(|(_, hang)| *hang)
    }

    /// Where the line stands, including the item it goes on from.
    fn column(&self, line: &str) -> usize {
        let indent = indentation(line).1;
        let hang = self.parent(indent);
        hang.filter(|hang| indent < hang + SET_IN).unwrap_or(indent)
    }

    fn limit(&self, line: &str) -> usize {
        let indent = indentation(line).1;
        self.parent(indent).map_or(SET_IN, |hang| hang + SET_IN)
    }

    fn place(&mut self, indent: usize) {
        while self.0.last().is_some_and(|(at, _)| *at >= indent) {
            self.0.pop();
        }
    }

    fn line(&mut self, line: &str) {
        let (bytes, mut indent) = indentation(line);
        let mut words = &line[bytes..];
        if words.is_empty() {
            return;
        }
        self.place(indent);
        let fenced = Marks::opening(after_lists(words)).is_some();
        while let Some(end) = marker(words) {
            let rest = &words[end..];
            if rest.trim().is_empty() {
                break;
            }
            let spaces = rest.len() - rest.trim_start_matches(' ').len();
            let task = &rest[spaces..];
            let boxed = ["[ ] ", "[x] ", "[X] "]
                .iter()
                .any(|mark| task.starts_with(mark))
                && !task[3..].trim().is_empty();
            let from = if boxed { end + spaces + 3 } else { end };
            let (blanks, columns) = if fenced {
                indentation(&words[from..])
            } else {
                let spaces = words[from..].len() - words[from..].trim_start_matches(' ').len();
                (spaces, spaces)
            };
            let hang = indent + from + columns;
            self.0.push((indent, hang));
            if !fenced {
                break;
            }
            words = &words[from + blanks..];
            indent = hang;
        }
    }
}

/// How many quotes `line` is in, and its words right of their `>`s and the
/// blanks after those.
fn unquoted(line: &str, limit: usize) -> (usize, &str) {
    let (blanks, columns) = indentation(line);
    let words = &line[blanks..];
    let (levels, marks) = quotes(words)
        .filter(|_| columns < limit)
        .unwrap_or_default();
    (levels, &words[marks..])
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
                && !label.starts_with('^')
                && address.contains(['/', '.', ':', '#'])
        })
}

/// Inline code outside literal comments, resuming after any comment from
/// above. A comment starting its line can cross blocks; one within words
/// ends within its paragraph instead.
fn line_code(text: &str, line: Range<usize>, until: &mut usize, last: usize) -> Vec<Range<usize>> {
    let from = line.start.max(*until).min(line.end);
    let mut codes: Vec<_> = inline(text, &(from..line.end), End::Ended)
        .into_iter()
        .map(|code| code.at)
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
    let limit = if first {
        last
    } else if heading(words) || footnote(words) {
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

/// A footnote's inline words end at its source newline, including in a
/// quote. An unfinished comment cannot turn code below into a mention.
fn footnote(words: &str) -> bool {
    let words = quotes(words).map_or(words, |(_, marks)| &words[marks..]);
    words
        .trim_start()
        .strip_prefix("[^")
        .and_then(|rest| rest.split_once("]:"))
        .is_some_and(|(label, _)| !label.is_empty() && !label.contains(['[', ']']))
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
    words.is_empty()
        || Marks::opening(after_lists(words)).is_some()
        || quotes(words).is_some()
        || heading(words)
        || after_lists(words) != words
        || table_row(words, &(0..words.len())).is_some()
        || footnote(words)
        || (words.len() >= 3 && words.bytes().all(|b| b == b'-'))
        || matches!(words, "***" | "___")
}

fn heading(words: &str) -> bool {
    let hashes = words.len() - words.trim_start_matches('#').len();
    (1..=6).contains(&hashes) && words[hashes..].starts_with(' ')
}

/// Those of `found`, each with where it is in `text`, that no code has.
pub(crate) fn outside<T>(text: &str, mut found: Vec<(Range<usize>, T)>) -> Vec<(Range<usize>, T)> {
    // Most messages name nothing, and each is read again as it's drawn.
    if !found.is_empty() {
        let code = spans(text);
        found.retain(|(at, _)| {
            let next = code.partition_point(|code| code.end <= at.start);
            code.get(next).is_none_or(|code| !code.contains(&at.start))
        });
    }
    found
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The code in `text`, each as it's written.
    fn code(text: &str) -> Vec<&str> {
        spans(text).into_iter().map(|at| &text[at]).collect()
    }

    #[test]
    fn generated_names_stand_apart_from_blocks_that_need_their_first_line() {
        for text in [
            "~~~sh\ncode\n~~~",
            "- ~~~\ncode\n~~~",
            "| ` #62` |",
            "> | ` #62` |",
            "[guide]: /guide ` #62`",
            "1. item\n    > ~~~\n    > #62",
            "> first\n> second",
            "# title <!--\n` #62` -->",
            "[^note]: text <!--\n` #62` -->",
            "<!--\n# title\n` #62` -->",
            "\u{3000}# title <!--\n` #62` -->",
            "\u{3000}<!--\n# title\n` #62` -->",
        ] {
            assert!(prefix_on_own_line(text), "{text:?}");
        }
    }

    #[test]
    fn generated_names_use_the_shared_table_boundaries_with_optional_outer_pipes() {
        for quote in ["", "  ", "> ", "> > "] {
            for left in ["", "| "] {
                for right in ["", " |"] {
                    let text = format!(
                        "{quote}{left}A | B{right}\n{quote}{left}-- | --{right}\n{quote}{left}` #62` | x{right}"
                    );
                    assert!(prefix_on_own_line(&text), "{text:?}");
                }
            }
        }
        let sparse = format!(
            "A {} | B\n-- | --{}",
            "a".repeat(1_000),
            "\n| ` #62` |".repeat(300)
        );
        let rows = table_lines(&sparse, 0, 0, 0, &Lists::default()).collect::<Vec<_>>();
        assert!(matches!(
            table::read(&sparse, rows.into_iter()).unwrap().rows,
            table::Rows::Literal
        ));
        assert!(prefix_on_own_line(&sparse));
    }

    #[test]
    fn generated_names_share_a_line_with_prose_and_mail_but_not_an_opening_fence() {
        for text in [
            "ordinary words",
            "ordinary words\nstill prose",
            "mail developer@example.test\nabout #63",
            "A | B\nnot a separator",
            "\\| ` #62` |",
            "` @developer #62` is code",
            "- one item",
            "> one quote",
            "# one heading",
            "[^note]: one note",
            "<!-- one line -->",
            "plain first\n~~~\n#62\n~~~",
        ] {
            assert!(!prefix_on_own_line(text), "{text:?}");
        }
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
    fn code_in_a_quoted_table_does_not_call_a_bot_or_a_card() {
        for prefix in ["> ", "> > ", "  > "] {
            let text = format!("{prefix}| `@qa #62` |\n{prefix}|---|\n{prefix}| @after #63 |");
            assert_eq!(code(&text), ["`@qa #62`"], "{text:?}");
            let inside = text.find("@qa").unwrap();
            assert!(outside(&text, vec![(inside..inside + 3, ())]).is_empty());
            let after = text.find("@after").unwrap();
            assert_eq!(outside(&text, vec![(after..after + 6, ())]).len(), 1);
        }
    }

    #[test]
    fn code_in_outerless_tables_and_footnotes_still_excludes_names() {
        for text in [
            "A | B\n---|---\n| `@qa #62` | @after #63",
            "> A | B\n> ---|---\n> | `@qa #62` | @after #63",
            "[^a]: note `@qa #62` and @after #63",
        ] {
            assert_eq!(code(text), ["`@qa #62`"], "{text:?}");
            let inside = text.find("@qa").unwrap();
            assert!(outside(text, vec![(inside..inside + 3, ())]).is_empty());
            let after = text.find("@after").unwrap();
            assert_eq!(outside(text, vec![(after..after + 6, ())]).len(), 1);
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

    #[test]
    fn an_open_list_fence_never_rescans_its_stack_for_code_lines() {
        for size in [1_000, 2_000, 20_000] {
            let text = format!(
                "{}~~~\n{}~~~\n@lead #63",
                "- ".repeat(size),
                "code\n".repeat(size)
            );
            let mut lists = Lists::default();
            let spans = scan(&text, &mut lists);
            let only = 0..text.find("\n@lead").unwrap();
            assert_eq!(spans, [only]);
            assert!(
                lists.1.get() <= size * 4,
                "{} list visits for {size} nested markers and code lines",
                lists.1.get()
            );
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
