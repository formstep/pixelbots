//! Tables whose cells enter the drawing's inline reader. Other pipe rows
//! stay literal, as do tables too sparse to draw. No list placement here.

use std::ops::Range;

/// The end of a table and whether its rows enter the inline reader.
pub(super) struct Table {
    pub end: usize,
    pub rows: Rows,
}

/// Parsed tables read cell contents; sparse tables keep every row literal.
pub(super) enum Rows {
    Parsed(Vec<Range<usize>>),
    Literal,
}

/// A table starting at `from`, with the same column and size rules as the
/// drawing. Inline code's pipes cannot split a cell.
pub(super) fn read(
    text: &str,
    from: usize,
    mut contents: impl FnMut(&str) -> Option<&str>,
) -> Option<Table> {
    let mut next = from;
    let mut lines = text[from..].split('\n').map_while(|line| {
        let at = next..next + line.len();
        next = at.end + 1;
        let words = contents(line)?;
        Some(at.end - words.len()..at.end)
    });
    let head = lines.next()?;
    let dashes = lines.next()?;
    let mut cells = split(text, &head)?;
    let columns = split(text, &dashes)?;
    if cells.is_empty()
        || cells.len() != columns.len()
        || columns.iter().any(|at| !alignment(&text[at.clone()]))
    {
        return None;
    }
    let mut end = dashes.end;
    let mut rows = 0usize;
    let mut widest = columns.len();
    for at in lines {
        let Some(row) = split(text, &at) else { break };
        widest = widest.max(row.len());
        cells.extend(row);
        rows += 1;
        end = at.end;
    }
    // The drawing leaves excessively repeated headings/blank cells literal.
    let repeated = rows.saturating_mul(head.len() + widest);
    let rows = if repeated > 64 * 1024 && repeated > (end - from).saturating_mul(16) {
        Rows::Literal
    } else {
        Rows::Parsed(cells)
    };
    Some(Table { end, rows })
}

fn alignment(cell: &str) -> bool {
    let cell = cell.strip_prefix(':').unwrap_or(cell);
    let dashes = cell.strip_suffix(':').unwrap_or(cell);
    !dashes.is_empty() && dashes.bytes().all(|b| b == b'-')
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
