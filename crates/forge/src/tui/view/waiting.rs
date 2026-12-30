//! Waiting (spec §10.4, §17.2; "Waiting" in docs/design/sidebar-screens.md):
//! everything that waits on you, the oldest first. One item is open, the lit
//! one, and every other is a row that says what it asks. Those that have no
//! room for their row are counted. What one looks like is `item`'s.

mod go_on;
mod item;
mod quoted;
mod wants;

use super::ask::{self, Room, Shows, WIDEST};
use super::links::note_links;
use super::reading::{Reading, Whole};
use super::rows::{Row, paint, paint_targets};
use super::{MARGIN, Theme, over_page};
use crate::tui::app::App;
use crate::tui::spots::{Listed, Pane};
use crate::tui::waiting::Item;
use item::{Drawn, Under};
use ratatui::Frame;
use ratatui::layout::Rect;
use std::ops::Range;

/// Blank columns before the page's text, an ask's too, and after it: the
/// open one's ground starts at the first of them.
const PAD: u16 = 2;
/// How much further in the rows under an ask's first one start.
const SET_IN: u16 = 4;

pub(super) fn waiting(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let ground = ground(app, area);
    let Some(page) = Page::of(app, t, ground) else {
        let nothing = Row::text(PAD, "Nothing waits for you.", t.muted);
        return paint(frame, ground, &[nothing]);
    };
    let rows = page.rows();
    app.spots.pane(ground, Pane::List);
    paint_targets(frame, &app.spots, ground, &rows);
    note_links(app, t, ground, &rows);
}

/// Which rows of the open item show under its first, in the page's `area`.
pub(super) fn reading(app: &App, area: Rect) -> Option<Reading> {
    let t = Theme::plain();
    let page = Page::of(app, &t, ground(app, area))?;
    let under = read(page.under().rows);
    Some(under.reading(page.room(), app.read_on_from()))
}

/// How much of the plan that's open on the page's `area` shows; none if none
/// is.
pub(super) fn plan_shows(app: &App, area: Rect) -> Option<Shows> {
    let asked = app.waiting_ask()?;
    let t = Theme::plain();
    let page = Page::of(app, &t, ground(app, area))?;
    let width = page.width.saturating_sub(SET_IN);
    ask::shows(app, asked, &t, width, Room::Tight, page.room())
}

/// The first row to show so that the open item's answers are in view, if
/// they aren't in the page's `area`.
pub(super) fn answers_from(app: &App, area: Rect) -> Option<usize> {
    let t = Theme::plain();
    let page = Page::of(app, &t, ground(app, area))?;
    let under = page.under();
    let answers = under.answers?;
    let whole = read(under.rows);
    // Of answers taller than the page, those that fit between the rows that
    // say how much there is above and below.
    let most = page.room().saturating_sub(2).max(1);
    let last = answers.end.min(answers.start + most).saturating_sub(1);
    let shows = |from| {
        let reading = whole.reading(page.room(), from);
        reading.shows(answers.start) && reading.shows(last)
    };
    if shows(app.read_on_from()) {
        return None;
    }
    Some(if shows(0) { 0 } else { answers.start })
}

/// Where the items stand in the page's `area`.
fn ground(app: &App, area: Rect) -> Rect {
    let top = over_page(app, area);
    Rect {
        x: area.x + (MARGIN - PAD),
        y: area.y + top,
        width: area.width.saturating_sub(PAD).min(WIDEST),
        height: area.height.saturating_sub(top),
    }
}

/// What stands `under` the open one's first row, to be read on in.
fn read(under: Vec<Row>) -> Whole {
    Whole::new(under, Vec::new()).set_in(PAD)
}

/// The items and the room there is for them.
struct Page<'a> {
    app: &'a App,
    t: &'a Theme,
    items: Vec<Item>,
    /// The open one.
    at: usize,
    width: u16,
    height: usize,
}

impl<'a> Page<'a> {
    /// The page on this `ground`; none while nothing waits.
    fn of(app: &'a App, t: &'a Theme, ground: Rect) -> Option<Self> {
        let items = app.waiting_items();
        let lit = app.waiting_selected();
        let at = items.iter().position(|item| Some(*item) == lit)?;
        Some(Self {
            app,
            t,
            items,
            at,
            width: ground.width,
            height: ground.height.into(),
        })
    }

    fn drawn(&self, n: usize) -> Drawn<'a> {
        Drawn::new(self.app, self.t, self.items[n], n == self.at, self.width)
    }

    /// What stands under the open one's first row.
    fn under(&self) -> Under {
        self.drawn(self.at).under(self.room())
    }

    /// The open one, as far as it has room and from where you've read on
    /// to.
    fn open(&self) -> Vec<Row> {
        let open = self.drawn(self.at);
        let under = read(self.under().rows);
        let size = (self.width.saturating_sub(SET_IN).into(), self.room());
        let under = under.rows(self.app.read_on_from(), size, self.t);
        let mut rows = vec![open.head()];
        rows.extend(under.into_iter().map(|row| open.set_in(row)));
        rows
    }

    /// The open one, and around it a row for each that has room for it, with
    /// a blank one between.
    fn rows(&self) -> Vec<Row> {
        let open = self.open();
        let shown = self.shown(open.len());
        let mut rows = Vec::new();
        if let Some(next) = shown.start.checked_sub(1) {
            rows.push(self.counted(format!("↑ {} more", shown.start), next));
        }
        let folded = |n| self.drawn(n).folded();
        if shown.start < self.at {
            rows.extend((shown.start..self.at).map(folded));
            rows.push(Row::blank());
        }
        rows.extend(open);
        if self.at + 1 < shown.end {
            rows.push(Row::blank());
            rows.extend((self.at + 1..shown.end).map(folded));
        }
        let left = self.items.len() - shown.end;
        if left > 0 {
            rows.push(self.counted(format!("↓ {left} more"), shown.end));
        }
        rows
    }

    /// Which items show beside the open one, which takes `open` rows: as
    /// many as fit, those after it first.
    fn shown(&self, open: usize) -> Range<usize> {
        let all = self.items.len();
        let fits = |shown: &Range<usize>| {
            let counts = usize::from(shown.start > 0) + usize::from(shown.end < all);
            // Each side has a blank row to the open one.
            let apart = usize::from(shown.start < self.at) + usize::from(shown.end > self.at + 1);
            open + shown.len() - 1 + counts + apart <= self.height
        };
        let mut shown = self.at..self.at + 1;
        // What shows is in one piece, so the first that doesn't fit ends it.
        // One more never takes less room, except the last, which needs no
        // count: so each end is tried from the farthest.
        let end = (shown.end..=all).rev();
        shown.end = end
            .map(|end| shown.start..end)
            .find(&fits)
            .map_or(shown.end, |shown| shown.end);
        let start = 0..=shown.start;
        shown.start = start
            .map(|start| start..shown.end)
            .find(&fits)
            .map_or(shown.start, |shown| shown.start);
        shown
    }

    /// The most rows there are under the open one's first: all but what
    /// counts the others.
    fn room(&self) -> usize {
        let counts = usize::from(self.at > 0) + usize::from(self.at + 1 < self.items.len());
        self.height.saturating_sub(counts + 1)
    }

    /// How many are out at an end; a click opens the `next` of them.
    fn counted(&self, says: String, next: usize) -> Row {
        let row = Row::text(SET_IN + PAD, says, self.t.muted);
        row.on(Listed::Item(self.items[next]))
    }
}

#[cfg(test)]
mod tests;
