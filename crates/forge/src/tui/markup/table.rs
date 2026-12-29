//! Tables: a row of headings, the row of dashes under it, and the rows
//! below that start with `|`. How wide its columns are is the view's.

use super::inline::Words;
use super::{Look, Piece, Quote, last_comment};
use forge_text::code::{End, inline};
use std::ops::Range;

/// Where a column's words stand in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// What a cell says. An empty one has no pieces.
pub type Cell = Vec<Piece>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub quote: Option<Quote>,
    /// The columns before it.
    pub indent: usize,
    /// As many as its longest row has cells.
    pub columns: Vec<Align>,
    /// A row with more cells than this has columns with no heading.
    pub head: Vec<Cell>,
    /// A row with fewer cells ends in blank ones.
    pub rows: Vec<Vec<Cell>>,
}

/// What the lines from a row of headings on are.
#[derive(Debug)]
pub(super) enum Rows {
    Table(Table),
    /// Drawn, its headings or blank cells would be repeated far beyond its
    /// own length.
    Sparse,
}

/// The most bytes a table's headings may be repeated in, however long it is.
const REPEATED: usize = 64 * 1024;
/// How many times a longer table's own length they may take.
const TIMES: usize = 16;

/// Whether `line` is a table's row.
pub(super) fn is_row(line: &str) -> bool {
    line.trim_start_matches([' ', '\t']).starts_with('|')
}

/// The table the first of `lines` starts, if it does, set in by `indent`,
/// and how many of them it takes.
pub(super) fn read(text: &str, lines: &[Range<usize>], indent: usize) -> Option<(Rows, usize)> {
    let [head, dashes, rest @ ..] = lines else {
        return None;
    };
    if !is_row(&text[head.clone()]) || !is_row(&text[dashes.clone()]) {
        return None;
    }
    let head_cells = split(text, head);
    let mut columns: Vec<Align> = split(text, dashes)
        .into_iter()
        .map(|at| align(&text[at]))
        .collect::<Option<_>>()?;
    if head_cells.is_empty() || columns.len() != head_cells.len() {
        return None;
    }
    let below = rest.iter().take_while(|at| is_row(&text[(*at).clone()]));
    let rows: Vec<Vec<Range<usize>>> = below.map(|at| split(text, at)).collect();
    let taken = rows.len() + 2;
    let widest = rows.iter().map(Vec::len).max().unwrap_or(0);
    columns.resize(columns.len().max(widest), Align::Left);

    let own = lines[taken - 1].end - head.start;
    let repeated = rows.len().saturating_mul(head.len() + columns.len());
    if repeated > REPEATED && repeated > own.saturating_mul(TIMES) {
        return Some((Rows::Sparse, taken));
    }
    let heading = Look::BOLD;
    let table = Table {
        quote: None,
        indent,
        columns,
        head: cells(text, head_cells, heading),
        rows: rows
            .into_iter()
            .map(|row| cells(text, row, Look::TEXT))
            .collect(),
    };
    Some((Rows::Table(table), taken))
}

/// A row's cells, each without the spaces around it: between its `|`s,
/// except one after a backslash or in code.
fn split(text: &str, line: &Range<usize>) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let trimmed = |at: Range<usize>| {
        let words = text[at.clone()].trim_start();
        let start = at.end - words.len();
        start..start + words.trim_end().len()
    };
    let row = trimmed(line.clone());
    let codes = inline(text, &row, End::Ended);
    let mut codes = codes.iter().map(|code| &code.at).peekable();
    let mut cells = Vec::new();
    let mut from = row.start + 1;
    let mut pos = from;
    while pos < row.end {
        if let Some(code) = codes.next_if(|code| code.start == pos) {
            pos = code.end;
            continue;
        }
        match bytes[pos] {
            b'|' => {
                cells.push(trimmed(from..pos));
                from = pos + 1;
            }
            b'\\' if bytes[pos + 1..row.end].first() == Some(&b'|') => pos += 1,
            _ => {}
        }
        pos += 1;
    }
    if from < row.end {
        cells.push(trimmed(from..row.end));
    }
    cells
}

/// What a cell of the row under the headings says: dashes, with a `:` at
/// the side its column's words stand at.
fn align(cell: &str) -> Option<Align> {
    let (left, rest) = match cell.strip_prefix(':') {
        Some(rest) => (true, rest),
        None => (false, cell),
    };
    let (right, dashes) = match rest.strip_suffix(':') {
        Some(dashes) => (true, dashes),
        None => (false, rest),
    };
    let only_dashes = !dashes.is_empty() && dashes.bytes().all(|b| b == b'-');
    only_dashes.then_some(match (left, right) {
        (true, true) => Align::Center,
        (false, true) => Align::Right,
        _ => Align::Left,
    })
}

