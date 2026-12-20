//! What a message says, as rows: a bot's with what it marks up drawn and
//! Forge's edge before every row, yours as you wrote it. What counts as
//! marked up is [`markup`]'s to say, and which cards are links the chat's;
//! a message's head and what its bot did aren't drawn here.

use super::{HANG, Theme, link};
use crate::tui::markup::{self, Block, Fence, Line, Look, Piece};
use crate::tui::view::rows::Row;
use forge::columns::drawn;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// What starts every row of a bot's words, in the marks' column, with
/// color and without: nothing of Forge's or yours has it, so a bot can't
/// write a head, a notice or an ask that passes for a real one.
const EDGE: &str = "│ ";
/// Blank columns inside a code block, left and right.
const PAD: usize = 2;
/// The columns a tab in a code block takes.
const TAB: usize = 4;
/// What follows the last word of a reply being written.
const CURSOR: &str = "▍";

/// Whether a bot's message is all there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reply {
    Whole,
    /// More of it may come: a code block that isn't closed yet still may
    /// be.
    Writing,
}

/// A message's words and what they're laid out on.
pub(super) struct Words<'a> {
    pub text: &'a str,
    /// Where a card that opens is named, in order.
    pub links: Vec<Range<usize>>,
    pub t: &'a Theme,
    /// Columns for text, right of the marks.
    pub width: usize,
}

/// One drawn character: where it's from, what's drawn and its columns.
#[derive(Debug, Clone, Copy)]
struct Cell<'a> {
    at: usize,
    shown: &'a str,
    width: usize,
    style: Style,
}

impl Cell<'_> {
    /// One blank column of it: a tab isn't drawn by itself.
    fn blank(self) -> Self {
        Self {
            shown: " ",
            width: 1,
            ..self
        }
    }
}

