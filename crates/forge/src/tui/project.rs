//! A project's page (spec §17.2, ADR 54): its cards by column at the left,
//! and at the right its chat or the card that's lit there. Here is which of
//! them is lit and what follows from that: whose page stands at the right,
//! when what was said on it is read, and what becomes of the lit row when
//! its card moves or goes. What the list holds and how it's made to fit is
//! `rows`', its keys are `keys::project`'s, and `view::project` draws it.
//!
//! What's lit is held by its name, so a card that comes, moves or goes never
//! takes a key onto another one unseen. Each project keeps its own while the
//! TUI is open.

mod rows;

pub use rows::{Line, Listing, Spacing};

use super::app::{App, CARD_SETTLE, Effect, Focus, Request, Screen, board};
use super::board::BoardCall;
use super::page_prompt::Said;
use super::spots::List;
use super::view;
use forge_proto::{ALL, LEAD_CHAT};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// How long the keys rest on a card before what was said on it is read, so
/// that going past ten cards doesn't ask forged for ten.
const REST: Duration = Duration::from_millis(200);

/// What can be lit in a project's list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Lit {
    /// The project's name: its chat stands at the right.
    #[default]
    Name,
    Card(u64),
    /// The row that counts the rest of this group. The project's chat stands
    /// at the right.
    More(Group),
}

/// A part of a project's list that is cut where it's long.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Group {
    /// The cards of a column, by its id.
    Column(String),
}

/// What stands at the right of a project's list, by what's lit there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    /// The project's chat.
    Chat,
    /// This card's page.
    Card(u64),
}

/// What one project's list keeps.
#[derive(Debug, Default)]
struct Kept {
    lit: Lit,
    /// Where that stood among what can be lit, for when it's gone.
    at: usize,
    /// The groups whose rest you asked for, until you leave the project.
    opened: HashSet<Group>,
    /// The first row in view once you turned the wheel over the list; until
    /// then it follows what's lit.
    turned: Option<usize>,
    /// The first row that was in view when you left.
    top: usize,
}

/// The projects' lists, and what goes on in the open one.
#[derive(Debug, Default)]
pub struct Lists {
    kept: HashMap<String, Kept>,
    /// Since when the keys rest on a card that isn't read yet.
    resting: Option<Instant>,
    /// The lit card left the project while the keys were at the right: when
    /// that was, or a key was last pressed since. The list takes none until
    /// it has been quiet for [`CARD_SETTLE`], so what you were typing on the
    /// card does nothing to the next one.
    left_you: Option<Instant>,
}

impl App {
    /// The project whose page is on screen.
    pub fn project_page(&self) -> Option<&str> {
        let project = self.current != LEAD_CHAT && !self.current.starts_with('@');
        (self.screen == Screen::Chat && project).then_some(self.current.as_str())
    }

    /// What stands at the right of the list; none on every page but a
    /// project's.
    pub fn right(&self) -> Option<Right> {
        self.project_page()?;
        Some(self.board.open.map_or(Right::Chat, Right::Card))
    }

    fn kept(&self) -> Option<&Kept> {
        self.lists.kept.get(self.project_page()?)
    }

    fn kept_mut(&mut self) -> &mut Kept {
        self.lists.kept.entry(self.current.clone()).or_default()
    }

    /// What's lit in the open project's list.
    pub fn lit(&self) -> &Lit {
        self.kept().map_or(&Lit::Name, |kept| &kept.lit)
    }

    /// Whether you asked for the rest of `group`.
    fn is_opened(&self, group: &Group) -> bool {
        self.kept().is_some_and(|kept| kept.opened.contains(group))
    }

    /// Whether the terminal has room for only one side of a project's page,
    /// and it's the list that shows.
    pub fn list_covers(&self) -> bool {
        self.project_page().is_some() && self.panes.list() == 0 && self.focus == Focus::Within
    }

    /// The focus the page you're on can have that is nearest to `wanted`. A
    /// project's page has its list, the prompt, and what stands at the right
    /// where that takes keys: a card, or an ask in the project's chat.
    pub(super) fn nearest(&self, wanted: Focus) -> Focus {
        let Some(right) = self.right() else {
            return self.screen.focus(wanted);
        };
        let takes_keys = match right {
            Right::Chat => self.card().is_some(),
            Right::Card(_) => true,
        };
        match wanted {
            Focus::Typing => Focus::Typing,
            Focus::Reading if takes_keys => Focus::Reading,
            Focus::Reading | Focus::Within | Focus::Navigating => Focus::Within,
        }
    }

