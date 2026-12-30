//! The open chat's rows from its oldest loaded message to its newest,
//! where each message starts in them, and which of them a pane shows. A
//! place is kept by the message it's at, so rows that come above or below
//! it move nothing on screen. What a message's own rows say is the chat's.

use super::message::Block;
use super::{HANG, Theme};
use crate::tui::folds::Line;
use crate::tui::messages::{Older, Place, Spot};
use crate::tui::spots::Target;
use crate::tui::view::rows::Row;
use crate::tui::view::text::wrap;
use crate::tui::yours::Above;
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
    yours: bool,
}

/// Where rows that don't fill their pane stand in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Short {
    #[default]
    AtTheTop,
    /// Over the prompt, the blank rows above them.
    AtTheEnd,
}

#[derive(Default)]
pub(super) struct Flow {
    short: Short,
    rows: Stack,
    blocks: Vec<Placed>,
    /// The lines that count what a run did, each with its row.
    steps: Vec<(Line, usize)>,
    /// The first of the rows held for older messages, the first with words
    /// about them, and the one after the last; all 0 where none are held.
    older_at: usize,
    older_from: usize,
    older_until: usize,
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
    /// Where the messages before the loaded ones would stand: what's said
    /// of them, as they're `older`.
    pub fn older(&mut self, older: &Older, t: &Theme, width: usize) {
        let said = match older {
            Older::None => return,
            Older::Unloaded => "⋯ older messages · pgup".to_string(),
            Older::Loading => "⋯ loading older messages…".to_string(),
            Older::Failed(why) => {
                let why = clean(why);
                format!("⋯ older messages didn't load: {why} · pgup tries again")
            }
        };
        let said = wrap(&said, width);
        let blank = OLDER_ROOM.saturating_sub(said.len());
        self.older_at = self.rows.len();
        self.older_from = self.older_at + blank;
        self.rows.extend(vec![Row::blank(); blank]);
        // A click on them goes back a little, as the wheel does.
        let back = |line| Row::text(HANG, line, t.muted).on(Target::More(-1));
        self.rows.extend(said.into_iter().map(back));
        self.older_until = self.rows.len();
    }

    /// Whether a pane at `place` shows a row with words about older
    /// messages.
    pub fn older_in_view(&self, place: &Place, height: usize) -> bool {
        let top = self.top(place, height);
        let end = top.saturating_add(signed(height));
        signed(self.older_from) < end && top < signed(self.older_until)
    }

    /// Rows of their own, with no message to find them by.
    pub fn of(rows: Vec<Row>) -> Self {
        Self {
            rows: rows.into(),
            ..Self::default()
        }
    }

