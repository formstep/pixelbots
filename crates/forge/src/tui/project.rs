//! A project's page (spec §17.2, ADR 54): the rows `chat`, `files` and
//! `about`, and under them its cards in columns. Here is where the keys are
//! on it, and how you go from it to its chat, its files, what it's about or a
//! card, each over the whole width, and back. Its keys are `keys::project`'s,
//! the cards and the one the keys are on `board`'s, the files
//! `project_files`', and `view::project` draws it.
//!
//! Each project keeps where the keys were while the TUI is open, and a card
//! is held by its number, so one that comes, moves or goes never takes a key
//! onto another one unseen.

use super::app::{App, CARD_SETTLE, Effect, Focus, Request, Screen};
use super::board::BoardCall;
use super::page_prompt::Said;
use super::view;
use forge_proto::LEAD_CHAT;
use std::collections::HashMap;
use std::time::Instant;

/// Where the keys are on a project's page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum At {
    /// The row of its chat, where a project opens the first time.
    #[default]
    Chat,
    /// The row of its files, once it has some.
    Files,
    /// The row of what it's about.
    About,
    /// Its cards, on the one the board has selected.
    Cards,
}

/// The projects' pages, each as you left it.
#[derive(Debug, Default)]
pub struct Pages {
    at: HashMap<String, At>,
    /// The first row in view of what the open project is about.
    pub about_from: usize,
    /// The card you were on left the project: when that was, or a key was
    /// last pressed since. The page takes none until it has been quiet for
    /// [`CARD_SETTLE`], so what you were typing on the card does nothing
    /// there.
    left_you: Option<Instant>,
}

impl App {
    /// The project you're in: on its page, or in its chat, on a card of it, in
    /// its files or in what it's about.
    pub fn in_project(&self) -> Option<&str> {
        let its = matches!(
            self.screen,
            Screen::Project | Screen::Card | Screen::ProjectFiles | Screen::About | Screen::Chat
        );
        let project = self.current != LEAD_CHAT && !self.current.starts_with('@');
        (its && project).then_some(self.current.as_str())
    }

    /// Where the keys are on the open project's page. With no card or no file
    /// there to be on, it's the first row.
    pub fn at(&self) -> At {
        match self
            .pages
            .at
            .get(&self.current)
            .copied()
            .unwrap_or_default()
        {
            At::Cards if self.board.current().is_none() => At::Chat,
            At::Files if !self.has_files_row() => At::Chat,
            at => at,
        }
    }

    /// The rows over the open project's cards, from the top.
    pub fn rows_of_project(&self) -> impl Iterator<Item = At> {
        let files = self.has_files_row().then_some(At::Files);
        std::iter::once(At::Chat).chain(files).chain([At::About])
    }

    pub(super) fn go_at(&mut self, at: At) {
        self.pages.at.insert(self.current.clone(), at);
    }

    /// The card the keys are on, on a project's page.
    pub fn card_at(&self) -> Option<u64> {
        let on_cards = self.screen == Screen::Project && self.at() == At::Cards;
        let card = self.board.current().filter(|_| on_cards)?;
        Some(card.number)
    }

    /// Show project `name`'s page, with the keys where they were.
    pub(super) fn go_to_project(&mut self, name: &str) -> Vec<Effect> {
        let mut effects = self.show(Screen::Project, Focus::Within);
        effects.extend(self.open(name));
        effects
    }

    /// `esc` in a project's chat, on a card, in its files or in what it's
    /// about: its page, with the keys on what you leave.
    pub(super) fn back_to_project(&mut self) -> Vec<Effect> {
        self.asks.unpick();
        self.show(Screen::Project, Focus::Within)
    }

    /// `⏎` on a project's page: what the keys are on.
    pub(super) fn open_at(&mut self) -> Vec<Effect> {
        match self.at() {
            At::Chat => {
                let project = self.current.clone();
                self.go_to_chat(&project, Focus::Typing)
            }
            At::Files => self.open_files(),
            At::About => {
                self.pages.about_from = 0;
                self.show(Screen::About, Focus::Within)
            }
            At::Cards => {
                let card = self.board.current().map(|card| card.number);
                card.map_or_else(Vec::new, |card| self.open_card(card))
            }
        }
    }

    /// Show card `number` of `project`, and ask for all of it.
    pub(super) fn show_card(&mut self, project: &str, number: u64) -> Vec<Effect> {
        let mut effects = self.show(Screen::Card, Focus::Within);
        effects.extend(self.open(project));
        self.go_at(At::Cards);
        self.enter_card(number);
        self.settle_draft();
        let details = Effect::Request(Request::Board(BoardCall::Open(number)));
        effects.extend([details, Self::read_card(number)]);
        effects
    }

    /// Show the chat `name`, and open it if it isn't, with the keys on
    /// `focus` or the nearest it has.
    pub(super) fn go_to_chat(&mut self, name: &str, focus: Focus) -> Vec<Effect> {
        self.coming_to(name);
        let mut effects = self.show(Screen::Chat, focus);
        if name != self.current {
            effects.extend(self.open(name));
        }
        self.go_at(At::Chat);
        effects
    }

    /// Move the keys a row or a card up (`-1`) or down (`1`), from the rows
    /// into the column you were in and out of its top card again.
    pub(super) fn step_page(&mut self, by: isize) {
        let rows: Vec<At> = self.rows_of_project().collect();
        let row = rows.iter().position(|row| *row == self.at());
        let next = match (row, by < 0) {
            (None, true) if self.board.row() == 0 => rows.last(),
            (None, _) => return self.board.step_card(by),
            (Some(row), true) => rows.get(row.saturating_sub(1)),
            (Some(row), false) => rows.get(row + 1).or_else(|| {
                let card = self.board.current();
                card.map(|_| &At::Cards)
            }),
        };
        if let Some(next) = next {
            self.go_at(*next);
        }
    }

    /// Read what the project is about `by` rows on, or back.
    pub(super) fn read_about(&mut self, by: isize) {
        self.pages.about_from = view::about_reading(self).moved(by);
    }

    /// After anything that happened: the card that's open is one there is,
    /// and the prompt has the draft of the place you're in.
    pub(super) fn settle_project(&mut self) {
        let gone = self.card_page().filter(|card| self.board.is_gone(*card));
        if let Some(card) = gone {
            self.turn_to(Screen::Project, Focus::Within);
            self.pages.left_you = Some(Instant::now());
            self.settle_draft();
            let project = self.current.clone();
            self.say_on_page(Said::Gone { card, project });
        }
        self.settle_draft();
    }

    /// Whether this key comes too soon after the open card left you, and so
    /// does nothing.
    pub(super) fn is_for_the_card_that_left(&mut self) -> bool {
        let Some(since) = self.pages.left_you else {
            return false;
        };
        let typing_on = since.elapsed() < CARD_SETTLE;
        self.pages.left_you = typing_on.then(Instant::now);
        typing_on
    }
}

#[cfg(test)]
pub(crate) mod tests;
