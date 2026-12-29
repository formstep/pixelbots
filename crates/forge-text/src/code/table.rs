//! Table recognition shared by routing and drawing, not list placement.
//!
//! Fences take precedence, and a new quote ends a table. Callers supply lines
//! within one quote; this module owns cells, alignment and size limits.

use super::{Marks, after_lists, quotes};
use std::ops::Range;

/// Where a column's words stand in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// The source cells of a table, or rows too sparse to expand safely.
#[derive(Debug)]
pub enum Rows {
    Parsed {
        head: Vec<Range<usize>>,
        rows: Vec<Vec<Range<usize>>>,
        columns: Vec<Align>,
    },
    Literal,
}

/// A recognized table, independent of its layout and inline styling.
#[derive(Debug)]
pub struct Table {
    /// The end of its last source line.
    pub end: usize,
    /// How many source lines it takes, including the separator.
    pub taken: usize,
    pub rows: Rows,
}

/// Read consecutive source lines within one quote.
///
/// A fence opener cannot be a table heading, even with pipes and a separator
/// below it. A new quote is never a continuation row; strip a shared quote
/// before calling.
pub fn read(text: &str, mut lines: impl Iterator<Item = Range<usize>>) -> Option<Table> {
    let head = lines.next()?;
    if Marks::opening(after_lists(&text[head.clone()])).is_some() {
        return None;
    }
    let dashes = lines.next()?;
    let cells = row(text, &head)?;
    let mut columns = row(text, &dashes)?
        .into_iter()
        .map(|at| align(&text[at]))
        .collect::<Option<Vec<_>>>()?;
    if cells.is_empty() || cells.len() != columns.len() {
        return None;
    }
    let mut end = dashes.end;
    let mut rows = Vec::new();
    for at in lines {
        let Some(row) = row(text, &at) else { break };
        columns.resize(columns.len().max(row.len()), Align::Left);
        rows.push(row);
        end = at.end;
    }
    let taken = rows.len() + 2;
    // Excessively repeated headings/blank cells stay literal in both readers.
    let repeated = rows.len().saturating_mul(head.len() + columns.len());
    let rows = if repeated > 64 * 1024 && repeated > (end - head.start).saturating_mul(16) {
        Rows::Literal
    } else {
        Rows::Parsed {
            head: cells,
            rows,
            columns,
        }
    };
    Some(Table { end, taken, rows })
}

fn row(text: &str, at: &Range<usize>) -> Option<Vec<Range<usize>>> {
    if quotes(text[at.clone()].trim_start()).is_some() {
        return None;
    }
    split(text, at)
}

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

/// The trimmed cells between unescaped pipes outside code. A real pipe is
/// required, but neither outer pipe is; even backslashes leave a pipe free.
pub(super) fn split(text: &str, line: &Range<usize>) -> Option<Vec<Range<usize>>> {
    let row = text[line.clone()].trim();
    if !row.contains('|') {
        return None;
    }
    let start = line.end - text[line.clone()].trim_start().len();
    let code = super::inline(row, &(0..row.len()), super::End::Ended);
    let mut code = code.iter().map(|code| &code.at).peekable();
    let bytes = row.as_bytes();
    let mut cells = Vec::new();
    let outer = row.starts_with('|');
    let mut from = usize::from(outer);
    let mut pos = from;
    let mut pipe = outer;
    let mut add = |from: usize, end: usize| {
        let cell = &row[from..end];
        let at = start + end - cell.trim_start().len();
        cells.push(at..at + cell.trim().len());
    };
    while pos < row.len() {
        if let Some(code) = code.next_if(|code| code.start == pos) {
            pos = code.end;
            continue;
        }
        match bytes[pos] {
            b'|' => {
                pipe = true;
                add(from, pos);
                from = pos + 1;
            }
            b'\\'
                if bytes[pos + 1..]
                    .first()
                    .is_some_and(|b| matches!(b, b'|' | b'\\')) =>
            {
                pos += 1;
            }
            _ => {}
        }
        pos += 1;
    }
    if from < row.len() {
        add(from, row.len());
    }
    pipe.then_some(cells)
}
