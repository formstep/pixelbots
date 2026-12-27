//! How the factory page and its runs lay out a list and the detail of what's
//! picked in it (spec §17.2): side by side where there's room. The list
//! scrolls so that the picked line stays in view, under what's held above
//! it. What the lines say is `factory`'s and `runs`'.

use super::chrome::{edge, hrule};
use super::rows::{Row, paint_targets};
use super::{BESIDE, MARGIN, Theme, inside, list_and_detail};
use crate::tui::app::App;
use crate::tui::spots::{List, Pane, Target};
use crate::tui::wheel;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use std::ops::Range;

/// [`Listing::spare`] of a list that says nothing else.
const SPARE: usize = 4;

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
    /// The rows of each line, where those out of view are counted in the
    /// pane's last row; none in a list that only goes back in time.
    pub lines: Vec<Range<usize>>,
    /// The fewest rows beside the picked line's that spare one for that
    /// count.
    pub spare: usize,
}

/// The words of what's picked in a list, as its line shows them. Its detail
/// leaves out those it finds there whole; of a list that isn't shown there
/// are none.
#[derive(Default)]
pub(super) struct Shown(String);

impl Shown {
    /// Whether the line has all of `words`, with nothing cut off, and not
    /// as a part of another word.
    pub fn says(&self, words: &str) -> bool {
        self.0.match_indices(words).any(|(at, _)| {
            let before = self.0[..at].chars().next_back();
            let after = self.0[at + words.len()..].chars().next();
            let ends = |c: Option<char>| c.is_none_or(char::is_whitespace);
            ends(before) && ends(after)
        })
    }

    /// Whether there's no such line on the screen.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Listing {
    /// `rows` with none to pick.
    pub fn unpicked(rows: Vec<Row>) -> Self {
        Self {
            held: Vec::new(),
            rows,
            picked: 0..0,
            cut: None,
            lines: Vec::new(),
            spare: SPARE,
        }
    }

