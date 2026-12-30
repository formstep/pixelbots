//! How many of the factory's bots work at once on this Mac (spec §14.1): the
//! number in Settings, as forged has it, and you changing it. `⏎` puts the
//! keys on it: a digit is the new number, `↑`/`↓` go one up or down, and only
//! the next `⏎` sends it, since each number holds as soon as forged has it
//! and a higher one on the way would let more bots start.

use super::app::{App, Effect, Request};
use super::keys::held;
use super::settings::Setting;
use super::settings::lines::Line;
use forge::text::clean;
use forge_proto::BotsAtOnce;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

const LINE: Line = Line::Mac(Setting::AtOnce);

/// The number, as far as this TUI knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Number {
    #[default]
    Loading,
    Known(BotsAtOnce),
    /// It couldn't be read, and why.
    Failed(String),
}

/// What you're doing to it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Change {
    #[default]
    None,
    /// The keys are on it, and it would be this.
    Typing(u32),
    /// forged hasn't said yet whether it kept the new one.
    Sent,
}

#[derive(Debug, Default)]
pub struct AtOnce {
    pub number: Number,
    pub change: Change,
}

impl AtOnce {
    /// The number `⏎` would change now, if it would.
    pub fn changeable(&self) -> Option<&BotsAtOnce> {
        match (&self.number, self.change) {
            (Number::Known(now), Change::None) => Some(now),
            _ => None,
        }
    }

    /// The number being typed.
    pub fn typed(&self) -> Option<u32> {
        match self.change {
            Change::Typing(runs) => Some(runs),
            Change::None | Change::Sent => None,
        }
    }

    /// Leave it as it was, if the keys are on it.
    pub(super) fn drop_typed(&mut self) {
        if self.typed().is_some() {
            self.change = Change::None;
        }
    }
}

impl App {
    /// The number as forged says it is, or why it can't.
    pub(super) fn at_once_told(&mut self, told: Result<BotsAtOnce, String>) -> Vec<Effect> {
        let number = match told {
            Ok(now) => Number::Known(now),
            Err(why) => {
                self.at_once.drop_typed();
                Number::Failed(clean(why.trim()))
            }
        };
        self.keep_line_shown(|app| app.at_once.number = number);
        Vec::new()
    }

    /// What came of the number you sent. Refused, the old one stays.
    pub(super) fn at_once_set(&mut self, kept: Result<BotsAtOnce, String>) -> Vec<Effect> {
        self.at_once.change = Change::None;
        match kept {
            Ok(_) => self.at_once_told(kept),
            Err(why) => {
                self.say_failed(&LINE, &clean(why.trim()));
                Vec::new()
            }
        }
    }

    /// `⏎` on its line: the keys are on the number.
    pub(super) fn type_at_once(&mut self) {
        let Some(now) = self.at_once.changeable() else {
            return;
        };
        self.at_once.change = Change::Typing(now.runs);
        // Where a click left the page, the row may not show whole.
        self.settings.read = None;
        self.settings.selected = LINE;
        self.settings.forget_failed(&LINE);
    }

    /// A key while they are: it's all for the number.
    pub(super) fn at_once_key(&mut self, key: KeyEvent) -> Option<Vec<Effect>> {
        let typed = self.at_once.typed()?;
        let Number::Known(now) = &self.at_once.number else {
            return None;
        };
        let runs = match key.code {
            _ if held(key) => typed,
            KeyCode::Esc => {
                self.at_once.change = Change::None;
                return Some(Vec::new());
            }
            // The same number is worth sending where it takes the place of
            // one that can't be.
            KeyCode::Enter if typed == now.runs && now.problem.is_none() => {
                self.at_once.change = Change::None;
                return Some(Vec::new());
            }
            KeyCode::Enter => {
                self.at_once.change = Change::Sent;
                return Some(vec![Effect::Request(Request::SetBotsAtOnce(typed))]);
            }
            KeyCode::Up => typed.saturating_add(1),
            KeyCode::Down => typed.saturating_sub(1),
            KeyCode::Char(c) => c.to_digit(10).unwrap_or(typed),
            _ => typed,
        };
        if (1..=now.most).contains(&runs) {
            self.at_once.change = Change::Typing(runs);
        }
        Some(Vec::new())
    }
}

#[cfg(test)]
pub(crate) mod tests;
