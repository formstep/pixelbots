//! Where the parts of the screen stand as they were last drawn, for the
//! mouse (spec §17.3): the views note them as they draw, so what's under
//! the pointer is what you see there, and nothing is laid out twice.

use forge_proto::CardColumn;
use ratatui::layout::{Position, Rect};
use std::cell::RefCell;

/// A part of a screen the wheel turns on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// A screen's list, where it stands beside or above [`Pane::Text`].
    List,
    /// What the list's selected line is, in full.
    Text,
    /// A column of the board.
    Column(CardColumn),
    /// The list of what you could write, over the chat.
    Completions,
}

/// The parts of the screen, the last one drawn on top.
#[derive(Debug, Default)]
pub struct Spots {
    panes: RefCell<Vec<(Rect, Pane)>>,
}

impl Spots {
    /// Forget them all: the screen is being drawn again.
    pub fn clear(&self) {
        self.panes.borrow_mut().clear();
    }

    pub fn pane(&self, area: Rect, pane: Pane) {
        self.panes.borrow_mut().push((area, pane));
    }

    /// The pane at `at`, if one is there.
    pub fn pane_at(&self, at: Position) -> Option<Pane> {
        let panes = self.panes.borrow();
        let on_top = panes.iter().rev().find(|(area, _)| area.contains(at));
        on_top.map(|(_, pane)| *pane)
    }
}
