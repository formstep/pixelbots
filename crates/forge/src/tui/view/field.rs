//! A field of a form in the chat, and where the cursor is in the form.
//!
//! What you write in one is on the composer's panel with your bar, which
//! has the accent while the keys are in it.

use super::Theme;
use super::rows::Row;
use super::words::{HANG, MINE, bar};
use crate::tui::composer::{Breaks, Writing};
use forge::text::one_line;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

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

/// `writing` in rows `width` columns wide, with `empty` said while there's
/// nothing in it, and where in them its cursor is.
pub(super) fn field(
    writing: &Writing,
    empty: &str,
    keys: Keys,
    width: usize,
    t: &Theme,
) -> (Vec<Row>, At) {
    let hang = usize::from(HANG);
    // One column is left at the end for the cursor.
    let laid = writing.rows(width.saturating_sub(hang + 1).max(1), Breaks::Marked);
    let (row, column) = writing.place(&laid);
    let yours = match keys {
        Keys::Here => t.accent,
        Keys::Elsewhere => t.muted,
    };
    let across = u16::try_from(width).unwrap_or(u16::MAX);
    let rows = laid.into_iter().map(|bytes| {
        let written = match writing.text() {
            "" => Span::styled(empty.to_string(), t.muted),
            text => Span::styled(one_line(&text[bytes]), t.text),
        };
        let spans = [bar(MINE, yours).to_vec(), vec![written]].concat();
        Row::new(0, spans).fill(0, across, t.panel)
    });
    let cursor = At {
        column: hang + column,
        row,
    };
    (rows.collect(), cursor)
}
