//! When what asks you may be answered (spec §17.3): an ask's card, what's lit
//! on Waiting whatever its kind, and the forms in the chat take keys only once
//! they've been in view for [`CARD_SETTLE`]. So a key pressed as one appears,
//! while you write or as a double press, answers nothing. What the places, a
//! warning or too short a terminal hides isn't in view, and starts again when
//! it's back.

use super::app::{App, Screen};
use super::first_launch::LaunchForm;
use super::install::{InstallForm, Stage};
use super::waiting::Item;
use forge::runs::may_go_on;
use std::time::{Duration, Instant};

/// How long what asks you is in view before it takes keys.
pub const CARD_SETTLE: Duration = Duration::from_millis(400);
/// The lines a terminal needs for a card to say what it asks, or that it
/// leaves something out: in a shorter one it takes no keys.
pub const CARD_HEIGHT: u16 = 14;

/// What asked you when the screen was last drawn, and since when.
#[derive(Debug)]
pub struct Seen {
    item: Item,
    /// The runs that asked together whether they may go on, if that's it.
    runs: Vec<u64>,
    since: Instant,
}

impl App {
    /// The screen was drawn at `at`: what asks you there starts settling when
    /// it's first in view, and the question whether runs may go on again once
    /// it counts one more.
    pub fn drawn(&mut self, at: Instant) {
        let item = self.asks_in_view();
        self.asks.on_screen(match item {
            Some(Item::Ask(id)) => Some(id),
            _ => None,
        });
        let runs: Vec<u64> = match item {
            Some(Item::GoOn) if self.screen == Screen::Waiting => {
                may_go_on(&self.runs).iter().map(|run| run.number).collect()
            }
            Some(Item::GoOn) => self.may_go_on_here().into_iter().collect(),
            _ => Vec::new(),
        };
        let was = self.seen.take();
        self.seen = item.map(|item| {
            let was = was.filter(|was| was.item == item);
            let was = was.filter(|was| runs.iter().all(|run| was.runs.contains(run)));
            let since = was.map_or(at, |was| was.since);
            Seen { item, runs, since }
        });
        let shown = self.install_in_view().is_some();
        if let Some(form) = self.install.as_mut() {
            form.drawn = shown.then(|| form.drawn.unwrap_or(at));
        }
        let shown = self.launch_in_view().is_some();
        if let Some(form) = self.launch.as_mut() {
            form.drawn = shown.then(|| form.drawn.unwrap_or(at));
        }
    }

    /// Whether the page is in view with room for something that asks you.
    fn in_view(&self) -> bool {
        self.page_on_screen() && self.dialog.is_none() && self.panes.height >= CARD_HEIGHT
    }

    /// What asks you and is in view: the lit item on Waiting, while it's
    /// whole, or the ask on the page, also while you write what's missing
    /// under it, or else whether an open card's run may go on.
    fn asks_in_view(&self) -> Option<Item> {
        if !self.in_view() {
            return None;
        }
        let ask = self.card().or_else(|| self.saying_whats_missing());
        let ask = ask.map(|ask| Item::Ask(ask.id));
        if self.screen != Screen::Waiting {
            return ask.or_else(|| self.may_go_on_here().map(|_| Item::GoOn));
        }
        let lit = self.waiting_selected().filter(|_| self.lit_is_whole());
        // One you've answered asks nothing more.
        lit.filter(|lit| !matches!(lit, Item::Ask(_)) || ask == Some(*lit))
    }

    /// `/install`'s form, if it's in view with its preview.
    fn install_in_view(&self) -> Option<&InstallForm> {
        let form = self.install_form().filter(|_| self.in_view());
        form.filter(|form| matches!(form.stage, Stage::Shown(_)))
    }

    /// First launch's form, if it's in view: `/install`'s stands over it.
    fn launch_in_view(&self) -> Option<&LaunchForm> {
        let form = self.launch_form().filter(|_| self.in_view());
        form.filter(|_| self.install_form().is_none())
    }

    /// Whether `item` has been in view long enough to take keys.
    pub(super) fn has_settled(&self, item: Item) -> bool {
        let seen = self.seen.as_ref().filter(|seen| seen.item == item);
        seen.is_some_and(|seen| seen.since.elapsed() >= CARD_SETTLE)
    }

    /// The runs that asked whether they may go on when the screen was last
    /// drawn, once that question has settled.
    pub(super) fn asked_to_go_on(&self) -> Option<&[u64]> {
        let seen = self.seen.as_ref().filter(|_| self.has_settled(Item::GoOn));
        seen.map(|seen| seen.runs.as_slice())
    }

    /// The ask whose card takes keys now.
    pub fn live_card(&self) -> Option<u64> {
        let id = self.card()?.id;
        self.has_settled(Item::Ask(id)).then_some(id)
    }

    /// Whether something in view is still settling, whose keys the footer
    /// names once it has.
    pub(super) fn settles(&self) -> bool {
        self.asks_in_view()
            .is_some_and(|item| !self.has_settled(item))
            || (self.install_in_view().is_some() && !self.install_settled())
            || (self.launch_in_view().is_some() && !self.launch_settled())
    }

    /// What asks you settles anew, as if it just came into view.
    pub(super) fn unseen(&mut self) {
        self.seen = None;
    }

    /// The keys come into the page: a form there settles anew, so that `⏎`
    /// pressed twice doesn't install or add what you've only gone to.
    pub(super) fn forms_unseen(&mut self) {
        if let Some(form) = self.install.as_mut() {
            form.drawn = None;
        }
        if let Some(form) = self.launch.as_mut() {
            form.drawn = None;
        }
    }
}

#[cfg(test)]
mod tests;
