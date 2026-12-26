//! Waiting (spec §10.4, §17.2; "Waiting" in docs/design/sidebar-screens.md):
//! everything that waits on you, the oldest first, each whole or only its
//! first row. The lit one is always whole. The others open around it, those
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
    let items = app.waiting_items();
    // Beside the places nothing is above it; else it starts right under the
    // header's rule.
    let top = u16::from(area.x > 0).min(area.height);
    let ground = Rect {
        x: area.x + (MARGIN - PAD),
        y: area.y + top,
        width: area.width.saturating_sub(PAD).min(WIDEST),
        height: area.height - top,
    };
    let selected = app.waiting_selected();
    let Some(at) = items.iter().position(|item| Some(*item) == selected) else {
        let nothing = Row::text(PAD, "Nothing waits for you.", t.muted);
        return paint(frame, ground, &[nothing]);
    };
    let drawn = |(n, item): (usize, &Item)| Drawn::new(app, t, *item, n == at, ground.width);
    let drawn: Vec<_> = items.iter().enumerate().map(drawn).collect();
    let page = Page {
        t,
        items: &items,
        drawn: &drawn,
        at,
        height: ground.height.into(),
    };
    let rows = page.rows(&page.forms());
    app.spots.pane(ground, Pane::List);
    paint_targets(frame, &app.spots, ground, &rows);
    note_links(app, t, ground, &rows);
}

/// The items and the room there is for them.
struct Page<'a> {
    t: &'a Theme,
    items: &'a [Item],
    drawn: &'a [Drawn<'a>],
    /// The lit one.
    at: usize,
    height: usize,
}

impl Page<'_> {
    /// How much of each item shows: the lit one whole, then the first rows of
    /// as many as fit, those after it first, then those whole that still do.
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
