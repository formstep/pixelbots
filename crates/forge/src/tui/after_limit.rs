//! What becomes of work that stopped at your Claude limit (spec §7.2): your
//! switch in Settings, as forged keeps it, and your yes to the runs that ask
//! whether they may go on. The words of Forge's line in the chat are here
//! too, as they go by the switch.

use super::app::{App, CARD_SETTLE, Effect, Request};
use super::waiting::Item;
use forge::runs::{asks_to_go_on, may_go_on};
use forge::text::clean;
use forge::when::{date, near};
use forge_proto::MacSettings;
use std::time::Instant;

/// The switch, as far as this TUI knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Switch {
    #[default]
    Loading,
    /// On: work goes on by itself.
    GoesOn,
    /// Off: Forge asks you first.
    AsksYou,
    /// It couldn't be read or kept, and why.
    Failed(String),
}

#[derive(Debug, Default)]
pub struct AfterLimit {
    pub switch: Switch,
    /// The runs that Waiting's item counted when it was last drawn, and since
    /// when it counts none but these.
    drawn: Option<(Vec<u64>, Instant)>,
}

impl App {
    /// This Mac's settings as forged says they are, or why it can't.
    pub(super) fn mac_settings_told(&mut self, told: Result<MacSettings, String>) -> Vec<Effect> {
        let now = match told {
            Ok(settings) if settings.go_on_after_limit => Switch::GoesOn,
            Ok(_) => Switch::AsksYou,
            Err(why) => Switch::Failed(clean(why.trim())),
        };
        self.keep_line_shown(|app| app.after_limit.switch = now);
        Vec::new()
    }

    /// The other way, once it's known which way it is.
    pub(super) fn switch_after_limit(&self) -> Vec<Effect> {
        let go_on_after_limit = match self.after_limit.switch {
            Switch::GoesOn => false,
            Switch::AsksYou => true,
            Switch::Loading | Switch::Failed(_) => return Vec::new(),
        };
        let settings = MacSettings { go_on_after_limit };
        vec![Effect::Request(Request::SetMacSettings(settings))]
    }

    /// The screen was drawn at `at`, `shown` if a card on it could be seen
    /// whole: Waiting's item starts settling when it's first there, and again
    /// once it counts a run more.
    pub(super) fn may_go_on_drawn(&mut self, shown: bool, at: Instant) {
        let lit = self.waiting_selected() == Some(Item::GoOn);
        let shown = shown && lit && self.lit_is_whole();
        let runs = may_go_on(&self.runs).into_iter().map(|run| run.number);
        let runs: Vec<u64> = runs.filter(|_| shown).collect();
        self.after_limit.drawn = match self.after_limit.drawn.take() {
            _ if runs.is_empty() => None,
            Some((was, since)) if runs.iter().all(|run| was.contains(run)) => Some((runs, since)),
            _ => Some((runs, at)),
        };
    }

    /// Forget when Waiting's item was first drawn, as if it just came.
    pub(super) fn go_on_unseen(&mut self) {
        self.after_limit.drawn = None;
    }

    /// `y` on Waiting's item: the runs it counted go on, and none that came
    /// since.
    pub(super) fn let_them_go_on(&self) -> Vec<Effect> {
        match &self.after_limit.drawn {
            Some((runs, since)) if since.elapsed() >= CARD_SETTLE => {
                vec![Effect::Request(Request::GoOn(runs.clone()))]
            }
            _ => Vec::new(),
        }
    }

    /// The open card's run, if it asks whether it may go on: its page is in
    /// view, and `y` there says it may.
    pub(super) fn may_go_on_here(&self) -> Option<u64> {
        let card = self.board.card(self.card_page()?)?;
        let run = card.run.as_ref()?;
        asks_to_go_on(run.status, run.wait_reason).then_some(run.number)
    }

    /// What follows on Forge's line in the chat that your limit is reached,
    /// which resets `at_ms`: what comes then, as the switch is now. Nothing
    /// where that's not known.
    fn after_the_reset(&self, at_ms: i64) -> String {
        let when = near(at_ms, self.now_ms);
        let when = if date(at_ms) == date(self.now_ms) {
            format!("at {when}")
        } else {
            when
        };
        match self.after_limit.switch {
            Switch::GoesOn => format!(" · work goes on by itself {when}"),
            Switch::AsksYou => format!(" · Forge asks you {when}"),
            Switch::Loading | Switch::Failed(_) => String::new(),
        }
    }

    /// Forge's line in the chat about a limit of yours that resets at
    /// `at_ms`: that it's reached, and what comes of the work.
    pub fn limit_reached(&self, at_ms: i64) -> (&'static str, String) {
        if at_ms <= self.now_ms {
            return ("● Claude's limit was reached", String::new());
        }
        ("● Claude's limit is reached", self.after_the_reset(at_ms))
    }
}

#[cfg(test)]
pub(crate) mod tests;
