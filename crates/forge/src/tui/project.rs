//! A project's board and what opens from it (spec §17.2, ADR 58): which card
//! the keys are on, a card opened over the board and back, and what the
//! project is about. Its other views are reached as every place's are
//! (`keys::nav`). The board's keys are `keys::project`'s, the cards and the
//! one the keys are on `board`'s, the files `project_files`', and
//! `view::project` draws it.
//!
//! A card is held by its number, so one that comes, moves or goes never
//! takes a key onto another one unseen.

use super::app::{App, CARD_SETTLE, Effect, Focus, Request, Screen};
use super::board::{BoardCall, Notice};
use super::page_prompt::{About, Said};
use super::places::View;
use super::view;
use forge_proto::LEAD_CHAT;
use std::time::Instant;

/// What the projects' pages keep.
#[derive(Debug, Default)]
pub struct Pages {
    /// The first row in view of what the open project is about.
    pub about_from: usize,
    /// The card you were on left the project: when that was, or a key was
    /// last pressed since. The page takes none until it has been quiet for
    /// [`CARD_SETTLE`], so what you were typing on the card does nothing
    /// there.
    left_you: Option<Instant>,
}

impl App {
    /// The project you're in: on its board, in its chat, on a card of it, in
    /// its files or in what it's about.
    pub fn in_project(&self) -> Option<&str> {
        let its = matches!(
            self.screen,
            Screen::Project | Screen::Card | Screen::ProjectFiles | Screen::About | Screen::Chat
        );
        let its = its && self.current != LEAD_CHAT && self.setup_shown().is_none();
        its.then_some(self.current.as_str())
    }

    /// The card the keys are on, on a project's board. With the keys out of
    /// the page there's none, and in the prompt it's the one you write about.
    pub fn card_at(&self) -> Option<u64> {
        let on_cards = match self.focus {
            Focus::Within => true,
            Focus::Typing => matches!(self.writes_about(), Some(About::Project(Some(_)))),
            Focus::Navigating | Focus::Places => false,
        };
        let on_cards = on_cards && self.screen == Screen::Project;
        let card = self.board.current().filter(|_| on_cards)?;
        Some(card.number)
    }

    /// What the last key on a card of the board you see came to.
    pub fn board_notice(&self) -> Option<&Notice> {
        let notice = self.board.notice.as_ref();
        notice.filter(|_| self.screen == Screen::Project)
    }

    /// Show project `name`'s board, with the keys in it.
    pub(super) fn go_to_project(&mut self, name: &str) -> Vec<Effect> {
        let mut effects = self.show(Screen::Project, Focus::Within);
        effects.extend(self.open(name));
        effects
    }

    /// `esc` on a card: its project's board, with the keys on it.
    pub(super) fn back_to_project(&mut self) -> Vec<Effect> {
        self.asks.unpick();
        self.show(Screen::Project, Focus::Within)
    }

    /// Open the card the keys are on, on a project's board.
    pub(super) fn open_lit_card(&mut self) -> Vec<Effect> {
        let card = self.card_at();
        card.map_or_else(Vec::new, |card| self.open_card(card))
    }

    /// Show card `number` of `project`, and ask for all of it.
    pub(super) fn show_card(&mut self, project: &str, number: u64) -> Vec<Effect> {
        let mut effects = self.show(Screen::Card, Focus::Within);
        effects.extend(self.open(project));
        self.enter_card(number);
        self.settle_draft();
        let details = Effect::Request(Request::Board(BoardCall::Open(number)));
        effects.extend([details, Self::read_card(number)]);
        effects
    }

    /// Show the chat `name`, and open it if it isn't, with the keys on
    /// `focus` or the nearest it has. What was said to a bot alone has no
    /// page any more, so there it's the bot's.
    pub(super) fn go_to_chat(&mut self, name: &str, focus: Focus) -> Vec<Effect> {
        if let Some(bot) = name.strip_prefix('@') {
            return self.go_to_bot(bot, View::Work);
        }
        let mut effects = self.show(Screen::Chat, focus);
        if name != self.current {
            effects.extend(self.open(name));
        }
        effects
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
