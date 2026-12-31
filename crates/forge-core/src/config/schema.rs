//! The files of a factory repository, exactly as written on disk (spec §4).
//!
//! These types only describe shapes; cross-file rules (the default bot
//! exists, a skill folder exists) are checked in `load`. Unknown keys are
//! errors everywhere.

use crate::ids::Slug;
use crate::permissions::{BotsRule, Mode, ProjectsRule};
use crate::run::RunMode;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- forge.toml

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForgeToml {
    pub factory: FactorySection,
    #[serde(default)]
    pub defaults: Defaults,
    #[serde(default)]
    pub budgets: Budgets,
    #[serde(default)]
    pub chat: ChatSection,
    #[serde(default)]
    pub routines: RoutinesSection,
    #[serde(default)]
    pub auto_merge: AutoMerge,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactorySection {
    pub id: Slug,
    pub name: String,
    pub schema_version: u32,
    #[serde(default)]
    pub minimum_forge_version: Option<String>,
}

/// What bots run with unless they say otherwise. Bots run in Claude Code
/// on your subscription (ADR 0006); without a model named, Claude Code's
/// own default is used.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Defaults {
    /// A model Claude Code knows, e.g. `sonnet`, `opus` or a full model id.
    pub model: Option<String>,
    /// How hard the model thinks; without it, Claude Code's own default.
    pub effort: Option<Effort>,
}

/// How hard a bot's model thinks in Claude Code. Only its own levels: the
/// value goes on `claude`'s command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    /// Its name in `forge.toml` and in Claude Code.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Budgets {
    pub max_concurrent_runs: u32,
    pub run_tokens: u64,
    pub run_tool_calls: u32,
    /// For example `"45m"`, `"90s"`, `"2h"`.
    pub run_wall_time: String,
    /// How long one tool call may take before it's stopped.
    pub tool_timeout: String,
    pub daily_tokens: u64,
}

