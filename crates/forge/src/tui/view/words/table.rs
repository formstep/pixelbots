//! A table in a bot's message, without borders: its columns side by side,
//! their cells wrapped, or where they can't fit each row stacked, a cell a
//! line after its heading. No cell is ever cut.

use super::{Cell, Words, after, columns, flow};
use forge_text::code::table::Align;
use forge_text::markup::{Piece, Table, Voice};
use ratatui::text::Span;

/// Blank columns between two columns, and after a stacked row's heading.
const GAP: usize = 2;
/// A column whose words are shorter gets this many columns before a table
/// is stacked.
const LEAST: usize = 12;

/// What a cell says, measured.
struct Measured<'a> {
    cells: Vec<Cell<'a>>,
    /// The columns its longest explicit line takes.
    whole: usize,
    /// The columns its longest word takes.
    word: usize,
}

type Spans = Vec<Span<'static>>;

impl Words<'_> {
    /// A table's rows.
    pub(super) fn table(&self, table: &Table, width: usize) -> Vec<Spans> {
        let indent = table.indent.min(width / 2);
        let room = width - indent;
        let head = self.measured(&table.head);
        let body: Vec<Vec<Measured<'_>>> =
            table.rows.iter().map(|row| self.measured(row)).collect();
        let mut sizes = vec![(0, 0); table.columns.len()];
        for row in body.iter().chain([&head]) {
            for (size, cell) in sizes.iter_mut().zip(row) {
                *size = (size.0.max(cell.whole), size.1.max(cell.word));
            }
        }
        let rows = match widths(&sizes, room) {
            Some(widths) => self.side_by_side(&head, &body, &table.columns, &widths),
            None => self.stacked(&head, &body, room),
        };
        rows.into_iter().map(|row| after(indent, row)).collect()
    }

    fn measured(&self, row: &[Vec<Piece>]) -> Vec<Measured<'_>> {
        row.iter().map(|cell| measure(self.cells(cell))).collect()
    }

    fn side_by_side(
        &self,
        head: &[Measured<'_>],
        body: &[Vec<Measured<'_>>],
        aligns: &[Align],
        widths: &[usize],
    ) -> Vec<Spans> {
        let mut rows = self.across(head, aligns, widths);
        let mut rules = Vec::new();
        for (i, width) in widths.iter().enumerate() {
            if i > 0 {
                rules.push(Span::raw(" ".repeat(GAP)));
            }
            rules.push(self.rule(*width));
        }
        rows.push(rules);
        let mut above = None;
        for row in body {
            let drawn = self.across(row, aligns, widths);
            if above.is_some_and(|tall: usize| tall.max(drawn.len()) > 1) {
                rows.push(Vec::new());
            }
            above = Some(drawn.len());
            rows.extend(drawn);
        }
        rows
    }

    /// One row of the table, each cell wrapped in its column.
    fn across(&self, row: &[Measured<'_>], aligns: &[Align], widths: &[usize]) -> Vec<Spans> {
        let wrapped: Vec<Vec<Vec<Cell<'_>>>> = row
            .iter()
            .zip(widths)
            .map(|(cell, width)| flow(&cell.cells, *width, 0, 0))
            .collect();
        let tall = wrapped.iter().map(Vec::len).max().unwrap_or(1);
        let line = |y: usize| {
            let mut spans = Vec::new();
            let mut used = 0;
            let mut start = 0;
            for ((cell, width), align) in wrapped.iter().zip(widths).zip(aligns) {
                if let Some(words) = cell.get(y).filter(|words| !words.is_empty()) {
                    let takes = columns(words);
                    let spare = width.saturating_sub(takes);
                    let at = start
                        + match align {
                            Align::Left => 0,
                            Align::Center => spare / 2,
                            Align::Right => spare,
                        };
                    spans.push(Span::raw(" ".repeat(at - used)));
                    spans.extend(self.spans(words.clone()));
                    used = at + takes;
                }
                start += width + GAP;
            }
            spans
        };
        (0..tall).map(line).collect()
    }

    /// Each row as lines of its own, a cell a line after its heading, a
    /// blank row between two.
    fn stacked(
        &self,
        head: &[Measured<'_>],
        body: &[Vec<Measured<'_>>],
        room: usize,
    ) -> Vec<Spans> {
        let widest = head.iter().map(|cell| cell.whole).max().unwrap_or(0);
        let label = match widest {
            0 => 0,
            _ => widest.min((room / 3).saturating_sub(GAP)).max(1),
        };
        let start = if label == 0 { 0 } else { label + GAP };
        let labels: Vec<Vec<Vec<Cell<'_>>>> = head
            .iter()
            .map(|cell| {
                let muted = cell.cells.iter().map(|cell| Cell {
                    style: self.t.muted,
                    ..*cell
                });
                flow(&muted.collect::<Vec<_>>(), label.max(1), 0, 0)
            })
            .collect();
        // With no rows, its headings are all there is to say.
        let none = [Vec::new()];
        let body = if body.is_empty() { &none } else { body };
        let mut rows = Vec::new();
        for row in body {
            if !rows.is_empty() {
                rows.push(Vec::new());
            }
            for i in 0..head.len().max(row.len()) {
                let label = labels.get(i).map_or(&[][..], Vec::as_slice);
                let value = row.get(i).map_or(Vec::new(), |cell| {
                    flow(&cell.cells, room.saturating_sub(start).max(1), 0, 0)
                });
                for y in 0..label.len().max(value.len()) {
                    let words = label.get(y).cloned().unwrap_or_default();
                    let used = columns(&words);
                    let mut spans = self.spans(words);
                    if let Some(words) = value.get(y).filter(|words| !words.is_empty()) {
                        spans.push(Span::raw(" ".repeat(start.saturating_sub(used))));
                        spans.extend(self.spans(words.clone()));
                    }
                    rows.push(spans);
                }
            }
        }
        rows
    }
}

fn measure(cells: Vec<Cell<'_>>) -> Measured<'_> {
    let words = cells.split(|cell| cell.shown == " " || cell.voice == Voice::Break);
    let whole = cells
        .split(|cell| cell.voice == Voice::Break)
        .map(columns)
        .max()
        .unwrap_or(0);
    Measured {
        whole,
        word: words.map(columns).max().unwrap_or(0),
        cells,
    }
}

/// How wide each column is in `room`, from what its widest cell and its
/// longest word take; `None` if they don't fit side by side. One that
/// can't be as wide as its widest cell gets an even share of what's left.
fn widths(sizes: &[(usize, usize)], room: usize) -> Option<Vec<usize>> {
    let gaps = sizes.len().saturating_sub(1) * GAP;
    let room = room.checked_sub(gaps)?;
    let wholes = sizes.iter().map(|(whole, _)| *whole);
    if wholes.clone().sum::<usize>() <= room {
        return Some(wholes.collect());
    }
    let mut widths: Vec<usize> = sizes
        .iter()
        .map(|(whole, word)| (*word).max(LEAST).min(*whole))
        .collect();
    let mut spare = room.checked_sub(widths.iter().sum())?;
    while spare > 0 {
        // Together they want more than there's room for, so one is short.
        for (width, (whole, _)) in widths.iter_mut().zip(sizes) {
            if *width < *whole && spare > 0 {
                *width += 1;
                spare -= 1;
            }
        }
    }
    Some(widths)
}

#[cfg(test)]
mod tests {
    use super::super::tests::bots;
    use super::widths;
    use forge_text::markup::Reply;

    fn drawn(text: &str, width: usize) -> Vec<String> {
        let rows = bots(text, width, Reply::Whole);
        rows.iter()
            .map(|row| {
                row.trim_start_matches('│')
                    .trim_start_matches(' ')
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn columns_grow_evenly_until_the_width_is_used() {
        assert_eq!(widths(&[(5, 5), (20, 4)], 27), Some(vec![5, 20]));
        assert_eq!(widths(&[(5, 5), (20, 4)], 26), Some(vec![5, 19]));
        assert_eq!(
            widths(&[(30, 4), (30, 15), (30, 4)], 46),
            Some(vec![13, 16, 13]),
            "3 to spare, 1 each"
        );
        assert_eq!(widths(&[(30, 4), (30, 4)], 29), Some(vec![14, 13]));
        assert_eq!(widths(&[(30, 4), (30, 4)], 26), Some(vec![12, 12]));
        assert_eq!(widths(&[(30, 4), (30, 4)], 25), None);
    }

    #[test]
    fn a_tables_cells_stand_at_their_columns_sides() {
        let text = "| a | bcde | fg |\n|:-|:-:|-:|\n| 日本 | x | 1 | more |\n| y |";
        assert_eq!(
            drawn(text, 40),
            [
                "a     bcde  fg",
                "────  ────  ──  ────",
                "日本   x     1  more",
                "y",
            ]
        );
        assert_eq!(drawn("|a|b|\n|-|-|", 40), ["a  b", "─  ─"], "head only");
    }

    #[test]
    fn br_breaks_only_a_cell_and_measures_each_of_its_lines() {
        let text = "A | B\n---|---\nfirst<br>second | last";
        assert_eq!(
            drawn(text, 40),
            ["A       B", "──────  ────", "first   last", "second"]
        );
        assert_eq!(drawn(text, 10), ["A  first", "second", "B  last"]);
        assert_eq!(
            drawn("a<br>b | c\n---|---\nx<br><br>y | z", 40),
            ["a  c", "b", "─  ─", "x  z", "", "y",]
        );
        assert_eq!(
            drawn("| A |\n|---|\n| `a<br>b` \\<br> <!-- <br> --> |", 80),
            [
                "A",
                "───────────────────────────",
                "`a<br>b` <br> <!-- <br> -->",
            ]
        );
    }

    /// One column less and its columns don't fit side by side.
    #[test]
    fn a_table_is_stacked_only_where_its_columns_dont_fit() {
        let text = "|a|b|\n|-|-|\n|aaaa aaaa aaaa aaaa|bbbb bbbb bbbb bbbb|\n|c||d|\n||e|";
        assert_eq!(
            drawn(text, 29),
            [
                "a             b             ",
                "────────────  ────────────  ─",
                "aaaa aaaa     bbbb bbbb",
                "aaaa aaaa     bbbb bbbb",
                "",
                "c                           d",
                "e",
            ]
            .map(str::trim_end)
        );
        assert_eq!(
            drawn(text, 28),
            [
                "a  aaaa aaaa aaaa aaaa",
                "b  bbbb bbbb bbbb bbbb",
                "",
                "a  c",
                "b",
                "d",
                "",
                "a",
                "b  e",
            ]
        );
    }

    #[test]
    fn a_stacked_headings_words_wrap_in_a_third_of_the_width() {
        let long = "x".repeat(20);
        let text = format!("|Last result|b|\n|-|-|\n|{long}|{long}|");
        assert_eq!(
            drawn(&text, 24),
            [
                "Last    xxxxxxxxxxxxxxxx",
                "result  xxxx",
                "b       xxxxxxxxxxxxxxxx",
                "xxxx",
            ]
        );
        let alone = format!("|{long}|{long}|\n|-|-|");
        assert_eq!(drawn(&alone, 24).concat(), long.repeat(2), "head only");
    }
}
