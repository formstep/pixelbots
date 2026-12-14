//! A factory's configuration: its files on disk and the validated result.
//!
//! [`load_factory`] reads a factory folder and either returns a [`Factory`]
//! that passed every check, or every [`Issue`] it found, so `forge validate`
//! can show them all at once. This module doesn't watch files or write them;
//! the daemon decides when to reload.

mod duration;
mod load;
mod schema;

pub use duration::parse_duration;
pub use load::load_factory;
pub use schema::{
    AutoMerge, AutomationsSection, BotSection, BotToml, Budgets, ChannelToml, ChannelsToml,
    ChatSection, CommandRuleToml, ContextSection, Defaults, FactorySection, FilePerms, ForgeToml,
    GitPerms, McpRuleToml, ModelSection, PermissionsSection, Sandbox, SetupSection,
};

use crate::chat::bot_of_chat;
use crate::ids::Slug;
use crate::permissions::{CommandRule, RuleSource};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

/// The newest factory schema this build understands.
pub const SCHEMA_VERSION: u32 = 2;

/// Knowledge a bot can opt into (spec §5.2). Nothing is included by default.
pub const KNOWLEDGE_KINDS: &[&str] = &["glossary", "adr", "briefs"];

/// A factory that passed validation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Factory {
    #[serde(skip)]
    pub root: PathBuf,
    pub forge: ForgeToml,
    pub bots: BTreeMap<Slug, Bot>,
    /// `#all` first, then the channels from `channels.toml` in file order.
    pub channels: Vec<ChannelToml>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bot {
    pub config: BotToml,
    /// The contents of the bot's instructions file.
    pub system_prompt: String,
}

impl Factory {
    pub fn id(&self) -> &Slug {
        &self.forge.factory.id
    }

    pub fn channel(&self, name: &str) -> Option<&ChannelToml> {
        self.channels.iter().find(|c| c.name.as_str() == name)
    }

    /// The bot that answers a message without an @mention in `channel`:
    /// the bot itself in its own chat, else the channel's default bot.
    pub fn default_bot_for(&self, channel: &str) -> Option<&Slug> {
        if let Some(bot) = bot_of_chat(channel) {
            return self.bots.get_key_value(bot).map(|(id, _)| id);
        }
        let configured = self.channel(channel).and_then(|c| c.default_bot.as_ref());
        match configured {
            Some(bot) => Some(bot),
            None if channel == "all" => self.forge.chat.default_bot.as_ref(),
            None => None,
        }
    }

    /// Team command rules for a bot, ready for the permission engine.
    pub fn command_rules(&self, bot: &Slug) -> Vec<CommandRule> {
        let Some(b) = self.bots.get(bot) else {
            return Vec::new();
        };
        b.config
            .permissions
            .commands
            .iter()
            .filter_map(|r| CommandRule::parse(&r.rule, r.mode, RuleSource::Bot).ok())
            .collect()
    }
}

/// One problem found while loading a factory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    /// Path relative to the factory root.
    pub file: String,
    pub message: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.message)
    }
}