impl Default for Budgets {
    fn default() -> Self {
        Self {
            max_concurrent_runs: 4,
            run_tokens: 400_000,
            run_tool_calls: 150,
            run_wall_time: "45m".into(),
            tool_timeout: "10m".into(),
            daily_tokens: 3_000_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChatSection {
    /// The factory's lead (spec §6.1): in every project, and who a message
    /// of yours that names no bot is for. The bot `lead` if absent.
    pub default_bot: Option<Slug>,
    /// Whether the lead reports changed work without being asked (§6.1).
    pub reports: bool,
    /// Report starts per factory per UTC day. Zero permits none.
    pub reports_per_day: u32,
}

impl Default for ChatSection {
    fn default() -> Self {
        Self {
            default_bot: None,
            reports: true,
            reports_per_day: 8,
        }
    }
}

impl ChatSection {
    /// Whether the lead reports at all: they're on, and a day has some.
    pub fn has_reports(&self) -> bool {
        self.reports && self.reports_per_day > 0
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RoutinesSection {
    /// The one daemon that runs routines and workflows (spec §9.1).
    pub host: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AutoMerge {
    pub enabled: bool,
    pub after_human_merges: u32,
    pub max_files: u32,
    pub max_lines: u32,
    pub max_per_day: u32,
    pub never_paths: Vec<String>,
}

impl Default for AutoMerge {
    fn default() -> Self {
        Self {
            enabled: false,
            after_human_merges: 3,
            max_files: 5,
            max_lines: 200,
            max_per_day: 1,
            never_paths: Vec::new(),
        }
    }
}

// ------------------------------------------------------------------ bot.toml

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotToml {
    pub bot: BotSection,
    #[serde(default)]
    pub model: ModelSection,
    #[serde(default)]
    pub context: ContextSection,
    /// Ignored: bots have no setup interview any more (ADR 51). A `bot.toml`
    /// from before that loads, and [`super::Factory::ignored`] says so.
    #[serde(default, rename = "setup", skip_serializing)]
    pub(super) legacy_setup: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    pub permissions: PermissionsSection,
    /// This bot's own run budgets, in place of `forge.toml`'s (spec §7.3).
    #[serde(default)]
    pub budgets: BotBudgets,
}

impl BotToml {
    /// Whether it still has the `[setup]` that's ignored.
    pub(super) fn has_setup(&self) -> bool {
        self.legacy_setup.is_some()
    }
}

/// A bot's run budgets; what's left out comes from `forge.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BotBudgets {
    pub tokens: Option<u64>,
    pub tool_calls: Option<u32>,
    /// For example `"45m"`.
    pub wall_time: Option<String>,
    pub tool_timeout: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotSection {
    pub id: Slug,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Ignored: a bot's avatar is a face that forged picks (spec §17.4). A
    /// `bot.toml` from before that may still give one; it loads.
    #[serde(default, rename = "avatar", skip_serializing)]
    legacy_avatar: Option<serde::de::IgnoredAny>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ModelSection {
    /// A model Claude Code knows; else the factory's default.
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ContextSection {
    pub system_prompt: String,
    pub skills: Vec<Slug>,
    /// Opt-in shared knowledge, e.g. `["glossary"]`.
    pub knowledge: Vec<String>,
}

impl Default for ContextSection {
    fn default() -> Self {
        Self {
            system_prompt: "system.md".into(),
            skills: Vec::new(),
            knowledge: Vec::new(),
        }
    }
}

/// Which of a bot's runs have their commands in the macOS sandbox (spec
/// §8.6; an open decision, §21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sandbox {
    /// Those nobody sits in front of.
    #[default]
    Automated,
    Always,
    Never,
}

impl Sandbox {
    /// Whether the commands of a run of `mode` run in the sandbox.
    pub fn holds(self, mode: RunMode) -> bool {
        match self {
            Self::Automated => mode != RunMode::Interactive,
            Self::Always => true,
            Self::Never => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PermissionsSection {
    /// Environment variables passed to commands; nothing else is inherited.
    pub env: Vec<String>,
    pub sandbox: Sandbox,
    pub commands: Vec<CommandRuleToml>,
    pub mcp: Vec<McpRuleToml>,
    /// Secrets given to some of the bot's commands, never to the bot
    /// (spec §16.2).
    pub secrets: Vec<crate::secret::SecretGrantToml>,
    pub files: FilePerms,
    pub git: GitPerms,
    /// What the bot may do on the board; an action left out is asked about.
    pub board: BoardModes,
    /// Whether the bot may propose projects and change them; never if left
    /// out, and never without your yes to each.
    pub projects: ProjectsRule,
    /// Whether the bot may propose a bot, or new instructions for one: as
    /// `projects`.
    pub bots: BotsRule,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandRuleToml {
    pub rule: String,
    pub mode: Mode,
}

/// A rule for an MCP server's tools; with no `tools`, it covers every
/// tool the server has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpRuleToml {
    pub server: Slug,
    #[serde(default)]
    pub tools: Vec<String>,
    pub mode: Mode,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct FilePerms {
    pub read: Mode,
    pub write: Mode,
    pub delete: Mode,
}

impl FilePerms {
    /// The mode for one kind of file access.
    pub fn mode(&self, op: crate::run::FileOp) -> Mode {
        match op {
            crate::run::FileOp::Read => self.read,
            crate::run::FileOp::Write => self.write,
            crate::run::FileOp::Delete => self.delete,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct GitPerms {
    pub read: Mode,
    pub write: Mode,
    pub push: Mode,
    /// Git hooks are off for bots unless turned on here.
    pub hooks: Mode,
}

impl Default for GitPerms {
    fn default() -> Self {
        Self {
            read: Mode::Ask,
            write: Mode::Ask,
            push: Mode::Ask,
            hooks: Mode::Never,
        }
    }
}

/// File modes that may each be left out (policies and grants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct FileModes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete: Option<Mode>,
}

impl FileModes {
    pub fn get(&self, op: crate::run::FileOp) -> Option<Mode> {
        match op {
            crate::run::FileOp::Read => self.read,
            crate::run::FileOp::Write => self.write,
            crate::run::FileOp::Delete => self.delete,
        }
    }
}

/// Board modes, one per action, each may be left out (`bot.toml`,
/// policies and grants): `board = { create_card = "ask", comment = "always" }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BoardModes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub create_card: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready_card: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub move_card: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit_card: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub propose_brief: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub propose_glossary_term: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub propose_adr: Option<Mode>,
}

impl BoardModes {
    pub fn get(&self, action: crate::board::BoardAction) -> Option<Mode> {
        match action {
            crate::board::BoardAction::CreateCard => self.create_card,
            crate::board::BoardAction::Comment => self.comment,
            crate::board::BoardAction::ReadyCard => self.ready_card,
            crate::board::BoardAction::MoveCard => self.move_card,
            crate::board::BoardAction::EditCard => self.edit_card,
            crate::board::BoardAction::ProposeBrief => self.propose_brief,
            crate::board::BoardAction::ProposeGlossaryTerm => self.propose_glossary_term,
            crate::board::BoardAction::ProposeAdr => self.propose_adr,
        }
    }
}

// ---------------------------------------------------------- policies/*.toml

/// `policies/<name>.toml`: factory-wide ceilings (spec §4, §8.3). A policy
/// only caps: its rules are `ask` or `never`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyToml {
    #[serde(default)]
    pub description: String,
    /// The bots it applies to; empty means every bot.
    #[serde(default)]
    pub bots: Vec<Slug>,
    #[serde(default)]
    pub commands: Vec<CommandRuleToml>,
    #[serde(default)]
    pub files: FileModes,
    #[serde(default)]
    pub board: BoardModes,
    /// Caps on MCP servers' tools: `[{ server = "github", mode = "ask" }]`.
    #[serde(default)]
    pub mcp: Vec<McpRuleToml>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_default_to_on_and_eight_starts_a_day() {
        let chat: ChatSection = toml::from_str("").unwrap();
        let value = serde_json::to_value(chat).unwrap();
        assert_eq!(value["reports"], true);
        assert_eq!(value["reports_per_day"], 8);
    }

    #[test]
    fn reports_can_be_switched_off_or_given_a_different_bound() {
        for (text, enabled, per_day) in [
            ("reports = false", false, 8),
            ("reports_per_day = 0", true, 0),
            ("reports = true\nreports_per_day = 3", true, 3),
        ] {
            let chat: ChatSection = toml::from_str(text).unwrap();
            let value = serde_json::to_value(chat).unwrap();
            assert_eq!(value["reports"], enabled, "{text}");
            assert_eq!(value["reports_per_day"], per_day, "{text}");
        }
    }

    #[test]
    fn report_settings_refuse_misspellings_and_wrong_types() {
        for refused in [
            "report = false",
            "reports_per_days = 3",
            "reports = 0",
            "reports = \"false\"",
            "reports_per_day = -1",
            "reports_per_day = 1.5",
            "reports_per_day = 4294967296",
        ] {
            toml::from_str::<ChatSection>(refused).expect_err(refused);
        }
    }

    #[test]
    fn a_bots_board_rules_name_only_the_board_actions() {
        let bot = |permissions: &str| {
            toml::from_str::<BotToml>(&format!(
                "[bot]\nid = \"qa\"\nname = \"QA\"\n[permissions]\n{permissions}"
            ))
        };
        let read = bot(
            "board = { create_card = \"never\", comment = \"always\", move_card = \"always\", \
             edit_card = \"ask\" }",
        )
        .expect("each action");
        assert_eq!(
            read.permissions.board,
            BoardModes {
                create_card: Some(Mode::Never),
                comment: Some(Mode::Always),
                ready_card: None,
                move_card: Some(Mode::Always),
                edit_card: Some(Mode::Ask),
                propose_brief: None,
                propose_glossary_term: None,
                propose_adr: None,
            }
        );
        assert_eq!(
            bot("").expect("none").permissions.board,
            BoardModes::default(),
            "left out: asked about"
        );
        assert_eq!(bot("").unwrap().permissions.projects, ProjectsRule::Never);
        let asks = bot("projects = \"ask\"").expect("its one rule");
        assert_eq!(asks.permissions.projects, ProjectsRule::Ask);
        assert_eq!(asks.permissions.bots, BotsRule::Never, "a rule of its own");
        let asks = bot("bots = \"ask\"").expect("its one rule");
        assert_eq!(asks.permissions.bots, BotsRule::Ask);
        assert_eq!(asks.permissions.projects, ProjectsRule::Never);
        for refused in [
            "bots = \"always\"",
            "bots = \"sometimes\"",
            "bots = [\"qa\"]",
            "board = { bots = \"ask\" }",
            "projects = \"always\"",
            "projects = \"sometimes\"",
            "board = { projects = \"ask\" }",
            "board = { move = \"always\" }",
            "board = { assign = \"always\" }",
            "board = { comment = \"sometimes\" }",
            "board = { create_card = \"always\", glossary = \"always\" }",
        ] {
            let why = bot(refused).expect_err(refused).to_string();
            assert!(
                ["unknown field", "unknown variant", "wanted string"]
                    .iter()
                    .any(|said| why.contains(said)),
                "{refused}: {why}"
            );
        }
    }
}
