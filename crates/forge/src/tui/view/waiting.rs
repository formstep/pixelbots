//! Waiting (spec §10.4, §17.2; "Waiting" in docs/design/sidebar-screens.md):
//! everything that waits on you, the oldest first, each whole or only its
//! first row. The lit one is whole, or in its place what the wheel opened
//! since your last key. The others open around it, those
//! after it first, as far as the page has room, and what has none even for
//! its first row is counted. What one looks like is `item`'s.

mod go_on;
mod item;
mod quoted;

use super::ask::WIDEST;
use super::links::note_links;
use super::rows::{Row, paint, paint_targets};
use super::{MARGIN, Theme};
use crate::tui::app::App;
use crate::tui::spots::{Listed, Pane};
use crate::tui::waiting::Item;
use item::Drawn;
use ratatui::Frame;
use ratatui::layout::Rect;

/// Blank columns before the page's text, an ask's too, and after it: the
/// lit one's ground starts at the first of them.
const PAD: u16 = 2;
/// How much further in the rows under an ask's first one start.
const SET_IN: u16 = 4;

/// How much of an item shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// Nothing: it's counted.
    Out,
    /// Its first row alone.
    Head,
    Whole,
}

pub(super) fn waiting(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let ground = ground(area);
    let Some(page) = Page::of(app, t, ground) else {
        let nothing = Row::text(PAD, "Nothing waits for you.", t.muted);
        return paint(frame, ground, &[nothing]);
    };
    let rows = page.rows(&page.forms());
    app.spots.pane(ground, Pane::List);
    paint_targets(frame, &app.spots, ground, &rows);
    note_links(app, t, ground, &rows);
}

/// Whether the lit item is whole in the page's `area`.
pub(super) fn lit_is_whole(app: &App, area: Rect) -> bool {
    let t = Theme::plain();
    let lit = app.waiting_selected();
    Page::of(app, &t, ground(area)).is_some_and(|page| {
        let at = page.items.iter().position(|item| Some(*item) == lit);
        at.is_some_and(|at| page.forms()[at] == Form::Whole)
    })
}

/// The next item after the one the page in `area` is laid out around, or
/// before it, that isn't whole there.
pub(super) fn next_folded(app: &App, area: Rect, down: bool) -> Option<Item> {
    let t = Theme::plain();
    let page = Page::of(app, &t, ground(area))?;
    let forms = page.forms();
    let folded = |n: &usize| forms[*n] != Form::Whole;
    let next = if down {
        (page.at + 1..forms.len()).find(folded)
    } else {
        (0..page.at).rev().find(folded)
    };
    next.map(|n| page.items[n])
}

/// Where the items stand in the page's `area`.
fn ground(area: Rect) -> Rect {
    // Beside the places nothing is above it; else it starts right under the
    // header's rule.
    let top = u16::from(area.x > 0).min(area.height);
    Rect {
        x: area.x + (MARGIN - PAD),
        y: area.y + top,
        width: area.width.saturating_sub(PAD).min(WIDEST),
        height: area.height - top,
    }
}

/// The items and the room there is for them.
struct Page<'a> {
    t: &'a Theme,
    items: Vec<Item>,
    drawn: Vec<Drawn<'a>>,
    /// The one that's whole before any other: the lit one, or what the wheel
    /// opened.
    at: usize,
    height: usize,
}

impl<'a> Page<'a> {
    /// The page on this `ground`; none while nothing waits.
    fn of(app: &'a App, t: &'a Theme, ground: Rect) -> Option<Self> {
        let items = app.waiting_items();
        let (lit, opened) = (app.waiting_selected(), app.waiting_opened());
        let at = items.iter().position(|item| Some(*item) == opened)?;
        let drawn = |item: &Item| Drawn::new(app, t, *item, Some(*item) == lit, ground.width);
        Some(Self {
            t,
            drawn: items.iter().map(drawn).collect(),
            items,
            at,
            height: ground.height.into(),
        })
    }

    /// How much of each item shows: the one at `at` whole, then the first rows
    /// of as many as fit, those after it first, then those whole that still
    /// do.
    fn forms(&self) -> Vec<Form> {
        let mut forms = vec![Form::Out; self.items.len()];
        forms[self.at] = Form::Whole;
        let after = self.at + 1..self.items.len();
        let before = (0..self.at).rev();
        let fits = |forms: &[Form]| self.rows(forms).len() <= self.height;
        let mut show = |n: usize, form: Form| {
            let was = std::mem::replace(&mut forms[n], form);
            let fit = fits(&forms);
            if !fit {
                forms[n] = was;
            }
            fit
        };
        // What shows is in one piece, so the first that doesn't fit ends it.
        let mut shown = Vec::new();
        shown.extend(after.take_while(|n| show(*n, Form::Head)));
        shown.extend(before.take_while(|n| show(*n, Form::Head)));
        for n in shown {
            show(n, Form::Whole);
        }
        forms
    }

    /// The page with that much of each: one blank row between two of them
    /// if either is whole, and a count of those that are out at each end.
    fn rows(&self, forms: &[Form]) -> Vec<Row> {
        let shows = |form: &Form| *form != Form::Out;
        let from = forms.iter().position(shows).unwrap_or(0);
        let to = forms.iter().rposition(shows).map_or(from, |last| last + 1);
        let mut rows = Vec::new();
        if let Some(next) = from.checked_sub(1) {
            rows.push(self.counted(format!("↑ {from} more"), next));
        }
        for n in from..to {
            let apart = n > from && forms[n - 1..=n].contains(&Form::Whole);
            rows.extend(apart.then(Row::blank));
            match forms[n] {
                Form::Out => {}
                Form::Head => rows.push(self.drawn[n].head()),
                Form::Whole => rows.extend(self.drawn[n].whole(self.most())),
            }
        }
        let left = forms.len() - to;
        if left > 0 {
            rows.push(self.counted(format!("↓ {left} more"), to));
        }
        rows
    }

    /// The most rows one item takes: all but what counts the others.
    fn most(&self) -> usize {
        let counts = usize::from(self.at > 0) + usize::from(self.at + 1 < self.items.len());
        self.height.saturating_sub(counts)
    }

    /// How many are out at an end; a click goes on to the `next` of them.
    fn counted(&self, says: String, next: usize) -> Row {
        let row = Row::text(SET_IN + PAD, says, self.t.muted);
        row.on(Listed::Item(self.items[next]))
    }
}

#[cfg(test)]
mod tests;
