//! Lines with painted stretches behind them: how a card, a block of output
//! or the row a list is on gets its background. A paragraph can't do it,
//! because a background must reach past the text to the block's edge.

use crate::tui::spots::{Spots, Target};
use forge::columns::wide;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// One line on screen and the stretches painted behind it.
#[derive(Debug, Clone, Default)]
pub(super) struct Row {
    pub line: Line<'static>,
    /// Column where a stretch starts, its width and its style, in order:
    /// a later one paints over an earlier one.
    fills: Vec<(u16, u16, Style)>,
    /// What a click on it goes to, where it's drawn with [`paint_targets`].
    target: Option<Target>,
}

impl Row {
    pub fn blank() -> Self {
        Self::default()
    }

    /// `spans` after `indent` blank columns.
    pub fn new(indent: u16, spans: Vec<Span<'static>>) -> Self {
        let mut all = vec![Span::raw(" ".repeat(usize::from(indent)))];
        all.extend(spans);
        Self {
            line: Line::from(all),
            ..Self::default()
        }
    }

    /// The row after `edge`, what's painted behind it moved with it.
    #[must_use]
    pub fn after(mut self, edge: [Span<'static>; 2]) -> Self {
        let wide = edge.iter().map(Span::width).sum::<usize>();
        let by = u16::try_from(wide).unwrap_or(u16::MAX);
        self.line.spans.splice(0..0, edge);
        for (from, _, _) in &mut self.fills {
            *from = from.saturating_add(by);
        }
        self
    }

    /// The row with `mark` in its first columns, which are blank: its
    /// indent.
    #[must_use]
    pub fn marked(mut self, mark: &str, style: Style) -> Self {
        let indent = self.line.spans.first().map_or(0, |s| s.content.len());
        let rest = indent.saturating_sub(wide(mark));
        let mark = Span::styled(mark.to_string(), style);
        let blanks = Span::raw(" ".repeat(rest));
        self.line.spans.splice(..1, [mark, blanks]);
        self
    }

    /// A line as it is.
    pub fn line(line: Line<'static>) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }

    /// One span of text after `indent` blank columns.
    pub fn text(indent: u16, text: impl Into<String>, style: Style) -> Self {
        Self::new(indent, vec![Span::styled(text.into(), style)])
    }

    #[must_use]
    pub fn fill(mut self, from: u16, width: u16, style: Style) -> Self {
        self.fills.push((from, width, style));
        self
    }

    /// The row as part of `target`, which a click on it goes to.
    #[must_use]
    pub fn on(mut self, target: impl Into<Target>) -> Self {
        self.target = Some(target.into());
        self
    }

    /// Whether part of the row is filled with `style`.
    #[cfg(test)]
    pub fn filled(&self, style: Style) -> bool {
        self.fills.iter().any(|(_, _, s)| *s == style)
    }
}

/// [`paint`], and note in `spots` what a click on each row goes to.
pub(super) fn paint_targets(frame: &mut Frame<'_>, spots: &Spots, area: Rect, rows: &[Row]) {
    paint(frame, area, rows);
    for (y, row) in (area.y..area.bottom()).zip(rows) {
        if let Some(target) = &row.target {
            spots.note(Rect::new(area.x, y, area.width, 1), target.clone());
        }
    }
}

/// Draw `rows` from the top of `area`; what doesn't fit isn't drawn.
pub(super) fn paint(frame: &mut Frame<'_>, area: Rect, rows: &[Row]) {
    for (y, row) in (area.y..area.bottom()).zip(rows) {
        for (from, width, style) in &row.fills {
            let x = area.x.saturating_add(*from).min(area.right());
            let width = (*width).min(area.right() - x);
            frame
                .buffer_mut()
                .set_style(Rect::new(x, y, width, 1), *style);
        }
        frame.render_widget(&row.line, Rect::new(area.x, y, area.width, 1));
    }
}
