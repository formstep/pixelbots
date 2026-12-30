//! What's picked on the factory page, or what a project is about, in the rows
//! there are for it: from its top, with what last happened in view under
//! that, and then as far on as you've read. Which row that is, the page
//! keeps; how far it goes is laid out here.

use super::Theme;
use super::rows::Row;
use super::text::tail_cut;
use crate::tui::spots::Target;
use crate::tui::wheel;
use std::ops::Range;

/// All there is to say of what's picked.
pub(super) struct Whole {
    /// What it is.
    top: Vec<Row>,
    /// What last happened to it or what it did last, the newest first, under
    /// a heading.
    recent: Vec<Row>,
    /// The blank columns before a row that says how much is cut.
    edge: u16,
}

impl Whole {
    pub fn new(top: Vec<Row>, recent: Vec<Row>) -> Self {
        Self {
            top,
            recent,
            edge: 0,
        }
    }

    /// It with what says how much is cut `edge` columns in, where its words
    /// start.
    #[must_use]
    pub fn set_in(self, edge: u16) -> Self {
        Self { edge, ..self }
    }

    /// Which of its rows show in `height` of them, read on to row `from`.
    pub fn reading(&self, height: usize, from: usize) -> Reading {
        let (top, recent) = self.start(height);
        let on = if top == self.top.len() { recent } else { 0 };
        Reading {
            start: top + on,
            ..Reading::of(self.len(), height, from)
        }
    }

    fn len(&self) -> usize {
        self.top.len() + self.recent.len()
    }

    /// How many rows of its two parts show before it's read on. Where they
    /// don't all fit, a row says so under the part that's cut: under what
    /// last happened, unless that would leave it without its heading and the
    /// newest. Then the top is cut, as long as a row of it stays.
    fn start(&self, height: usize) -> (usize, usize) {
        const LEAST: usize = 3;
        let (top, recent) = (self.top.len(), self.recent.len());
        if self.len() <= height {
            return (top, recent);
        }
        let room = height.saturating_sub(1);
        let least = recent.min(LEAST);
        if least > 0 && top + least <= room {
            return (top, room - top);
        }
        let least = if room > least { least } else { 0 };
        (top.min(room - least), least)
    }

    /// It in `height` rows `width` columns wide, read on to row `from`. A row
    /// says how much is cut, and goes on to it when it's clicked.
    pub fn rows(self, from: usize, (width, height): (usize, usize), t: &Theme) -> Vec<Row> {
        let reading = self.reading(height, from);
        let page = wheel::page(reading.page());
        let cut = |words: String, by: isize| {
            let room = width.saturating_sub(self.edge.into());
            Row::text(self.edge, tail_cut(&words, room), t.muted).on(Target::More(by))
        };
        let below = |more: usize| {
            let row = cut(format!("… {more} more lines · pgdn"), page);
            (more > 0).then_some(row)
        };
        let mut rows = Vec::new();
        if reading.from > 0 {
            let to = reading.to();
            let more = self.len() - to;
            rows.push(cut(format!("… {} lines above · pgup", reading.from), -page));
            let whole = self.top.into_iter().chain(self.recent);
            rows.extend(whole.take(to).skip(reading.from));
            rows.extend(below(more));
        } else {
            let (top, recent) = self.start(height);
            let mut more = below(self.len() - top - recent);
            let is_cut = top < self.top.len();
            rows.extend(self.top.into_iter().take(top));
            rows.extend(more.take_if(|_| is_cut));
            rows.extend(self.recent.into_iter().take(recent));
            rows.extend(more);
        }
        rows.truncate(height);
        rows
    }
}

/// Which rows of what's picked show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// The rows it has, and those there are for it.
    len: usize,
    height: usize,
    /// How many of its rows show one after the other at its start.
    start: usize,
    /// The first row shown.
    from: usize,
}

impl Reading {
    /// Of `len` rows of one part in `height`, read on to row `from`.
    pub fn of(len: usize, height: usize, from: usize) -> Self {
        let start = if len <= height {
            len
        } else {
            height.saturating_sub(1)
        };
        let reading = Self {
            len,
            height,
            start,
            from: 0,
        };
        Self {
            from: from.min(reading.last()),
            ..reading
        }
    }

    /// The rows that show, of what has only one part.
    pub fn shown(self) -> Range<usize> {
        if self.from == 0 {
            0..self.start
        } else {
            self.from..self.to()
        }
    }

    /// Whether its last row shows, of what has only one part.
    pub fn at_end(self) -> bool {
        self.shown().end >= self.len
    }

    /// Whether all of it shows.
    pub fn fits(self) -> bool {
        self.len <= self.height
    }

    /// Whether row `row` shows, of what has no part under the part that's
    /// cut.
    pub fn shows(self, row: usize) -> bool {
        if self.from == 0 {
            row < self.start
        } else {
            (self.from..self.to()).contains(&row)
        }
    }

    /// The first row shown when the last one is at the bottom, under the row
    /// that says there's more above.
    fn last(self) -> usize {
        if self.fits() {
            return 0;
        }
        self.len - self.height.saturating_sub(1).clamp(1, self.len)
    }

    /// The row after the last one shown, once it's read on.
    fn to(self) -> usize {
        // The rows that say how much is above and below take one each.
        let rows = if self.from == self.last() {
            self.height.saturating_sub(1)
        } else {
            self.height.saturating_sub(2)
        };
        (self.from + rows.max(1)).min(self.len)
    }

    /// The rows a page goes on by: one stays in view.
    pub fn page(self) -> usize {
        let shown = if self.from == 0 {
            self.start
        } else {
            self.height.saturating_sub(2)
        };
        shown.saturating_sub(1).max(1)
    }

    /// The first row shown a page on.
    pub fn next_page(self) -> usize {
        self.at(self.from + self.page())
    }

    /// The first row shown a page back.
    pub fn page_back(self) -> usize {
        let page = self.height.saturating_sub(3).max(1);
        self.at(self.from.saturating_sub(page))
    }

    /// The first row shown `by` rows on, or back when it's less than 0.
    pub fn moved(self, by: isize) -> usize {
        self.at(self.from.saturating_add_signed(by))
    }

    /// Row `at`, or the last there is to go to. The first row alone isn't
    /// cut: the row that says so would take its place.
    fn at(self, at: usize) -> usize {
        if at == 1 && self.from > 1 {
            return 0;
        }
        at.min(self.last())
    }
}

#[cfg(test)]
mod tests;
