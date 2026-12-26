//! Where the parts of the screen stand as they were last drawn, for the
//! mouse (spec §17.3): the views note them as they draw, so what's under
//! the pointer is what you see there, and nothing is laid out twice. Also
//! where each list was scrolled to, so that it stays still while what you
//! pick in it is in view.

use super::app::Part;
use super::dialog::form::Line as FormLine;
use super::factory;
use super::folds;
use super::project::At;
use super::settings::lines::Line;
use super::tabs::Tab;
use super::waiting::Item;
use ratatui::layout::{Position, Rect};
use std::cell::{Cell, Ref, RefCell};
use std::ops::Range;

/// What a click on a part of the screen goes to. It names the thing and
/// not a row, so one that has moved since it was drawn is still the one
/// you clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A tab of the header.
    Tab(Tab),
    /// What waits on you: the count in the header.
    Waiting,
    /// The chat of the bot whose memory is shown, from its page tabs.
    BotChat(String),
    /// A card named somewhere, by its number: it opens.
    Link(u64),
    /// A project's file named in a chat, by its number: it opens.
    WrittenFile(u64),
    /// The run a card started, by its number, on the factory page.
    Run(u64),
    /// The line that counts what a run did.
    Steps(folds::Line),
    /// The chat's newest message, from above it.
    Newest,
    /// Your message before what's on screen.
    Previous,
    /// What the card asks for, from below it on its page.
    Text,
    /// What's out of view here: the wheel turned this many notches brings
    /// it in.
    More(isize),
    /// A line of the list of what you could write, by what it writes.
    Offer(String),
    /// What you write: where its text stands and the first of its rows
    /// shown.
    Composer {
        text: Rect,
        first: usize,
    },
    Listed(Listed),
    /// A line of the form that's open over the page.
    Form(FormLine),
    /// Nothing: what's drawn there covers what's under it.
    Covered,
}

/// What a screen's own list holds, where the keys can be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listed {
    /// The factory page's list, or a page that list opens.
    Part(Part),
    /// A line of the factory page's list.
    Factory(factory::Item),
    Item(Item),
    /// A row over a project's cards.
    Row(At),
    /// A column of a project's cards, from the left.
    Column(usize),
    Card(u64),
    /// A document on the Knowledge screen, by its id.
    Document(u64),
    /// A file of the open project, by its number.
    ProjectFile(u64),
    Run(u64),
    /// An event in the log, by its sequence number.
    Event(i64),
    Memory(i64),
    /// A project of the page of them all, by its name.
    Overview(String),
    Setting(Line),
}

impl From<Listed> for Target {
    fn from(listed: Listed) -> Self {
        Self::Listed(listed)
    }
}

/// A part of a screen the wheel turns on its own, and text dragged over
/// stays in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// A screen's list, where it stands beside or above [`Pane::Text`].
    List,
    /// What the list's selected line is, in full.
    Text,
    /// A column of the board, from the left.
    Column(usize),
    /// The list of what you could write, over the screen.
    Completions,
    /// What you write, at the foot of the screen.
    Prompt,
}

/// A list longer than its place on the screen can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// The cards of a column of the board, from the left.
    Cards(usize),
    /// The rows of the field with this number of the open form, or of what it
    /// offers.
    Choices(usize),
    Factory,
    /// The lines of the form open over the page.
    Form,
    Knowledge,
    Log,
    Memories,
    /// The projects of the page of them all.
    Overview,
    /// The files of the open project.
    ProjectFiles,
    Runs,
    Waiting,
}

/// How a row of words came of the one above it, too long for its width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Broken {
    /// In a word or a line of code: nothing is between the two.
    Word,
    /// At a space, which neither row has.
    Space,
}

/// The columns of row `y` that are words: no mark at its side is in them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    y: u16,
    pub columns: Range<u16>,
    pub broken: Option<Broken>,
}

/// The parts of the screen, the last one drawn on top.
#[derive(Debug, Default)]
pub struct Spots {
    clicks: RefCell<Vec<(Rect, Target)>>,
    panes: RefCell<Vec<(Rect, Pane)>>,
    texts: RefCell<Vec<Text>>,
    /// The bots of which the screen says what they do, by id.
    bots: RefCell<Vec<String>>,
    /// Whether the chat's line that counts those reading for your `@all` is
    /// in view.
    readers: Cell<bool>,
    /// Whether the row of a limit of yours that's reached is in view.
    limit_reached: Cell<bool>,
    /// The first row each list showed.
    tops: RefCell<Vec<(List, usize)>>,
}

impl Spots {
    /// Forget where the parts were: the screen is being drawn again.
    pub fn clear(&self) {
        self.clicks.borrow_mut().clear();
        self.panes.borrow_mut().clear();
        self.texts.borrow_mut().clear();
        self.bots.borrow_mut().clear();
        self.readers.set(false);
        self.limit_reached.set(false);
    }

    /// The screen has the row of a limit of yours that's reached.
    pub fn note_limit_reached(&self) {
        self.limit_reached.set(true);
    }

    /// Whether what's drawn so far says that a limit of yours is reached.
    pub fn says_limit_reached(&self) -> bool {
        self.limit_reached.get()
    }

    /// The screen counts the bots that read for your `@all` in the open
    /// chat.
    pub fn note_readers(&self) {
        self.readers.set(true);
    }

    /// Whether what's drawn so far counts them.
    pub fn counts_readers(&self) -> bool {
        self.readers.get()
    }

    /// The screen says what `bot` does.
    pub fn note_bot(&self, bot: &str) {
        self.bots.borrow_mut().push(bot.into());
    }

    /// The bots of which what's drawn so far says what they do.
    pub fn bots(&self) -> Ref<'_, [String]> {
        Ref::map(self.bots.borrow(), Vec::as_slice)
    }

    pub fn note(&self, area: Rect, target: impl Into<Target>) {
        let target = target.into();
        if target == Target::Covered {
            let covered = |text: &Text| area.contains(Position::new(text.columns.start, text.y));
            self.texts.borrow_mut().retain(|text| !covered(text));
        }
        self.clicks.borrow_mut().push((area, target));
    }

    /// What a click at `at` is on, if anything.
    pub fn at(&self, at: Position) -> Option<Target> {
        let clicks = self.clicks.borrow();
        let on_top = clicks.iter().rev().find(|(area, _)| area.contains(at));
        on_top.map(|(_, target)| target.clone())
    }

    /// Row `y`'s own text is in `columns`.
    pub fn note_text(&self, y: u16, columns: Range<u16>, broken: Option<Broken>) {
        self.texts.borrow_mut().push(Text { y, columns, broken });
    }

    /// The text of row `y` that starts in `within`, if a view noted it.
    pub fn text_in(&self, y: u16, within: &Range<u16>) -> Option<Text> {
        let texts = self.texts.borrow();
        let mut on_top = texts.iter().rev();
        let here = |text: &&Text| text.y == y && within.contains(&text.columns.start);
        on_top.find(here).cloned()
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

    /// The pane at `at` and all of its place, if one is there.
    pub fn pane_at(&self, at: Position) -> Option<(Rect, Pane)> {
        let panes = self.panes.borrow();
        let mut from_top = panes.iter().rev();
        from_top.find(|(area, _)| area.contains(at)).copied()
    }

    /// The place of the pane drawn last, over the others.
    #[cfg(test)]
    pub fn last_pane(&self) -> Option<Rect> {
        self.panes.borrow().last().map(|(area, _)| *area)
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