    /// Whether the ask that's shown takes keys: beside a project's list only
    /// once you've gone into it.
    pub fn ask_has_keys(&self) -> bool {
        self.project_page().is_none() || self.focus == Focus::Reading
    }

    /// Light `lit`: the right side turns to it at once, and what was said
    /// there is read once the keys rest.
    pub(super) fn light(&mut self, lit: Lit) {
        let kept = self.kept_mut();
        kept.turned = None;
        if kept.lit == lit {
            return;
        }
        kept.lit = lit;
        self.keep_its_place();
        self.lists.resting = Some(Instant::now());
        self.follow_lit();
    }

    /// Remember where the lit row stands, for when it's gone.
    fn keep_its_place(&mut self) {
        let at = self.listing().lit_rows().position(|lit| lit == *self.lit());
        if let Some(at) = at {
            self.kept_mut().at = at;
        }
    }

    /// Move the lit row `by`, stopping at the ends.
    pub(super) fn step_list(&mut self, by: isize) {
        let rows: Vec<Lit> = self.listing().lit_rows().collect();
        let at = rows.iter().position(|lit| lit == self.lit()).unwrap_or(0);
        let last = rows.len().saturating_sub(1);
        if let Some(to) = rows.get(at.saturating_add_signed(by).min(last)) {
            self.light(to.clone());
        }
    }

    /// Turn the list `by` rows, with the lit row where it is.
    pub(super) fn turn_list(&mut self, by: isize) {
        let top = self.spots.last_top(List::Project);
        self.kept_mut().turned = Some(top.saturating_add_signed(by));
    }

    /// The first row in view of `len` under the name, `room` of which show:
    /// where you turned it to, or so that the rows to `keep` do.
    pub fn list_top(&self, keep: std::ops::Range<usize>, len: usize, room: usize) -> usize {
        let turned = self.kept().and_then(|kept| kept.turned);
        let turned = turned.map(|from| from.min(len.saturating_sub(room)));
        let top = turned.unwrap_or_else(|| self.spots.top(List::Project, keep, len, room));
        self.spots.scrolled(List::Project, top);
        top
    }

    /// `⏎` on `18 more`: the rest takes its place, its first card lit.
    pub(super) fn open_rest(&mut self, group: Group) {
        self.kept_mut().opened.insert(group);
        self.light_what_took_its_place();
    }

    fn light_what_took_its_place(&mut self) {
        let at = self.kept_mut().at;
        let rows: Vec<Lit> = self.listing().lit_rows().collect();
        let last = rows.len().saturating_sub(1);
        self.light(rows.get(at.min(last)).cloned().unwrap_or_default());
    }

    /// The card at the right is the lit one.
    fn follow_lit(&mut self) {
        let lit = match self.lit() {
            Lit::Card(card) => Some(*card),
            Lit::Name | Lit::More(_) => None,
        };
        if self.board.open == lit {
            return;
        }
        if let Some(card) = lit {
            self.enter_card(card);
        } else {
            self.leave_card();
            self.folds.left();
            self.left_page();
        }
        self.settle_draft();
    }

    /// When the keys will have rested on a card long enough for it to be
    /// read; none while there's nothing to read.
    pub fn rested_at(&self) -> Option<Instant> {
        self.lists.resting.map(|since| since + REST)
    }

    /// Ask for what stands at the right, if it wasn't yet.
    pub(super) fn read_lit(&mut self) -> Vec<Effect> {
        if self.lists.resting.take().is_none() {
            return Vec::new();
        }
        match self.right() {
            Some(Right::Card(card)) => {
                let details = Effect::Request(Request::Board(BoardCall::Open(card)));
                vec![details, Self::read_card(card)]
            }
            // The chat's messages are asked for as it opens.
            Some(Right::Chat) | None => Vec::new(),
        }
    }

    /// `name`'s page is about to open with `lit` lit, whatever was.
    pub(super) fn will_light(&mut self, name: &str, lit: Lit) {
        let kept = self.lists.kept.entry(name.to_string()).or_default();
        (kept.lit, kept.turned) = (lit, None);
    }

    /// Show the chat `name`, and open it if it isn't, with the keys on
    /// `focus` or the nearest it has.
    pub(super) fn go_to_chat(&mut self, name: &str, focus: Focus) -> Vec<Effect> {
        self.coming_to(name);
        self.turn_to(Screen::Chat, focus);
        let effects = if name == self.current {
            self.settle_project()
        } else {
            self.open(name)
        };
        // Only now is it known what stands at the right.
        self.focus = self.nearest(focus);
        effects
    }

