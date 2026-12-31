//! Reading a project or a bot a bot proposes, or a change to one, on its
//! card (spec §8.4, §17.3): `pgup`/`pgdn` and the wheel read on in it where it's taller
//! than its room, and a yes is taken only once its end was in view, so that
//! none is given to what you couldn't have seen.

use super::app::{App, Effect};
use super::view::{self, Reading, Shows};
use forge::asks::Act;
use forge_proto::{Ask, GrantScope};

/// Whether `ask` is one of those whose card is read on in.
pub(super) fn is_read_in(ask: &Ask) -> bool {
    matches!(
        ask,
        Ask::Plan(_) | Ask::ProjectChange(_) | Ask::NewBot(_) | Ask::BotChange(_)
    )
}

impl App {
    /// Which rows of the plan that has the card show, if it's taller than
    /// its room.
    pub fn plan_reading(&self) -> Option<Reading> {
        match view::plan_shows(self)? {
            Shows::Part(reading) => Some(reading),
            Shows::Whole | Shows::Nothing => None,
        }
    }

    /// Whether `act` waits for the end of the ask on the card, which hasn't
    /// been in view.
    pub(super) fn waits_to_be_read(&self, id: u64, ask: &Ask, act: Act) -> bool {
        if !is_read_in(ask) || act != Act::Answer(GrantScope::Once) || self.asks.was_read(id) {
            return false;
        }
        match view::plan_shows(self) {
            Some(Shows::Whole) => false,
            Some(Shows::Part(reading)) => !reading.at_end(),
            Some(Shows::Nothing) | None => true,
        }
    }

    /// Read on in the plan that has the card, `to` a row of it. Whether
    /// there's one to read on in.
    pub(super) fn read_plan(&mut self, to: impl FnOnce(Reading) -> usize) -> bool {
        let Some(id) = self.card().map(|a| a.id) else {
            return false;
        };
        let Some(reading) = self.plan_reading() else {
            return false;
        };
        self.asks.read_on(id, to(reading));
        if self.plan_reading().is_some_and(Reading::at_end) {
            self.asks.now_read(id);
        }
        true
    }

    /// Show the board of the project you just had made, with the cards your
    /// yes made, once forged said it's made and lists it, whichever comes
    /// first. A key or a click since keeps you where it took you.
    pub(super) fn go_to_the_made(&mut self) -> Vec<Effect> {
        let made = self.asks.just_made();
        let listed = made.filter(|made| self.projects.named(made).is_some());
        let Some(project) = listed.map(String::from) else {
            return Vec::new();
        };
        self.asks.went_on();
        self.go_to_project(&project)
    }
}

#[cfg(test)]
pub(crate) mod tests;