impl Words<'_> {
    /// Your message, nothing in it read for marks.
    pub(super) fn yours(&self) -> Vec<Row> {
        markup::as_written(self.text)
            .iter()
            .flat_map(|line| self.line(line))
            .map(|spans| Row::new(HANG, spans))
            .collect()
    }

    /// A bot's message: every row starts with [`EDGE`].
    pub(super) fn bots(&self, reply: Reply) -> Vec<Row> {
        let mut rows = Vec::new();
        // Blank lines wait for what follows them: next to a code block
        // there's one, however many the bot wrote, and none where the
        // message starts or ends with the block.
        let mut blanks = 0;
        let mut after_fence = false;
        for block in markup::read(self.text) {
            match block {
                Block::Line(line) if line.pieces.is_empty() => blanks += 1,
                Block::Line(line) => {
                    let above = if after_fence { 1 } else { blanks };
                    rows.extend((0..above).map(|_| self.edged(Vec::new())));
                    rows.extend(self.line(&line).into_iter().map(|spans| self.edged(spans)));
                    (blanks, after_fence) = (0, false);
                }
                Block::Fence(fence) => {
                    if !rows.is_empty() {
                        rows.push(self.edged(Vec::new()));
                    }
                    rows.extend(self.fence(&fence, reply));
                    (blanks, after_fence) = (0, true);
                }
            }
        }
        if !after_fence {
            rows.extend((0..blanks).map(|_| self.edged(Vec::new())));
        }
        if reply == Reply::Writing {
            self.cursor(&mut rows);
        }
        rows
    }

    fn edged(&self, mut spans: Vec<Span<'static>>) -> Row {
        spans.insert(0, Span::styled(EDGE, self.t.muted));
        Row::new(0, spans)
    }

    /// Puts the cursor after the last word, on a row of its own if that
    /// one is full.
    fn cursor(&self, rows: &mut Vec<Row>) {
        let cursor = Span::styled(CURSOR, self.t.text);
        let full = usize::from(HANG) + self.width;
        match rows.last_mut() {
            Some(last) if last.line.width() < full => last.line.push_span(cursor),
            _ => rows.push(self.edged(vec![cursor])),
        }
    }

    /// A code block: a panel as wide as the text, its spaces kept.
    fn fence(&self, fence: &Fence, reply: Reply) -> Vec<Row> {
        let t = self.t;
        let first = if fence.closing.is_none() && reply == Reply::Whole {
            &fence.opening
        } else {
            &fence.language
        };
        let head = (!first.is_empty()).then_some((first, t.muted));
        let code = fence.code.iter().map(|at| (at, t.text));
        let mut rows: Vec<Vec<Span<'static>>> = head
            .into_iter()
            .chain(code)
            .flat_map(|(at, style)| self.code(at, style))
            .collect();
        if rows.is_empty() {
            rows.push(Vec::new());
        }
        let panel = u16::try_from(self.width).unwrap_or(u16::MAX);
        rows.into_iter()
            .map(|mut spans| {
                spans.insert(0, Span::styled(t.edge, t.muted));
                self.edged(spans).fill(HANG, panel, t.panel)
            })
            .collect()
    }

    /// A line of code, cut where the block's width ends.
    fn code(&self, at: &Range<usize>, style: Style) -> Vec<Vec<Span<'static>>> {
        let room = self.width.saturating_sub(PAD * 2);
        let mut rows = vec![Vec::new()];
        let mut used = 0;
        let cells = cells(self.text, at, style).flat_map(|cell| match cell.shown {
            "\t" => std::iter::repeat_n(cell.blank(), TAB),
            _ => std::iter::repeat_n(cell, 1),
        });
        for cell in cells {
            if used + cell.width > room && used > 0 {
                rows.push(Vec::new());
                used = 0;
            }
            rows.last_mut().expect("a row").push(cell);
            used += cell.width;
        }
        rows.into_iter().map(|row| self.spans(row)).collect()
    }

    /// A line in as many rows as it takes: wrapped at its spaces, a word
    /// split only where it's longer than a row.
    fn line(&self, line: &Line) -> Vec<Vec<Span<'static>>> {
        // However deep it's set in, half the width is for words.
        let most = self.width / 2;
        let (indent, hang) = (line.indent.min(most), line.hang.min(most));
        let cells: Vec<Cell<'_>> = line
            .pieces
            .iter()
            .flat_map(|Piece { at, look }| cells(self.text, at, self.style(*look)))
            .map(|cell| match cell.shown {
                "\t" => cell.blank(),
                _ => cell,
            })
            .collect();
        let mut rows: Vec<Vec<Cell<'_>>> = vec![Vec::new()];
        let mut used = indent;
        let mut gap: &[Cell<'_>] = &[];
        for run in cells.chunk_by(|a, b| (a.shown == " ") == (b.shown == " ")) {
            if run[0].shown == " " {
                gap = run;
                continue;
            }
            let columns = |cells: &[Cell<'_>]| cells.iter().map(|c| c.width).sum::<usize>();
            let row = rows.last_mut().expect("a row");
            if !row.is_empty() && used + columns(gap) + columns(run) > self.width {
                rows.push(Vec::new());
                used = hang;
            } else if !row.is_empty() {
                row.extend(gap);
                used += columns(gap);
            }
            for cell in run {
                let row = rows.last_mut().expect("a row");
                if used + cell.width > self.width && !row.is_empty() {
                    rows.push(vec![*cell]);
                    used = hang;
                } else {
                    row.push(*cell);
                }
                used += cell.width;
            }
            gap = &[];
        }
        rows.into_iter()
            .enumerate()
            .map(|(i, row)| {
                let before = if i == 0 { indent } else { hang };
                let mut spans = self.spans(row);
                if before > 0 {
                    spans.insert(0, Span::raw(" ".repeat(before)));
                }
                spans
            })
            .collect()
    }

    fn style(&self, look: Look) -> Style {
        match look {
            Look::Text => self.t.text,
            Look::Bold => self.t.strong,
            Look::Mark => self.t.muted,
        }
    }

    /// A row's cells as spans, a card's number in it a link if all of it
    /// is in this row.
    fn spans(&self, mut row: Vec<Cell<'_>>) -> Vec<Span<'static>> {
        if let (Some(first), Some(last)) = (row.first(), row.last()) {
            let (start, end) = (first.at, last.at + last.shown.len());
            let from = self.links.partition_point(|at| at.start < start);
            let here = self.links[from..].iter().take_while(|at| at.end <= end);
            for at in here {
                for cell in row.iter_mut().filter(|cell| at.contains(&cell.at)) {
                    cell.style = link(self.t);
                }
            }
        }
        row.chunk_by(|a, b| a.style == b.style)
            .map(|same| {
                let shown: String = same.iter().map(|cell| cell.shown).collect();
                Span::styled(shown, same[0].style)
            })
            .collect()
    }
}

/// The characters of `text` at `at`, as they're drawn.
fn cells<'a>(
    text: &'a str,
    at: &Range<usize>,
    style: Style,
) -> impl Iterator<Item = Cell<'a>> + use<'a> {
    let mut from = at.start;
    drawn(&text[at.clone()]).map(move |(shown, width)| {
        let at = from;
        from += shown.len();
        Cell {
            at,
            shown,
            width,
            style,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge::columns::wide;
    use ratatui::style::Modifier;

    fn words<'a>(text: &'a str, t: &'a Theme, width: usize) -> Words<'a> {
        let links = crate::tui::cards::named(text);
        Words {
            text,
            links: links.into_iter().map(|(at, _)| at).collect(),
            t,
            width,
        }
    }

    fn shown(rows: &[Row]) -> Vec<String> {
        let row = |row: &Row| row.line.to_string().trim_end().to_string();
        rows.iter().map(row).collect()
    }

    /// A bot's message without color, `width` columns wide.
    fn bots(text: &str, width: usize, reply: Reply) -> Vec<String> {
        shown(&words(text, &Theme::plain(), width).bots(reply))
    }

    #[test]
    fn a_list_hangs_and_bold_loses_its_marks() {
        let text = "**Checks:**\n- `cargo test` fails one run in five\n  - see **this** one too";
        assert_eq!(
            bots(text, 20, Reply::Whole),
            [
                "│ Checks:",
                "│ - `cargo test` fails",
                "│   one run in five",
                "│   - see this one too",
            ]
        );
        let t = Theme::color();
        let rows = words(text, &t, 40).bots(Reply::Whole);
        let style = |row: usize, said: &str| {
            let spans = &rows[row].line.spans;
            spans.iter().find(|s| s.content == said).unwrap().style
        };
        assert_eq!(style(0, "Checks:"), t.strong);
        assert_eq!(style(1, "-"), t.muted);
        assert_eq!(style(1, "`"), t.muted);
        assert_eq!(style(1, "cargo test"), t.text);
    }

    #[test]
    fn a_fence_keeps_its_spaces_and_stands_one_row_apart() {
        let text =
            "So:\n```\nfn a() {\n\tb(1,  2);\n}\n```\n\n\nThen\n\n```rs\nx\n```\n```\ny\n```";
        assert_eq!(
            bots(text, 14, Reply::Whole),
            [
                "│ So:",
                "│",
                "│ │ fn a() {",
                "│ │     b(1,",
                "│ │ 2);",
                "│ │ }",
                "│",
                "│ Then",
                "│",
                "│ │ rs",
                "│ │ x",
                "│",
                "│ │ y",
            ]
        );
        let alone = bots("```\nx\n```\n", 20, Reply::Whole);
        assert_eq!(alone, ["│ │ x"], "no blank row where a message ends");
    }

    #[test]
    fn a_fence_that_never_closes_shows_how_it_opened() {
        let open = "```sh\nls";
        assert_eq!(bots(open, 20, Reply::Whole), ["│ │ ```sh", "│ │ ls"]);
        assert_eq!(
            bots(open, 20, Reply::Writing),
            ["│ │ sh", "│ │ ls▍"],
            "it may still close"
        );
        assert_eq!(bots("```", 20, Reply::Writing), ["│ │ ▍"]);
    }

    #[test]
    fn the_cursor_is_never_pushed_off_a_full_row() {
        assert_eq!(bots("", 10, Reply::Writing), ["│ ▍"]);
        assert_eq!(bots("123456789", 10, Reply::Writing), ["│ 123456789▍"]);
        assert_eq!(
            bots("1234567890", 10, Reply::Writing),
            ["│ 1234567890", "│ ▍"]
        );
    }

    #[test]
    fn a_line_set_in_deep_keeps_half_the_width_for_words() {
        let text = format!("{}one two three", " ".repeat(60));
        assert_eq!(
            bots(&text, 20, Reply::Whole),
            [
                format!("│ {}one two", " ".repeat(10)),
                format!("│ {}three", " ".repeat(10)),
            ]
        );
    }

    #[test]
    fn a_cards_number_is_a_link_in_bold_in_code_and_in_a_fence_but_not_split() {
        let t = Theme::color();
        let links = |text: &str, width: usize| -> Vec<String> {
            let rows = words(text, &t, width).bots(Reply::Whole);
            let spans = rows.iter().flat_map(|row| row.line.spans.clone());
            let linked = spans.filter(|s| s.style.add_modifier.contains(Modifier::UNDERLINED));
            linked
                .map(|s| {
                    assert_eq!(s.style, link(&t), "a link is never bold");
                    s.content.into_owned()
                })
                .collect()
        };
        assert_eq!(links("**see #61 now** and #62", 40), ["#61", "#62"]);
        assert_eq!(links("- `see #61`\n  (#62)", 40), ["#61", "#62"]);
        assert_eq!(links("```\n\tx #61\n```", 40), ["#61"]);
        assert_eq!(links("one two three #61", 14), ["#61"], "after a wrap");
        assert_eq!(links("```\nxxxxxxxx #6123\n```", 16), [] as [&str; 0]);
    }

    /// Nothing but spaces between words is dropped, at any width, and no
    /// row is wider than it may be.
    #[test]
    fn no_word_is_lost_and_no_row_too_wide() {
        let text = "- 日本語です ⚠️⚠️ and a_word_longer_than_a_row_is\n      deep\n\
                    | a | b |\n```\n\tcode  👨‍👩‍👧 end\n```\n12) x";
        let squeezed = |s: &str| s.replace(['`', ' ', '\t', '\n', '│'], "");
        for width in 10..60 {
            let rows = bots(text, width, Reply::Whole);
            assert_eq!(squeezed(&rows.concat()), squeezed(text), "{width}");
            for row in rows {
                assert!(wide(&row) <= width + 2, "{width}: {row:?}");
                assert!(row.starts_with('│'), "{width}: {row:?}");
            }
        }
    }

    #[test]
    fn your_message_has_no_edge_and_stays_as_written() {
        let t = Theme::plain();
        let rows = words("**a** `b`\n  - c", &t, 40).yours();
        assert_eq!(shown(&rows), ["  **a** `b`", "    - c"]);
    }
}
