//! Where the keys are, said one way on every page (DESIGN.md, "Where the
//! keys are"). Each list has a row it's on: the place you're in, a card, a
//! run. Where the keys move it, that row is lit and its mark is in the
//! accent. Anywhere else it has the mark alone, muted: that's the row they
//! come back to, and nothing on it looks as if `↑` and `↓` moved it.

use super::Theme;
use super::rows::Row;
use crate::tui::app::App;
use crate::tui::focus::KeysOn;
use ratatui::style::Style;

/// The mark of the row a list is on, in the margin of the page.
pub(super) const MARK: &str = " ›";

/// How a list shows the row it's on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cursor {
    /// The keys move it: it's the one lit row of the screen.
    Lit,
    /// The keys are elsewhere.
    Quiet,
}

impl Cursor {
    /// The row of `part`, by where the keys are now.
    pub(super) fn of(app: &App, part: KeysOn) -> Self {
        if app.keys_on() == part {
            Self::Lit
        } else {
            Self::Quiet
        }
    }

    /// The row the page's own list is on.
    pub(super) fn on_page(app: &App) -> Self {
        Self::of(app, KeysOn::Page)
    }

    /// The style of its mark.
    pub(super) fn mark(self, t: &Theme) -> Style {
        match self {
            Self::Lit => t.accent,
            Self::Quiet => t.muted,
        }
    }

    /// What's behind it.
    pub(super) fn ground(self, t: &Theme) -> Style {
        match self {
            Self::Lit => t.picked,
            Self::Quiet => Style::new(),
        }
    }

    /// `row`, all there is of what the list is on, `width` columns wide.
    pub(super) fn row(self, t: &Theme, row: Row, width: u16) -> Row {
        row.marked(MARK, self.mark(t))
            .fill(0, width, self.ground(t))
    }

    /// `rows`, those of the one thing the list is on, `width` columns wide:
    /// the first has the mark.
    pub(super) fn rows(self, t: &Theme, rows: Vec<Row>, width: u16) -> Vec<Row> {
        let rows = rows.into_iter().enumerate().map(|(at, row)| match at {
            0 => self.row(t, row, width),
            _ => row.fill(0, width, self.ground(t)),
        });
        rows.collect()
    }
}