    /// The same rows, which end at the prompt also where they're few.
    pub fn at_the_end(self) -> Self {
        Self {
            short: Short::AtTheEnd,
            ..self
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
                yours: block.yours,
            });
        }
        self.rows.append(block.rows);
    }

    /// Rows that go with the message before them.
    pub fn under(&mut self, rows: impl IntoIterator<Item = Row>) {
        self.rows.extend(rows);
    }

    /// The `line` that counts what a run did, which `row` says: a click on
    /// it opens the run, but for one on a file it names.
    pub fn count(&mut self, line: Line, row: Row) {
        self.steps.push((line.clone(), self.rows.len()));
        self.rows.push(row.on_the_rest(Target::Steps(line)));
    }

    /// The `line` with its row, or the last one of its run: a run that has
    /// ended has one where it had several.
    fn steps(&self, line: &Line) -> Option<&(Line, usize)> {
        let same = self.steps.iter().find(|(here, _)| here == line);
        same.or_else(|| self.steps.iter().rfind(|(here, _)| here.run == line.run))
    }

    /// The row of a pane at `place` that `line` is on, from its top.
    pub fn row_of_steps(&self, line: &Line, place: &Place, height: usize) -> Option<isize> {
        let (_, row) = self.steps(line)?;
        Some(signed(*row) - self.top(place, height))
    }

    /// The place with `line` on `row` of a pane. Where what's under it ends
    /// above the pane's last row, it's held by the line itself.
    pub fn place_with_steps(&self, line: &Line, row: isize, height: usize) -> Option<Place> {
        let (line, at) = self.steps(line)?;
        let top = signed(*at) - row;
        if top <= self.last(height) {
            return Some(self.place(top, height));
        }
        Some(Place::At {
            spot: Some(Spot::Steps(Box::new(line.clone()))),
            lines: -row,
        })
    }

    /// The top row of a pane `height` rows tall at the newest message;
    /// negative for the blank rows above those that end at the prompt.
    fn last(&self, height: usize) -> isize {
        let last = signed(self.rows.len()) - signed(height);
        match self.short {
            Short::AtTheTop => last.max(0),
            Short::AtTheEnd => last,
        }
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
            Some(Spot::Steps(line)) => {
                let at = self.steps(line).map(|(_, row)| signed(*row));
                return at.map_or(last, |at| at.saturating_add(*lines));
            }
            Some(spot) => {
                let block = self.blocks.iter().find(|b| b.spot == *spot);
                block.map(|b| signed(b.words))
            }
        };
        start.map_or(last, |start| start.saturating_add(*lines).min(last))
    }

    /// The messages that have rows, without what a card asks for.
    fn drawn(&self) -> impl DoubleEndedIterator<Item = &Placed> {
        let blocks = self.blocks.iter().filter(|b| b.rows > 0);
        blocks.filter(|b| b.spot != Spot::Text)
    }

    /// The place whose top row is `top`: by the message there, or by the
    /// first one when only what's above it is.
    fn place(&self, top: isize, height: usize) -> Place {
        if top >= self.last(height) {
            return Place::Newest;
        }
        self.at(top, height)
    }

    /// Whether there are rows below what a pane shows at `place`.
    pub fn more_below(&self, place: &Place, height: usize) -> bool {
        let end = self.top(place, height).saturating_add(signed(height));
        end < signed(self.rows.len())
    }

    /// `place` by the message on top, even at the newest.
    pub fn held(&self, place: &Place, height: usize) -> Place {
        let top = self.top(place, height);
        if top > self.last(height) {
            return place.clone();
        }
        self.at(top, height)
    }

    fn at(&self, top: isize, height: usize) -> Place {
        let here = self.drawn().rfind(|b| signed(b.words) <= top);
        let block = here
            .or_else(|| self.text_read_at(top, height))
            .or_else(|| self.drawn().next());
        Place::At {
            spot: block.map(|b| b.spot.clone()),
            lines: top - block.map_or(0, |b| signed(b.words)),
        }
    }

    /// What the card asks for, if a pane whose top row is `top` is read by
    /// it: it's there from its first row, or no message is. Otherwise the
    /// messages hold the pane, so that older ones that come in between move
    /// none of them.
    fn text_read_at(&self, top: isize, height: usize) -> Option<&Placed> {
        let text = self.blocks.iter().find(|b| b.spot == Spot::Text)?;
        let end = top.saturating_add(signed(height));
        let message = self.drawn().next().is_some_and(|b| signed(b.start) < end);
        (top <= signed(text.start) || !message).then_some(text)
    }

    /// Whether the first row of `spot`'s message is above those a pane shows
    /// at `place`.
    pub fn starts_above(&self, spot: &Spot, place: &Place, height: usize) -> bool {
        let block = self.blocks.iter().find(|b| b.spot == *spot);
        block.is_some_and(|b| signed(b.start) < self.top(place, height))
    }

    /// `place` scrolled `by` rows down, or up when negative. Blank rows
    /// above the first one go as they scroll out, and those under the last
    /// one at once; neither comes back.
    pub fn scrolled(&self, place: &Place, height: usize, by: isize) -> Scrolled {
        let from = self.top(place, height).min(self.last(height));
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
        Some(self.on_top(block, height))
    }

    fn on_top(&self, block: &Placed, height: usize) -> Place {
        let start = signed(block.start);
        if start >= self.last(height) {
            Place::Newest
        } else {
            Place::At {
                spot: Some(block.spot.clone()),
                lines: start - signed(block.words),
            }
        }
    }

    /// Your messages, and what the card asks for if you wrote it.
    fn yours(&self) -> impl DoubleEndedIterator<Item = &Placed> {
        self.blocks.iter().filter(|b| b.yours)
    }

    /// What there is of yours above the top row of a pane at `place`, with
    /// `older` messages not loaded. They'd stand between what the card asks
    /// for and the oldest one here, and so are above only from there on.
    pub fn above_of_yours(&self, place: &Place, height: usize, older: &Older) -> Above {
        let top = self.top(place, height);
        let nearest = self.yours().rfind(|b| signed(b.start) < top);
        if let Some(message) = nearest.filter(|b| b.spot != Spot::Text) {
            return Above::Message(self.on_top(message, height));
        }
        if *older != Older::None && (self.older_at == 0 || top >= signed(self.older_at)) {
            return Above::Older;
        }
        nearest.map_or(Above::Nothing, |text| {
            Above::Text(self.on_top(text, height))
        })
    }

    /// The place with your next message below the top row of a pane at
    /// `place` on top, or the newest where there's none.
    pub fn next_of_yours(&self, place: &Place, height: usize) -> Place {
        let top = self.top(place, height);
        let next = self.yours().find(|b| signed(b.start) > top);
        next.map_or(Place::Newest, |next| self.on_top(next, height))
    }

    /// Whether one of yours has its first row among those a pane shows at
    /// `place`.
    pub fn yours_starts_in_view(&self, place: &Place, height: usize) -> bool {
        let top = self.top(place, height);
        let shown = top..top + signed(height);
        self.yours().any(|b| shown.contains(&signed(b.start)))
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

    /// The place with the rows held for older messages on top.
    pub fn at_older(&self, height: usize) -> Place {
        self.place(signed(self.older_at), height)
    }

    /// Whether there are more rows than a pane shows.
    pub fn scrolls(&self, height: usize) -> bool {
        self.rows.len() > height
    }

    /// The place without the blank rows that kept a message or a line on
    /// its row, above the first one or under the last, if `place` has any.
    pub fn without_blanks(&self, place: &Place, height: usize) -> Option<Place> {
        let top = self.top(place, height);
        let last = self.last(height);
        let filled = top.clamp(last.min(0), last);
        (top != filled).then(|| self.place(filled, height))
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
