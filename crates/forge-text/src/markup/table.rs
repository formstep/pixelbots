//! Tables: headings, the dashes under them, and pipe rows below, with or
//! without outer pipes. How wide the columns are is the view's.

use super::inline::{Scope, Words};
use super::{Look, Piece, Quote, last_comment};
use crate::code::table::{self, Align};
use crate::code::{End, table_row};
use std::ops::Range;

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

/// Whether `line` is a table's row.
pub(super) fn is_row(line: &str) -> bool {
    table_row(line, &(0..line.len())).is_some()
}

/// The table the first of `lines` starts, if it does, set in by `indent`,
/// and how many of them it takes.
pub(super) fn read(text: &str, lines: &[Range<usize>], indent: usize) -> Option<(Rows, usize)> {
    let parsed = table::read(text, lines.iter().cloned())?;
    let table::Rows::Parsed {
        head,
        rows,
        columns,
    } = parsed.rows
    else {
        return Some((Rows::Sparse, parsed.taken));
    };
    let table = Table {
        quote: None,
        indent,
        columns,
        head: cells(text, head, Look::BOLD),
        rows: rows
            .into_iter()
            .map(|row| cells(text, row, Look::TEXT))
            .collect(),
    };
    Some((Rows::Table(table), parsed.taken))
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
                scope: Scope::Cell,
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
                vec!["{`}c|d{`}", "<e> | f"],
                vec!["g_(/h)", "<i>"],
                vec![""],
            ]
        );
    }

    #[test]
    fn tables_need_no_outer_pipes_and_escaped_pipes_stay_in_the_cell() {
        for text in [
            "A | B\n---|---\none | two",
            "| A | B\n---|---|\n| one | two",
            "A | B |\n|---|---\none | two |",
        ] {
            assert_eq!(rows(text), [vec!["<A>", "<B>"], vec!["one", "two"]]);
        }
        assert_eq!(
            rows("a \\| b | `c|d`\n---|---\n\\\\|**e**"),
            [vec!["<a ><| b>", "{`}c|d{`}"], vec!["\\", "<e>"],]
        );
        for text in ["a \\| b\n---\\|---", "`a|b`\n---", "a | b\n---"] {
            assert!(
                !read(text, Reply::Whole)
                    .iter()
                    .any(|block| matches!(block, Block::Table(_))),
                "{text:?}"
            );
        }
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
