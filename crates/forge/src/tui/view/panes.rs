//! How the factory page and its runs lay out a list and the detail of what's
//! picked in it (spec §17.2): side by side where there's room. The list
//! scrolls so that the picked line stays in view, under what's held above
//! it. What the lines say is `factory`'s and `runs`'.

use super::chrome::{Grip, edge, hrule};
use super::rows::{Row, paint_targets};
use super::{BESIDE, MARGIN, Theme, inside, list_and_detail};
use crate::tui::app::App;
use crate::tui::spots::{List, Pane};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use std::ops::Range;

/// A list, as its pane draws it.
pub(super) struct Listing {
    /// What stands above the list and doesn't scroll with it.
    pub held: Vec<Row>,
    /// The list, which scrolls.
    pub rows: Vec<Row>,
    /// The rows of the picked line in it, to keep in view.
    pub picked: Range<usize>,
    /// What the pane ends in where the picked line alone is taller than it;
    /// none if that needs no saying.
    pub cut: Option<Row>,
}

impl Listing {
    /// `rows` with none to pick.
    pub fn unpicked(rows: Vec<Row>) -> Self {
        Self {
            held: Vec::new(),
            rows,
            picked: 0..0,
            cut: None,
        }
    }

    /// What's held, in a pane `height` tall: the picked line keeps its
    /// rows, so that the keys never act on one you can't see, and `…` says
    /// where the rest is cut.
    fn held_in(&self, height: usize, t: &Theme) -> Vec<Row> {
        let room = height.saturating_sub(self.picked.len());
        let mut held = self.held.clone();
        if held.len() > room {
            held.truncate(room.saturating_sub(1));
            held.extend((room > 0).then(|| Row::text(MARGIN, "…", t.muted)));
        }
        held
    }

    /// The rows to keep in view in `room` rows: the picked line's, with
    /// the one under a line of one row, and the heading or the line above
    /// it if that still fits.
    fn keep(&self, room: usize) -> Range<usize> {
        let Range { start, end } = self.picked;
        let end = end.max(start + 2);
        start.saturating_sub(usize::from(room > end - start))..end
    }

    /// The list from row `start` on, in `room` rows.
    fn rows_in(&self, start: usize, room: usize) -> Vec<Row> {
        let mut rows = self.rows[start..].to_vec();
        // In a single row the line itself says more than that it's cut.
        if let Some(cut) = self.cut.as_ref()
            && (2..self.picked.len()).contains(&room)
        {
            rows.truncate(room - 1);
            rows.push(cut.clone());
        }
        rows
    }

    /// Draw it in `area`, its picked line in view under what's held.
    pub fn draw(&self, frame: &mut Frame<'_>, app: &App, t: &Theme, kind: List, area: Rect) {
        let height = usize::from(area.height);
        let mut rows = self.held_in(height, t);
        let room = height.saturating_sub(rows.len());
        let start = app.spots.top(kind, self.keep(room), self.rows.len(), room);
        rows.extend(self.rows_in(start, room));
        paint_targets(frame, &app.spots, area, &rows);
        app.spots.pane(area, Pane::List);
    }
}

/// Where a list and the detail of what's picked in it go.
#[derive(Clone, Copy)]
pub(super) struct Panes {
    /// All of the page, and what's under its `head`.
    area: Rect,
    pub body: Rect,
    /// The blank rows a tall page has on top and between its parts.
    pub pad: u16,
    /// The list's width beside the detail.
    list: u16,
}

impl Panes {
    /// The page's `area` with a head `head` rows tall and the panes under
    /// it, a list `list` columns wide beside the detail.
    pub fn new(app: &App, area: Rect, head: u16, list: u16) -> (Rect, Self) {
        let pad = u16::from(super::roomy(app, area));
        let [_, head, body] = Layout::vertical([
            Constraint::Length(pad),
            Constraint::Length(if head > 0 { head + pad } else { 0 }),
            Constraint::Min(0),
        ])
        .areas(area);
        let panes = Self {
            area,
            body,
            pad,
            list,
        };
        (head, panes)
    }

    /// Whether the detail stands beside the list, not under it or in its
    /// place.
    pub fn side_by_side(&self) -> bool {
        self.area.width >= BESIDE
    }

    /// Where the list goes, the rule between, and the detail, without its
    /// margins: beside the list, or under it where the terminal is narrow,
    /// the `list` keeping the rows it has, up to half of them. On a short
    /// terminal it's a third, so a step and its cut line still fit under
    /// many runs and a taint line.
    pub fn areas(&self, list: impl Fn(u16) -> Listing) -> [Rect; 3] {
        let Self {
            area, body, pad, ..
        } = *self;
        let [list, rule, detail] = if self.side_by_side() {
            list_and_detail(area, body, pad, self.list)
        } else {
            let most = body.height / if pad > 0 { 2 } else { 3 };
            let rows = u16::try_from(list(body.width).rows.len()).unwrap_or(u16::MAX);
            Layout::vertical([
                Constraint::Length(rows.min(most)),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .areas(body)
        };
        [list, rule, inside(detail)]
    }

    /// The list and the detail, each in its place.
    pub fn draw(
        &self,
        frame: &mut Frame<'_>,
        app: &App,
        t: &Theme,
        kind: List,
        list: impl Fn(u16) -> Listing,
        detail: impl Fn(Rect) -> Vec<Row>,
    ) {
        let [list_area, rule, detail_area] = self.areas(&list);
        list(list_area.width).draw(frame, app, t, kind, list_area);
        if self.side_by_side() {
            edge(frame, t, rule, Grip::Free);
        } else {
            hrule(frame, t, rule);
        }
        draw_detail(frame, app, detail_area, &detail(detail_area));
    }
}

/// The detail alone, in `area`.
pub(super) fn draw_detail(frame: &mut Frame<'_>, app: &App, area: Rect, rows: &[Row]) {
    paint_targets(frame, &app.spots, area, rows);
    app.spots.pane(area, Pane::Text);
}
