//! Lines with painted stretches behind them: how a card, a block of output
//! or the row a list is on gets its background. A paragraph can't do it,
//! because a background must reach past the text to the block's edge.

use crate::tui::spots::{Broken, Spots, Target};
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
    /// The stretches a click goes somewhere from, and where to: the column
    /// each starts at and its width.
    targets: Vec<(u16, u16, Target)>,
    /// The bots it says the work of, by their ids.
    bots: Vec<String>,
    /// Whether it counts the bots that read for your `@all`.
    readers: bool,
    /// Whether it's of a limit of yours that's reached.
    limit_reached: bool,
    /// The columns before its own text: marks, and what it's set in by.
    edge: u16,
    /// How it came of the row above, if that one was too long.
    broken: Option<Broken>,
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
            edge: indent,
            ..Self::default()
        }
    }

    /// The row after `edge`, what's painted behind it moved with it.
    #[must_use]
    pub fn after<const N: usize>(mut self, edge: [Span<'static>; N]) -> Self {
        let wide = edge.iter().map(Span::width).sum::<usize>();
        let by = u16::try_from(wide).unwrap_or(u16::MAX);
        self.line.spans.splice(0..0, edge);
        for (from, _, _) in &mut self.fills {
            *from = from.saturating_add(by);
        }
        self.edge = self.edge.saturating_add(by);
        self
    }

    /// The row with its own text from column `edge` on, going on from the
    /// row above it as `broken` says: what's copied of it is that.
    #[must_use]
    pub fn worded(mut self, edge: usize, broken: Option<Broken>) -> Self {
        self.edge = u16::try_from(edge).unwrap_or(u16::MAX);
        self.broken(broken)
    }

    /// The row going on from the one above it as `broken` says.
    #[must_use]
    pub fn broken(mut self, broken: Option<Broken>) -> Self {
        self.broken = broken;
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
    pub fn on(self, target: impl Into<Target>) -> Self {
        self.on_part(0, u16::MAX, target)
    }

    /// The row as part of `target`, but for its parts that already go
    /// somewhere.
    #[must_use]
    pub fn on_the_rest(mut self, target: impl Into<Target>) -> Self {
        self.targets.insert(0, (0, u16::MAX, target.into()));
        self
    }

    /// The row's `width` columns from `from` on as part of `target`.
    #[must_use]
    pub fn on_part(mut self, from: u16, width: u16, target: impl Into<Target>) -> Self {
        self.targets.push((from, width, target.into()));
        self
    }

    /// The row as one that says what `bot` does.
    #[must_use]
    pub fn saying_work_of(mut self, bot: &str) -> Self {
        self.bots.push(bot.into());
        self
    }

    /// The row as the one that counts the bots reading for your `@all`.
    #[must_use]
    pub fn counting_readers(mut self) -> Self {
        self.readers = true;
        self
    }

    /// The row as one that says a limit of yours is reached.
    #[must_use]
    pub fn saying_limit_reached(mut self) -> Self {
        self.limit_reached = true;
        self
    }

    /// Whether part of the row is filled with `style`.
    #[cfg(test)]
    pub fn filled(&self, style: Style) -> bool {
        self.fills.iter().any(|(_, _, s)| *s == style)
    }
}

/// [`paint`], and note in `spots` what a click on each row goes to, which of
/// its columns are its own text and what it says that the footer then
/// doesn't.
pub(super) fn paint_targets(frame: &mut Frame<'_>, spots: &Spots, area: Rect, rows: &[Row]) {
    paint(frame, area, rows);
    note_targets(spots, area, rows);
    for (y, row) in (area.y..area.bottom()).zip(rows) {
        let column = |cells: usize| {
            let cells = u16::try_from(cells).unwrap_or(u16::MAX);
            area.x.saturating_add(cells).min(area.right())
        };
        let own = column(usize::from(row.edge))..column(row.line.width());
        spots.note_text(y, own, row.broken);
        for bot in &row.bots {
            spots.note_bot(bot);
        }
        if row.readers {
            spots.note_readers();
        }
        if row.limit_reached {
            spots.note_limit_reached();
        }
    }
}

/// Note in `spots` what a click on each of `rows` goes to.
pub(super) fn note_targets(spots: &Spots, area: Rect, rows: &[Row]) {
    for (y, row) in (area.y..area.bottom()).zip(rows) {
        for (from, width, target) in &row.targets {
            let x = area.x.saturating_add(*from).min(area.right());
            let width = (*width).min(area.right() - x);
            spots.note(Rect::new(x, y, width, 1), target.clone());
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
