//! A field of a form in the chat, and where the cursor is in the form.
//!
//! What you write in one has your bar at its left, in the accent while the
//! keys are in it: a form may have several.

use super::Theme;
use super::rows::Row;
use super::words::MINE;
use crate::tui::composer::{Breaks, Writing};
use forge::text::one_line;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The columns of its bar, and the blank one after it.
const HANG: usize = 2;

/// Whether the keys write in a field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Keys {
    Here,
    Elsewhere,
}

/// A place in a page of rows: its column, and its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct At {
    pub column: usize,
    pub row: usize,
}

impl At {
    /// Put the cursor there, in rows painted from the top of `area`.
    pub fn put(self, frame: &mut Frame<'_>, area: Rect) {
        let by = |cells: usize| u16::try_from(cells).unwrap_or(u16::MAX / 2);
        frame.set_cursor_position((area.x + by(self.column), area.y + by(self.row)));
    }
}

/// What the chat shows of a form, and where the cursor is in it.
pub(super) struct Shown {
    pub rows: Vec<Row>,
    pub cursor: Option<At>,
}

impl From<Vec<Row>> for Shown {
    fn from(rows: Vec<Row>) -> Self {
        Self { rows, cursor: None }
    }
}

/// The columns of a field `width` columns wide for its text: after its bar,
/// and with one left at the end for the cursor.
pub(super) fn room(width: usize) -> usize {
    width.saturating_sub(HANG + 1).max(1)
}

/// `writing` in rows `width` columns wide, with `empty` said while there's
/// nothing in it, and where in them its cursor is.
pub(super) fn field(
    writing: &Writing,
    empty: &str,
    keys: Keys,
    width: usize,
    t: &Theme,
) -> (Vec<Row>, At) {
    let laid = writing.rows(room(width), Breaks::Marked);
    let (row, column) = writing.place(&laid);
    let yours = match keys {
        Keys::Here => t.accent,
        Keys::Elsewhere => t.muted,
    };
    let rows = laid.into_iter().map(|bytes| {
        let written = match writing.text() {
            "" => Span::styled(empty.to_string(), t.muted),
            text => Span::styled(one_line(&text[bytes]), t.text),
        };
        let bar = Span::styled(MINE, Theme::solid(yours));
        Row::new(0, vec![bar, Span::raw(" "), written])
    });
    let cursor = At {
        column: HANG + column,
        row,
    };
    (rows.collect(), cursor)
}
