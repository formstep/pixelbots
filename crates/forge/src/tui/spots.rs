//! Where the parts of the screen stand as they were last drawn, for the
//! mouse (spec §17.3): the views note them as they draw, so what's under
//! the pointer is what you see there, and nothing is laid out twice. Also
//! where each list was scrolled to, so that it stays still while what you
//! pick in it is in view.

use forge_proto::CardColumn;
use ratatui::layout::{Position, Rect};
use std::cell::RefCell;
use std::ops::Range;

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

/// A list longer than its place on the screen can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Automations,
    Cards(CardColumn),
    Files,
    Log,
    Memories,
    Runs,
    Waiting,
}

/// The parts of the screen, the last one drawn on top.
#[derive(Debug, Default)]
pub struct Spots {
    panes: RefCell<Vec<(Rect, Pane)>>,
    /// The first row each list showed.
    tops: RefCell<Vec<(List, usize)>>,
}

impl Spots {
    /// Forget where the parts were: the screen is being drawn again.
    pub fn clear(&self) {
        self.panes.borrow_mut().clear();
    }

    pub fn pane(&self, area: Rect, pane: Pane) {
        self.panes.borrow_mut().push((area, pane));
    }

    /// The first row of `list` to show in `room` rows, so that the rows to
    /// `keep` are in view: where it was, or as little from there as does.
    pub fn top(&self, list: List, keep: Range<usize>, len: usize, room: usize) -> usize {
        let top = self
            .last_top(list)
            .max(keep.end.saturating_sub(room))
            .min(keep.start)
            .min(len.saturating_sub(room));
        self.scrolled(list, top);
        top
    }

    /// The first row `list` showed when it was last drawn.
    pub fn last_top(&self, list: List) -> usize {
        let tops = self.tops.borrow();
        let found = tops.iter().find(|(of, _)| *of == list);
        found.map_or(0, |(_, top)| *top)
    }

    /// `list` shows its rows from `top` on now.
    pub fn scrolled(&self, list: List, top: usize) {
        let mut tops = self.tops.borrow_mut();
        tops.retain(|(of, _)| *of != list);
        tops.push((list, top));
    }

    /// The pane at `at`, if one is there.
    pub fn pane_at(&self, at: Position) -> Option<Pane> {
        let panes = self.panes.borrow();
        let on_top = panes.iter().rev().find(|(area, _)| area.contains(at));
        on_top.map(|(_, pane)| *pane)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_moves_only_as_far_as_keeps_the_picked_row_in_view() {
        let spots = Spots::default();
        let mut top = |at: usize| spots.top(List::Log, at..at + 1, 20, 5);
        assert_eq!([3, 4, 5, 9].map(&mut top), [0, 0, 1, 5]);
        assert_eq!(
            [8, 5, 4].map(&mut top),
            [5, 5, 4],
            "back up: still, then on"
        );
        assert_eq!([19, 0].map(&mut top), [15, 0]);
        // Fewer rows than there were, or room for all: from the top.
        spots.scrolled(List::Log, 15);
        assert_eq!(spots.top(List::Log, 2..3, 3, 5), 0);
        assert_eq!(spots.last_top(List::Runs), 0, "each its own");
    }
}
