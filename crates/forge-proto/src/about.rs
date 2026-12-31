//! `bot.about`: what a bot is told and what it may do, as its files say it
//! (spec §5.1).
//!
//! Only you call it, on this Mac.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotAboutParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub bot: String,
}

/// All of it without the secrets known now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotAbout {
    /// Its instructions, in Markdown.
    pub told: String,
    /// The model it has of its own; none if it has the factory's.
    pub model: Option<String>,
    pub skills: Vec<SkillAbout>,
    /// What it may do by its own files, then what you allowed it on this Mac.
    /// What none of them covers, it asks about or can't do.
    pub rules: Vec<RuleAbout>,
    /// The factory's policies that hold for it, each by what it says of
    /// itself or its name: they can only take away from the rules.
    pub policies: Vec<String>,
}

/// One thing a bot may do, asks about or never does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleAbout {
    pub mode: RuleMode,
    /// `read files`, or a command's rule as it's written.
    pub what: String,
    pub is_command: bool,
    /// You allowed it on this Mac; its files don't.
    pub by_you: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleMode {
    Always,
    Ask,
    Never,
}

/// One of a bot's skills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillAbout {
    pub id: String,
    pub description: String,
    /// Its `SKILL.md` after the front matter; none if it can't be read.
    pub text: Option<String>,
}
