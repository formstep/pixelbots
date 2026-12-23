//! The open channel's rows from its oldest loaded message to its newest,
//! where each message starts in them, and which of them a pane shows. A
//! place is kept by the message it's at, so rows that come above or below
//! it move nothing on screen. What a message's own rows say is the chat's.

use super::message::Block;
use super::{HANG, Theme};
use crate::tui::messages::{Older, Place, Spot};
use crate::tui::spots::Target;
use crate::tui::view::rows::Row;
use crate::tui::view::text::wrap;
use forge::text::clean;
use ratatui::layout::Rect;
use std::ops::Range;
use std::rc::Rc;

/// The rows held for what's said of older messages. Two are blank while it
/// takes one: that's room for a reason to grow up into without moving the
/// messages or losing its first row, not a gap to tidy away.
const OLDER_ROOM: usize = 3;

/// Rows one under another, in stretches: those made for this layout, and
/// those of a message's words, which are shared with what keeps them. A
/// chat has thousands of rows and a pane shows some dozens, so only the
/// rows shown are ever copied.
#[derive(Default)]
pub(super) struct Stack {
    stretches: Vec<Stretch>,
    len: usize,
}

enum Stretch {
    Made(Vec<Row>),
    Kept(Rc<[Row]>),
}

impl Stretch {
    fn rows(&self) -> &[Row] {
        match self {
            Self::Made(rows) => rows,
            Self::Kept(rows) => rows,
        }
    }
}

impl From<Vec<Row>> for Stack {
    fn from(rows: Vec<Row>) -> Self {
        let mut stack = Self::default();
        stack.extend(rows);
        stack
    }
}

impl Stack {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn push(&mut self, row: Row) {
        self.extend([row]);
    }

    pub fn extend(&mut self, rows: impl IntoIterator<Item = Row>) {
        if !matches!(self.stretches.last(), Some(Stretch::Made(_))) {
            self.stretches.push(Stretch::Made(Vec::new()));
        }
        if let Some(Stretch::Made(made)) = self.stretches.last_mut() {
            let before = made.len();
            made.extend(rows);
            self.len += made.len() - before;
        }
    }

    /// Rows that are kept elsewhere too, after these.
    pub fn share(&mut self, rows: Rc<[Row]>) {
        self.len += rows.len();
        self.stretches.push(Stretch::Kept(rows));
    }

    fn append(&mut self, other: Self) {
        for stretch in other.stretches {
            match stretch {
                Stretch::Made(rows) => self.extend(rows),
                Stretch::Kept(rows) => self.share(rows),
            }
        }
    }

    /// The rows in `range`, which must be among them.
    fn range(&self, range: Range<usize>) -> Vec<Row> {
        let mut rows = Vec::with_capacity(range.len());
        let mut start = 0;
        for stretch in &self.stretches {
            let stretch = stretch.rows();
            let end = start + stretch.len();
            if start >= range.end {
                break;
            }
            if end > range.start {
                let from = range.start.max(start) - start;
                let until = range.end.min(end) - start;
                rows.extend_from_slice(&stretch[from..until]);
            }
            start = end;
        }
        rows
    }
}

/// A message's rows among the chat's.
struct Placed {
    spot: Spot,
    start: usize,
    /// Its first row after its head, which places are kept by: its head goes
    /// once an older message of the same run is loaded above it.
    words: usize,
    /// How many; none for a notice that another says already.
    rows: usize,
}

#[derive(Default)]
pub(super) struct Flow {
    rows: Stack,
    blocks: Vec<Placed>,
    /// The first row with words about older messages.
    older_from: usize,
}

/// Where a scroll ends up.
pub(in crate::tui) struct Scrolled {
    pub place: Place,
    /// The oldest loaded message's first row is in view, or above it.
    pub at_oldest: bool,
    /// What's said of older messages showed from its first row before.
    pub read_older: bool,
}

/// A count of rows as a distance.
fn signed(rows: usize) -> isize {
    isize::try_from(rows).unwrap_or(isize::MAX)
}

impl Flow {
    /// The start of a channel whose messages before the loaded ones are
    /// `older`.
    pub fn new(older: &Older, t: &Theme, width: usize) -> Self {
        let said = match older {
            Older::None => return Self::default(),
            Older::Unloaded => "⋯ older messages · pgup".to_string(),
            Older::Loading => "⋯ loading older messages…".to_string(),
            Older::Failed(why) => {
                let why = clean(why);
                format!("⋯ older messages didn't load: {why} · pgup tries again")
            }
        };
        let said = wrap(&said, width);
        let older_from = OLDER_ROOM.saturating_sub(said.len());
        let mut rows = vec![Row::blank(); older_from];
        // A click on them goes back a little, as the wheel does.
        let back = |line| Row::text(HANG, line, t.muted).on(Target::More(-1));
        rows.extend(said.into_iter().map(back));
        Self {
            rows: rows.into(),
            blocks: Vec::new(),
            older_from,
        }
    }