/// What the cells at `all` say, in `look`.
fn cells(text: &str, all: Vec<Range<usize>>, look: Look) -> Vec<Cell> {
    all.into_iter()
        .map(|at| {
            let mut pieces = Vec::new();
            // A comment ends in its cell, or it isn't one.
            let comments = last_comment(text, &at);
            let words = Words {
                text,
                comments,
                first_comment: comments,
                at,
                look,
                end: End::Ended,
            };
            words.read(&mut pieces);
            pieces
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::{look, looks, shown, writing};
    use super::super::{Block, Reply, read};
    use super::*;

    fn only_table(text: &str) -> Table {
        let blocks = read(text, Reply::Whole);
        let [Block::Table(table)] = blocks.as_slice() else {
            panic!("not one table: {text:?}");
        };
        table.clone()
    }

    /// The table's rows, its headings first.
    fn rows(text: &str) -> Vec<Vec<String>> {
        let table = only_table(text);
        std::iter::once(&table.head)
            .chain(&table.rows)
            .map(|row| row.iter().map(|cell| shown(text, cell)).collect())
            .collect()
    }

    #[test]
    fn a_tables_cells_are_read_as_a_lines_words_are() {
        let text = "| A | *b* |\n|---|:-:|\n| `c|d` | **e** \\| f |\n|[g](/h)|<i>\n  ||";
        assert_eq!(
            rows(text),
            [
                vec!["<A>", "</b/>"],
                vec!["{`}c|d{`}", "<e> \\| f"],
                vec!["g_(/h)", "<i>"],
                vec![""],
            ]
        );
    }

    #[test]
    fn no_cell_past_the_headings_is_lost() {
        let table = only_table("|a|\n|-|\n|b|c|d|\n|");
        assert_eq!(table.columns.len(), 3);
        let cells: Vec<usize> = table.rows.iter().map(Vec::len).collect();
        assert_eq!(cells, [3, 0]);
        assert_eq!(only_table("|a|b|\n|:-|-:|").columns, {
            [Align::Left, Align::Right]
        });
    }

    #[test]
    fn what_isnt_a_table_stays_as_written() {
        for text in [
            "| **a** | `b` |",
            "| *a* |\n| b |",
            "| *a* | b |\n|---|",
            "| *a* |\n|---|---|",
            "| *a* |\n|-x-|",
            "a | b\n---|---",
            "    | *a* |\n    |---|",
            "|\n|",
        ] {
            assert_eq!(look(text), text.replace("    ", ""), "{text:?}");
        }
        assert_eq!(looks("> | *a* |\n> |---|"), ["> a table"]);
        assert_eq!(looks("|a|\n|-|\n|b|\nc"), ["a table", "c"]);
        assert_eq!(looks("- x\n\n  |a|\n  |-|"), ["{-} x", "", "a table"]);
    }

    #[test]
    fn a_table_being_written_takes_only_rows_that_ended() {
        assert_eq!(writing("| *a* |"), "| *a* |");
        assert_eq!(writing("| *a* |\n|--"), "| *a* |\n|--");
        assert_eq!(writing("| *a* |\n|---|"), "| *a* |\n|---|");
        assert_eq!(writing("|a|\n|-|\n"), "a table\n");
        assert_eq!(writing("|a|\n|-|\n| *b"), "a table\n| *b");
        assert_eq!(writing("|a|\n|-|\n| *b* |\n"), "a table\n");
    }

    /// Its headings would be drawn thousands of times, or thousands of
    /// blanks for each row.
    #[test]
    fn a_table_of_mostly_repeats_stays_as_written_whole() {
        let long_head = format!(
            "| *{}* |\n|-|{}",
            "a".repeat(5_000),
            "\n|*b*|".repeat(5_000)
        );
        let blanks = format!(
            "{}|\n{}|{}",
            "|a".repeat(5_000),
            "|-".repeat(5_000),
            "\n|".repeat(5_000)
        );
        for text in [long_head, blanks] {
            assert!(look(&text) == text, "as written, whole");
        }
        // One a person would read, its headings far longer than its rows.
        let read = format!("| {} |\n|-|{}", "a ".repeat(100), "\n| b |".repeat(300));
        assert_eq!(only_table(&read).rows.len(), 300);
    }
}
