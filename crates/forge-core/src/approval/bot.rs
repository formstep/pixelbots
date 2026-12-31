//! A bot a bot proposes, and new instructions it proposes for one there is
//! (spec §8.4, ADR 51).
//!
//! Only a run that read nothing from outside may ask either, so neither has
//! a `tainted` to show. What your yes writes is in the ask, whole: a bot's
//! two files, or all that a bot would be told.

use super::Was;
use crate::Slug;
use crate::new_bot::NewBot;
use serde::{Deserialize, Serialize};

/// A new bot a bot proposes by itself. One that comes with a project is in
/// its [`super::PlanAsk`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewBotAsk {
    /// The bot that proposes it.
    pub by: String,
    pub bot: NewBot,
}

impl NewBotAsk {
    /// What's asked, as a notice begins: `lead proposes the new bot docs`.
    pub fn what(&self) -> String {
        format!("{} proposes the new bot {}", self.by, self.bot.id)
    }
}

/// New instructions a bot proposes for a bot there is. Nothing else of that
/// bot can be named: its permissions, its model and its skills stay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotChangeAsk {
    /// The bot that proposes it.
    pub by: String,
    /// The bot that would be told something else.
    pub bot: Slug,
    /// The file that holds what it's told, from the factory folder.
    pub file: String,
    /// What the file holds, and would hold.
    pub instructions: Was<String>,
    /// Asked anew, as the file changed after you were asked first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

impl BotChangeAsk {
    /// What's asked, as a notice begins: `lead proposes new instructions for
    /// qa`.
    pub fn what(&self) -> String {
        format!("{} proposes new instructions for {}", self.by, self.bot)
    }
}