    /// Rows of their own, with no message to find them by.
    pub fn of(rows: Vec<Row>) -> Self {
        Self {
            rows: rows.into(),
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn gap(&mut self) {
        self.rows.push(Row::blank());
    }

    pub fn push(&mut self, spot: Option<Spot>, block: Block) {
        if let Some(spot) = spot {
            let start = self.rows.len();
            self.blocks.push(Placed {
                spot,
                start,
                words: start + block.head,
                rows: block.rows.len(),
            });
        }
        self.rows.append(block.rows);
    }

    /// Rows that go with the message before them.
    pub fn under(&mut self, rows: impl IntoIterator<Item = Row>) {
        self.rows.extend(rows);
    }

    /// The top row of a pane `height` rows tall at the newest message.
    fn last(&self, height: usize) -> isize {
        signed(self.rows.len().saturating_sub(height))
    }

    /// The top row at `place`; negative for blank rows above the first. A
    /// place whose message is gone is the newest.
    fn top(&self, place: &Place, height: usize) -> isize {
        let last = self.last(height);
        let Place::At { spot, lines } = place else {
            return last;
        };
        let start = match spot {
            None => Some(0),
            Some(spot) => {
                let block = self.blocks.iter().find(|b| b.spot == *spot);
                block.map(|b| signed(b.words))
            }
        };
        start.map_or(last, |start| start.saturating_add(*lines).min(last))
    }

    fn drawn(&self) -> impl DoubleEndedIterator<Item = &Placed> {
        self.blocks.iter().filter(|b| b.rows > 0)
    }

    /// The place whose top row is `top`: by the message there, or by the
    /// first one when only what's above it is.
    fn place(&self, top: isize, height: usize) -> Place {
        if top >= self.last(height) {
            return Place::Newest;
        }
        self.at(top)
    }

    /// Whether there are rows below what a pane shows at `place`.
    pub fn more_below(&self, place: &Place, height: usize) -> bool {
        self.top(place, height) < self.last(height)
    }

    /// `place` by the message on top, even at the newest.
    pub fn held(&self, place: &Place, height: usize) -> Place {
        self.at(self.top(place, height))
    }

    fn at(&self, top: isize) -> Place {
        let here = self.drawn().rfind(|b| signed(b.words) <= top);
        let block = here.or_else(|| self.drawn().next());
        Place::At {
            spot: block.map(|b| b.spot.clone()),
            lines: top - block.map_or(0, |b| signed(b.words)),
        }
    }

    /// `place` scrolled `by` rows down, or up when negative. Blank rows
    /// above the first one go as they scroll out, and never come back.
    pub fn scrolled(&self, place: &Place, height: usize, by: isize) -> Scrolled {
        let from = self.top(place, height);
        let to = from
            .saturating_add(by)
            .min(self.last(height))
            .max(from.min(0));
        let first = self.drawn().next().map(|b| signed(b.start));
        Scrolled {
            place: self.place(to, height),
            at_oldest: first.is_none_or(|first| to <= first),
            read_older: from <= signed(self.older_from),
        }
    }

    /// The place with the first row of `spot`'s message on top, its head
    /// too, or the newest where what's below it doesn't fill a pane; `None`
    /// if it isn't here.
    pub fn place_at(&self, spot: &Spot, height: usize) -> Option<Place> {
        let block = self.blocks.iter().find(|b| b.spot == *spot)?;
        let start = signed(block.start);
        Some(if start >= self.last(height) {
            Place::Newest
        } else {
            Place::At {
                spot: Some(spot.clone()),
                lines: start - signed(block.words),
            }
        })
    }

    /// Whether the first row of `spot`'s message, its head if it has one, is
    /// among those a pane shows at `place`.
    pub fn starts_in_view(&self, spot: &Spot, place: &Place, height: usize) -> bool {
        let top = self.top(place, height);
        let block = self.blocks.iter().find(|b| b.spot == *spot);
        block.is_some_and(|b| (top..top + signed(height)).contains(&signed(b.start)))
    }

    /// The place with the very first row on top.
    pub fn first(&self, height: usize) -> Place {
        self.place(0, height)
    }

    /// Whether there are more rows than a pane shows.
    pub fn scrolls(&self, height: usize) -> bool {
        self.rows.len() > height
    }

    /// The place without blank rows above the first one, if `place` has
    /// any.
    pub fn without_blanks(&self, place: &Place, height: usize) -> Option<Place> {
        (self.top(place, height) < 0).then(|| self.place(0, height))
    }

    /// The rows `area` shows at `place`, and the part of it they're in.
    pub fn shown(&self, place: &Place, area: Rect) -> (Rect, Vec<Row>) {
        let height = usize::from(area.height);
        let top = self.top(place, height);
        let blank = u16::try_from(top.saturating_neg().max(0)).unwrap_or(u16::MAX);
        let blank = blank.min(area.height);
        let part = Rect {
            y: area.y + blank,
            height: area.height - blank,
            ..area
        };
        let from = usize::try_from(top).unwrap_or(0);
        let until = (from + usize::from(part.height)).min(self.rows.len());
        (part, self.rows.range(from.min(until)..until))
    }
}

#[cfg(test)]
mod tests {
    use super::{Row, Stack};
    use ratatui::style::Style;

    /// Whatever stretches the rows came in, a pane's rows are those that a
    /// single list of them would give.
    #[test]
    fn rows_are_found_across_the_stretches_they_came_in() {
        let row = |n: usize| Row::text(0, n.to_string(), Style::new());
        let said = |row: &Row| row.line.to_string();
        let mut stack = Stack::from(vec![row(0), row(1)]);
        stack.share((2..5).map(row).collect());
        stack.share(Vec::new().into());
        stack.push(row(5));
        stack.extend([row(6), row(7)]);
        stack.share([row(8)].into());
        assert_eq!(stack.len(), 9);
        for from in 0..=9 {
            for until in from..=9 {
                let found: Vec<String> = stack.range(from..until).iter().map(said).collect();
                let wanted: Vec<String> = (from..until).map(|n| n.to_string()).collect();
                assert_eq!(found, wanted, "{from}..{until}");
            }
        }
    }
}