    /// Show what's said in the chat `name`, a project's own too, with the
    /// keys on what's asked there.
    pub(super) fn read_in(&mut self, name: &str) -> Vec<Effect> {
        self.will_light(name, Lit::Name);
        self.go_to_chat(name, Focus::Reading)
    }

    /// Another chat is about to open: the list keeps its place, and the
    /// groups you opened are cut again.
    pub(super) fn leaving_list(&mut self) {
        let top = self.spots.last_top(List::Project);
        if let Some(kept) = self.lists.kept.get_mut(&self.current) {
            kept.top = top;
            kept.opened.clear();
        }
        self.lists.resting = None;
        self.lists.left_you = None;
    }

    /// The list of the chat that has just opened stands where you left it.
    pub(super) fn arrived_at_list(&mut self) {
        let kept = self.lists.kept.get(&self.current);
        let top = kept.map_or(0, |kept| kept.top);
        self.spots.scrolled(List::Project, top);
    }

    /// After anything that happened: the page shows its project's cards, the
    /// lit row is one there is and in the list, and the right side is the lit
    /// one's. It asks for what that needs.
    pub(super) fn settle_project(&mut self) -> Vec<Effect> {
        let Some(project) = self.project_page().map(String::from) else {
            self.settle_draft();
            return Vec::new();
        };
        let mut effects = self.turn_board(&project);
        match self.lit().clone() {
            Lit::Card(card) if self.board.is_gone(card) => self.lit_card_left(card, &project),
            Lit::Card(card) => self.show_its_row(card),
            Lit::More(_) if self.board.info.is_none() => {}
            Lit::More(group) => {
                let there = self.listing().lit_rows().any(|lit| lit == *self.lit());
                if !there {
                    self.kept_mut().opened.remove(&group);
                    self.light_what_took_its_place();
                }
            }
            Lit::Name => {}
        }
        self.keep_its_place();
        // Not passed on the way: come from elsewhere, it's read at once.
        let passed = self.lists.resting.is_some();
        let was = self.board.open;
        self.follow_lit();
        if !passed && self.board.open != was {
            self.lists.resting = Some(Instant::now());
            effects.extend(self.read_lit());
        }
        self.focus = self.nearest(self.focus);
        self.settle_draft();
        effects
    }

    /// The lit card is gone from the project: the row in its place is lit.
    /// Keys that were on the card go to the list, which waits until you've
    /// stopped typing.
    fn lit_card_left(&mut self, card: u64, project: &str) {
        self.light_what_took_its_place();
        if self.focus != Focus::Within {
            self.focus = Focus::Within;
            self.lists.left_you = Some(Instant::now());
        }
        self.settle_draft();
        self.say_on_page(Said::Gone {
            card,
            project: project.to_string(),
        });
    }

    /// Card `number` has a row in the list: it isn't behind one that counts.
    fn show_its_row(&mut self, number: u64) {
        let behind = self.listing().group_hiding(number).cloned();
        if let Some(group) = behind {
            self.kept_mut().opened.insert(group);
        }
    }

    /// Whether this key comes too soon after the lit card left you, and so
    /// does nothing.
    pub(super) fn is_for_the_card_that_left(&mut self) -> bool {
        let Some(since) = self.lists.left_you else {
            return false;
        };
        let typing_on = since.elapsed() < CARD_SETTLE;
        self.lists.left_you = typing_on.then(Instant::now);
        typing_on
    }

    /// The open project's list as it's laid out now.
    pub fn listing(&self) -> Listing<'_> {
        let (width, height) = view::list_room(self);
        Listing::of(self, width, height)
    }

    /// Show the board of `name`, a project's or `all`, if another one is
    /// shown; the card that was open keeps its place.
    pub(super) fn turn_board(&mut self, name: &str) -> Vec<Effect> {
        if self.board.picked != name {
            self.leave_card();
        }
        board(self.board.show(name))
    }

    /// `b`: the project's cards in columns, on the lit one.
    pub(super) fn columns_here(&mut self) -> Vec<Effect> {
        let card = self.card_page();
        let effects = self.show(Screen::Board, Focus::Within);
        match card {
            Some(card) => self.board.pick(card),
            None => self.board.pick_first(),
        }
        effects
    }

    /// From a project's columns back to its list, on the card they were on;
    /// none from the columns of every project's.
    pub(super) fn list_of_columns(&mut self) -> Option<Vec<Effect>> {
        let project = self.board.picked.clone();
        if project == ALL {
            return None;
        }
        if let Some(card) = self.board.current().map(|card| card.number) {
            self.will_light(&project, Lit::Card(card));
        }
        Some(self.go_to_chat(&project, Focus::Within))
    }
}

#[cfg(test)]
pub(crate) mod tests;
