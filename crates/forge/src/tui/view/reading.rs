//! What's picked on the factory page in the rows there are for it: from its
//! top, with what last happened in view under that, and then as far on as
//! you've read. Which row that is, the page keeps; how far it goes is laid
//! out here.

use super::Theme;
use super::rows::Row;
use super::text::tail_cut;
use crate::tui::spots::Target;
use crate::tui::wheel;

/// All there is to say of what's picked.
pub(super) struct Whole {
    /// What it is.
    top: Vec<Row>,
    /// What last happened to it or what it did last, the newest first, under
    /// a heading.
    recent: Vec<Row>,
}

impl Whole {
    pub fn new(top: Vec<Row>, recent: Vec<Row>) -> Self {
        Self { top, recent }
    }

    /// Which of its rows show in `height` of them, read on to row `from`.
    pub fn reading(&self, height: usize, from: usize) -> Reading {
        let (top_room, recent_room) = self.rooms(height);
        let start = if self.top.len() > top_room {
            top_room.saturating_sub(1)
        } else {
            self.top.len() + recent_room
        };
        let reading = Reading {
            len: self.top.len() + self.recent.len(),
            height,
            start,
            from: 0,
        };
        Reading {
            from: from.min(reading.last()),
            ..reading
        }
    }

    /// The rows its two parts get at its start: what last happened gets what
    /// the top leaves, and at least its heading and the newest where the top
    /// keeps two rows over them.
    fn rooms(&self, height: usize) -> (usize, usize) {
        const LEAST: usize = 3;
        let left = height.saturating_sub(self.top.len());
        let least = if height >= LEAST + 2 { LEAST } else { 0 };
        let recent = self.recent.len().min(left.max(least));
        (height.saturating_sub(recent), recent)
    }

    /// It in `height` rows `width` columns wide, read on to row `from`. A row
    /// says how much is cut, and goes on to it when it's clicked.
    pub fn rows(self, from: usize, (width, height): (usize, usize), t: &Theme) -> Vec<Row> {
        let reading = self.reading(height, from);
        let page = wheel::page(reading.page());
        let cut = |words: String, by: isize| {
            Row::text(0, tail_cut(&words, width), t.muted).on(Target::More(by))
        };
        let below = |rows: usize| cut(format!("… {rows} more lines · pgdn"), page);
        if reading.from > 0 {
            let whole: Vec<Row> = self.top.into_iter().chain(self.recent).collect();
            let shown = reading.from..reading.to();
            let more = whole.len() - shown.end;
            let above = format!("… {} lines above · pgup", reading.from);
            let mut rows = vec![cut(above, -page)];
            rows.extend(whole.into_iter().take(shown.end).skip(shown.start));
            rows.extend((more > 0).then(|| below(more)));
            rows.truncate(height);
            return rows;
        }
        let (top_room, recent_room) = self.rooms(height);
        let mut rows = self.top;
        if rows.len() > top_room {
            let more = rows.len() - reading.start;
            rows.truncate(reading.start);
            rows.extend((top_room > 0).then(|| below(more)));
        }
        rows.extend(self.recent.into_iter().take(recent_room));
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
    /// Whether all of it shows.
    pub fn fits(self) -> bool {
        self.len <= self.height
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
    fn page(self) -> usize {
        let shown = if self.from == 0 {
            self.start
        } else {
            self.height.saturating_sub(2)
        };
        shown.saturating_sub(1).max(1)
    }

    /// The first row shown a page on (`down`) or back.
    pub fn paged(self, down: bool) -> usize {
        if down {
            return self.at(self.from + self.page());
        }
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
