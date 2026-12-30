//! Fenced code: syntax colors and literal spacing, set under its item's
//! words. The surrounding quote and blank rows belong to the block layout.

use super::{Cell, Laid, Words, after, cells, flow};
use crate::tui::spots::Broken;
use crate::tui::syntax::{Part, Reader as Syntax};
use crate::tui::view::rows::Row;
use forge_text::markup::{Fence, Line, Reply};
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// Blank columns inside a code block, left and right.
const PAD: usize = 2;
/// The columns a tab in a code block takes.
const TAB: usize = 4;

impl Words<'_> {
    /// A code block's literal lines, with the language's syntax colors.
    pub(super) fn fence(&self, fence: &Fence, reply: Reply, width: usize) -> Vec<Row> {
        let t = self.t;
        // Leave room for one wide character after the left padding. In a
        // tight quote, reduce list indentation and then the spare right pad,
        // rather than letting the code overflow or dropping its character.
        let indent = fence
            .indent
            .min(width / 2)
            .min(width.saturating_sub(PAD + 2));
        let room = width
            .saturating_sub(indent + PAD * 2)
            .max(2)
            .min(width.saturating_sub(indent + PAD));
        let first = if fence.closing.is_none() && reply == Reply::Whole {
            &fence.opening
        } else {
            &fence.language
        };
        let mut rows = Vec::new();
        if !first.is_empty() {
            rows.extend(self.code(first, room, |_| t.muted));
        }
        let mut syntax = Syntax::of(&self.text[fence.language.clone()]);
        let plain = if syntax.knows() { t.text } else { t.marks.code };
        for at in &fence.code {
            let parts = syntax.line(&self.text[at.clone()]);
            rows.extend(self.code(at, room, |byte| {
                let part = parts.partition_point(|(part, _)| part.end <= byte - at.start);
                match parts.get(part) {
                    Some((_, Part::Plain)) | None => plain,
                    Some((_, part)) => self.part(*part),
                }
            }));
        }
        if rows.is_empty() {
            rows.push(Laid {
                spans: Vec::new(),
                edge: 0,
                broken: None,
            });
        }
        let prefix = fence.prefix.as_ref().map(|line| self.prefix(line, indent));
        let mut prefix = prefix.unwrap_or_default();
        // A very deep marker may itself wrap. Keep it all, placing code
        // beside its last row rather than clipping any of the marker.
        let last = prefix.pop();
        let mut drawn: Vec<Row> = prefix.into_iter().map(Row::from).collect();
        for (i, mut laid) in rows.into_iter().enumerate() {
            let edge = if i == 0 {
                last.as_ref().map_or_else(
                    || vec![Span::raw(" ".repeat(indent))],
                    |prefix| {
                        let mut spans = prefix.spans.clone();
                        let used: usize = spans.iter().map(Span::width).sum();
                        spans.push(Span::raw(" ".repeat(indent.saturating_sub(used))));
                        spans
                    },
                )
            } else {
                vec![Span::raw(" ".repeat(indent))]
            };
            let mut before = edge;
            before.push(Span::styled(t.edge, t.muted));
            before.append(&mut laid.spans);
            laid.spans = before;
            laid.edge = indent + PAD;
            drawn.push(Row::from(laid));
        }
        drawn
    }

    /// Every marker before code on an item's opening line. Tabs take their
    /// structural columns, and a deep prefix wraps within the code's indent.
    fn prefix(&self, line: &Line, indent: usize) -> Vec<Laid> {
        let before = line.indent.min(indent.saturating_sub(1));
        let cells: Vec<_> = self
            .cells(&line.pieces)
            .into_iter()
            .flat_map(|cell| {
                let many = if self.text.as_bytes()[cell.at] == b'\t' {
                    TAB
                } else {
                    1
                };
                std::iter::repeat_n(cell, many)
            })
            .collect();
        flow(&cells, indent.max(1), before, before)
            .into_iter()
            .map(|row| Laid {
                spans: after(before, self.spans(row)),
                edge: before,
                broken: None,
            })
            .collect()
    }

    /// How a part of a code block looks.
    fn part(&self, part: Part) -> Style {
        let code = &self.t.code;
        match part {
            Part::Plain => self.t.text,
            Part::Keyword => code.keyword,
            Part::Type => code.kind,
            Part::Name => code.name,
            Part::Text => code.text,
            Part::Number => code.number,
            Part::Comment => code.comment,
            Part::Added => self.t.good,
            Part::Removed => self.t.bad,
        }
    }

    /// A literal line, cut at its width without dropping any spaces.
    fn code(&self, at: &Range<usize>, room: usize, style: impl Fn(usize) -> Style) -> Vec<Laid> {
        let mut rows = vec![Vec::new()];
        let mut used = 0;
        let cells = cells(self.text, at, self.t.text).flat_map(|cell| {
            let cell = Cell {
                style: style(cell.at),
                ..cell
            };
            match cell.shown {
                "\t" => std::iter::repeat_n(cell.blank(), TAB),
                _ => std::iter::repeat_n(cell, 1),
            }
        });
        for cell in cells {
            if used + cell.width > room && used > 0 {
                rows.push(Vec::new());
                used = 0;
            }
            rows.last_mut().expect("a row").push(cell);
            used += cell.width;
        }
        rows.into_iter()
            .enumerate()
            .map(|(i, row)| Laid {
                spans: self.spans(row),
                edge: 0,
                broken: (i > 0).then_some(Broken::Word),
            })
            .collect()
    }
}
