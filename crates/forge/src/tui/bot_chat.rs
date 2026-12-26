//! Another bot's own chat (spec §17.2): it stands across the whole width
//! under the `projects` tab, over what you opened it from. Here is where
//! `esc` leads from it: back there.

use super::app::{App, Effect, Focus, Screen};
use forge_proto::LEAD_CHAT;
use std::borrow::Cow;

/// What a bot's chat was opened from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum From {
    Waiting,
    /// The lead's chat or a project's, which is still picked.
    Picked,
    #[default]
    Elsewhere,
}

impl App {
    /// The chat `name` is about to open: a bot's leads back to here.
    pub(super) fn coming_to(&mut self, name: &str) {
        if !name.starts_with('@') {
            return;
        }
        self.bot_from = match self.screen {
            Screen::Waiting => From::Waiting,
            // From one bot's chat to another's, the way back stays.
            Screen::Chat | Screen::Memory if self.current.starts_with('@') => return,
            // A bot's memory opens over the chat `/memory` was typed in.
            Screen::Chat | Screen::Memory => From::Picked,
            _ => From::Elsewhere,
        };
    }

    /// `esc` in a bot's chat.
    pub(super) fn leave_bot_chat(&mut self) -> Vec<Effect> {
        match self.bot_from {
            From::Waiting => self.open_waiting(),
            From::Picked if self.picked() == LEAD_CHAT => {
                self.go_to_chat(LEAD_CHAT, Focus::Navigating)
            }
            From::Picked => {
                let picked = self.picked().to_string();
                self.go_to_project(&picked)
            }
            From::Elsewhere => self.all_projects(),
        }
    }

    /// Where that goes, for the footer.
    pub(super) fn way_out_of_bot_chat(&self) -> Cow<'static, str> {
        match self.bot_from {
            From::Waiting => "waiting".into(),
            From::Picked if self.picked() == LEAD_CHAT => {
                let lead = self.lead().map(|lead| self.shown_as(lead));
                lead.map_or("the lead".into(), Cow::Owned)
            }
            From::Elsewhere if self.has_overview() => "projects".into(),
            From::Picked | From::Elsewhere => "its project".into(),
        }
    }
}