    /// What the picked line says in a pane `height` tall.
    pub fn shown(&self, height: u16) -> Shown {
        let rows = self.rows.get(self.picked.clone()).unwrap_or_default();
        let rows = rows.iter().take(usize::from(height));
        let words: Vec<String> = rows.map(|row| row.line.to_string()).collect();
        Shown(words.join("\n"))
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
    /// it if that still fits. What stands under the last line comes with it
    /// if it all fits, since nothing counts it.
    fn keep(&self, room: usize) -> Range<usize> {
        let Range { start, end } = self.picked;
        let last = self.lines.last().is_some_and(|line| line.end == end);
        let to_the_end = last && self.rows.len() - start <= room;
        let end = if to_the_end { self.rows.len() } else { end };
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

    /// `↑ 2 more · ↓ 3 more`: the lines not whole in the rows `shown`, if
    /// there are any. A click on it goes on to them.
    fn rest(&self, shown: Range<usize>, t: &Theme) -> Option<Row> {
        // Several can stand in one row, which then says how many.
        let above = self.lines.iter().filter(|line| line.start < shown.start);
        let below = self.lines.iter().filter(|line| line.end > shown.end);
        let counts = [("↑", above.count()), ("↓", below.count())];
        let said = counts.iter().filter(|(_, n)| *n > 0);
        let said: Vec<String> = said.map(|(way, n)| format!("{way} {n} more")).collect();
        let page = wheel::page(shown.len());
        let page = if counts[1].1 > 0 { page } else { -page };
        let row = Row::text(MARGIN, said.join(" · "), t.muted).on(Target::More(page));
        (!said.is_empty()).then_some(row)
    }

    /// Whether what's out of view is counted in a pane with `room` rows for
    /// the list. The picked line's own rows go first.
    pub fn counts(&self, room: usize) -> bool {
        let spare = room.saturating_sub(self.picked.len());
        !self.lines.is_empty() && self.rows.len() > room && spare >= self.spare
    }

    /// Draw it in `area`, its picked line in view under what's held.
    pub fn draw(&self, frame: &mut Frame<'_>, app: &App, t: &Theme, kind: List, area: Rect) {
        let height = usize::from(area.height);
        let mut rows = self.held_in(height, t);
        let room = height.saturating_sub(rows.len());
        let listed = room - usize::from(self.counts(room));
        let start = app
            .spots
            .top(kind, self.keep(listed), self.rows.len(), listed);
        let rest = self.rest(start..start + listed, t);
        let rest = rest.filter(|_| listed < room);
        // With no line to count, the list has that row too.
        let room = room - usize::from(rest.is_some());
        rows.extend(self.rows_in(start, room).into_iter().take(room));
        rows.extend(rest);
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
        let pad = u16::from(super::airy(app, area));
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

    /// Where the detail beside or under `list` goes, and what the picked line
    /// shows.
    pub fn detail(&self, list: impl Fn(u16) -> Listing) -> (Rect, Shown) {
        let [beside, _, detail] = self.areas(&list);
        (detail, list(beside.width).shown(beside.height))
    }

    /// The list and the detail, each in its place. The detail is given what
    /// the picked line shows.
    pub fn draw(
        &self,
        frame: &mut Frame<'_>,
        app: &App,
        t: &Theme,
        kind: List,
        list: impl Fn(u16) -> Listing,
        detail: impl Fn(Rect, &Shown) -> Vec<Row>,
    ) {
        let [list_area, rule, detail_area] = self.areas(&list);
        let list = list(list_area.width);
        list.draw(frame, app, t, kind, list_area);
        if self.side_by_side() {
            edge(frame, rule);
        } else {
            hrule(frame, t, rule);
        }
        let rows = detail(detail_area, &list.shown(list_area.height));
        draw_detail(frame, app, detail_area, &rows);
    }
}

/// The detail alone, in `area`.
pub(super) fn draw_detail(frame: &mut Frame<'_>, app: &App, area: Rect, rows: &[Row]) {
    paint_targets(frame, &app.spots, area, rows);
    app.spots.pane(area, Pane::Text);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three lines, a blank row and a heading before the last, and two rows
    /// under it that are no line's.
    fn list() -> Listing {
        Listing {
            lines: vec![0..2, 2..3, 5..6],
            ..Listing::unpicked(vec![Row::blank(); 8])
        }
    }

    #[test]
    fn a_line_thats_whole_isnt_counted_whatever_stands_under_it() {
        let says = |shown| {
            let row = list().rest(shown, &Theme::plain());
            row.map(|row| row.line.to_string().trim().to_string())
        };
        for (shown, count) in [
            (0..1, "↓ 3 more"),
            (0..2, "↓ 2 more"),
            (0..3, "↓ 1 more"),
            (0..5, "↓ 1 more"),
            (1..3, "↑ 1 more · ↓ 1 more"),
        ] {
            assert_eq!(says(shown).as_deref(), Some(count));
        }
        assert_eq!(says(0..6), None);
    }

    #[test]
    fn what_stands_under_the_last_line_comes_into_view_with_it() {
        let picked = |picked| Listing { picked, ..list() };
        assert_eq!(picked(5..6).keep(4), 4..8);
        assert_eq!(picked(5..6).keep(2), 5..7, "it doesn't all fit");
        assert_eq!(picked(2..3).keep(6), 1..4, "not the last");
    }

    /// A name that's a part of another word isn't said by it.
    #[test]
    fn a_line_says_whole_words_only() {
        let line = Shown("run #6  release-man…  ✓ completed\nfrom #web · qa-team · 2 notes".into());
        for said in ["run #6", "✓ completed", "from #web", "qa-team", "2 notes"] {
            assert!(line.says(said), "{said}");
        }
        for not in [
            "release-man",
            "release-manager",
            "qa",
            "team",
            "2 note",
            "all",
        ] {
            assert!(!line.says(not), "{not}");
        }
        assert!(!Shown::default().says("qa"));
    }
}
