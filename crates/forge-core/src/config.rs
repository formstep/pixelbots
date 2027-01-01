//! A factory's configuration: its files on disk and the validated result.
//!
//! [`load_factory`] reads a factory folder and either returns a [`Factory`]
//! that passed every check, or every [`Issue`] it found, so `forge validate`
//! can show them all at once. This module doesn't watch files or write them;
//! the daemon decides when to reload.

mod boards;
mod channels;
mod duration;
mod grants;
mod guarded;
mod load;
mod naming;
mod narrowing;
mod read;
mod renaming;
mod said;
mod schema;
mod skills;
mod team;

pub use boards::left_boards;
pub use channels::{Made, left_channels};
pub use duration::parse_duration;
pub use grants::{GrantError, grant_in_bot_toml};
pub use guarded::{Found, MAX_GUARDED, guarded_files, is_guarded, read_guarded};
pub use load::mcp::{Auth, Instances, McpServer, Reach, ServerToml, ServersToml};
pub use load::routines::{ActionToml, GuardsToml, On, RoutineSection, RoutineToml, TriggerToml};
pub use load::workflows::{StepToml, WorkflowSection, WorkflowToml};
pub use load::{Verified, load_factory, load_factory_with};
pub use naming::NeededBy;
pub use narrowing::{narrowed, taken as narrowing_taken, widenings};
pub use read::{Unread, read_bytes, read_text};
pub use renaming::{renamed_bot_file, renamed_mentions};
pub use said::{Said, grant_said, said};
pub use schema::{
    AutoMerge, BoardModes, BotBudgets, BotSection, BotToml, Budgets, ChatSection, CommandRuleToml,
    ContextSection, Defaults, Effort, FactorySection, FileModes, FilePerms, ForgeToml, GitPerms,
    McpRuleToml, ModelSection, PermissionsSection, PolicyToml, RoutinesSection, Sandbox,
};
pub use skills::{
    CORE_SKILLS, MAX_DESCRIPTION, MAX_SKILL, Skill, SkillError, after_front_matter, builtin_skill,
    front_matter, read_skill, read_skill_without,
};
pub use team::{LEAD, Team};

use crate::board::BoardAction;
use crate::board::columns::Columns;
use crate::files::ArtifactKind;
use crate::git::GitAction;
use crate::ids::Slug;
use crate::permissions::{
    BoardRule, CommandRule, FileRule, GitRule, McpRule, RuleError, RuleSet, RuleSource,
};
use crate::routine::{Routine, ToColumn, Trigger};
use crate::run::FileOp;
use crate::secret::{SecretGrants, SecretName};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

/// Whether an environment variable's name says it holds a credential.
///
/// A part of it is `TOKEN`, `KEY`, `SECRET`, `AUTH`, `PASSWORD` and the
/// like, or it ends in one (`PGPASSWORD`); `TOKENIZERS_PARALLELISM` isn't
/// one. Bots' commands never get these from your shell (spec §16.2).
pub fn is_credential_name(name: &str) -> bool {
    const PARTS: &[&str] = &[
        "TOKEN",
        "KEY",
        "SECRET",
        "AUTH",
        "PASSWORD",
        "PASSWD",
        "CREDENTIAL",
        "CREDENTIALS",
        "APIKEY",
        "COOKIE",
        "SESSION",
    ];
    const ENDS: &[&str] = &["TOKEN", "SECRET", "PASSWORD", "PASSWD", "APIKEY"];
    let name = name.to_ascii_uppercase();
    name.split('_').any(|part| PARTS.contains(&part)) || ENDS.iter().any(|end| name.ends_with(end))
}

/// The newest factory schema this build understands.
pub const SCHEMA_VERSION: u32 = 3;

/// The knowledge a bot can list, by what `bot.toml` calls it (spec §5.2): its
/// runs are told what of that shares words with their request. None by
/// default.
pub const KNOWLEDGE_KINDS: [(&str, ArtifactKind); 3] = [
    ("glossary", ArtifactKind::Glossary),
    ("adr", ArtifactKind::Decision),
    ("briefs", ArtifactKind::Brief),
];

/// A factory that passed validation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Factory {
    #[serde(skip)]
    pub root: PathBuf,
    pub forge: ForgeToml,
    /// Which of `bots` leads them, as `forge` and they say.
    #[serde(skip)]
    lead: Slug,
    /// The installed templates, by name, sorted.
    #[serde(skip)]
    pub templates: Vec<Slug>,
    pub bots: BTreeMap<Slug, Bot>,
    /// `policies/<name>.toml`, by name.
    pub policies: BTreeMap<String, PolicyToml>,
    /// `mcp/servers.toml`'s servers, by id.
    pub mcp: BTreeMap<Slug, McpServer>,
    /// `routines/<name>.toml`, by name.
    pub routines: BTreeMap<Slug, Routine>,
    /// `workflows/<id>.toml`, by id.
    pub workflows: BTreeMap<Slug, crate::workflow::Workflow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bot {
    pub config: BotToml,
    /// The contents of the bot's instructions file.
    pub system_prompt: String,
    /// Whether that file was reached through a link when it was read: then
    /// its text may be another file's, such as a `bot.toml`'s.
    #[serde(skip)]
    pub instructions_linked: bool,
    /// The skills it lists, in that order.
    pub skills: Vec<Skill>,
    /// The installed template it's from; the factory's own if none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<Slug>,
}

impl Bot {
    /// Its folder in the factory: `bots/<id>`, or
    /// `templates/<template>/bots/<id>`.
    pub fn dir(&self) -> String {
        let top = crate::template::top(self.template.as_ref());
        format!("{top}bots/{}", self.config.bot.id)
    }

    /// Its `bot.toml`, by factory path.
    pub fn toml_path(&self) -> String {
        format!("{}/bot.toml", self.dir())
    }

    /// The file with its instructions, by factory path.
    pub fn instructions_path(&self) -> String {
        format!("{}/{}", self.dir(), self.config.context.system_prompt)
    }

    /// Whether the file its `bot.toml` calls its instructions is one that
    /// holds settings, such as that `bot.toml` itself: what it says is what
    /// a bot may do, which isn't shown or changed as its instructions are.
    pub fn instructions_are_settings(&self) -> bool {
        // In any case: a Mac's disk takes `BOT.TOML` for `bot.toml`.
        self.instructions_path().to_lowercase().ends_with(".toml")
    }

    /// Whether it lists `kind` as knowledge its runs are told of.
    pub fn lists(&self, kind: ArtifactKind) -> bool {
        let listed = &self.config.context.knowledge;
        KNOWLEDGE_KINDS
            .iter()
            .any(|(name, of)| *of == kind && listed.iter().any(|l| l == name))
    }
}

impl Factory {
    pub fn id(&self) -> &Slug {
        &self.forge.factory.id
    }

    /// The routines that wait for a card in a column its project's board
    /// hasn't, where `columns` are the boards of the projects there are:
    /// one that's renamed away is said, and not waited for.
    pub fn waits_nowhere<'a>(&self, columns: impl Fn(&Slug) -> Option<&'a Columns>) -> Vec<Issue> {
        let mut issues = Vec::new();
        for routine in self.routines.values() {
            if let Trigger::Card {
                to: Some(ToColumn::One(id)),
                ..
            } = &routine.trigger
                && let Some(project) = &routine.project
                && let Some(columns) = columns(project)
                && columns.get(id.as_str()).is_none()
            {
                let top = crate::template::top(routine.template.as_ref());
                issues.push(Issue {
                    file: format!("{top}routines/{}.toml", routine.name),
                    message: format!(
                        "trigger.column: the board of `{project}` has no column `{id}`; it has {}",
                        columns.ids()
                    ),
                });
            }
        }
        issues
    }

    /// What its files say that Forge reads no more, and what to do about
    /// it. It loads all the same.
    pub fn ignored(&self) -> Vec<Issue> {
        let with_setup = self.bots.values().filter(|b| b.config.has_setup());
        let said = with_setup.map(|bot| Issue {
            file: bot.toml_path(),
            message: "`[setup]` is ignored: bots have no setup interview any more, so you can \
                      remove it"
                .into(),
        });
        said.collect()
    }

    /// Its bots, with the one that leads them.
    pub fn team(&self) -> Team<'_> {
        Team {
            bots: &self.bots,
            lead: &self.lead,
        }
    }

    /// The secrets a bot's commands are given, from its `bot.toml`. Like
    /// its rules, a grant that doesn't parse is an error (loading reports
    /// it first).
    pub fn secret_grants(&self, bot: &Slug) -> Result<SecretGrants, RuleError> {
        let Some(b) = self.bots.get(bot) else {
            return Err(RuleError::UnknownBot(bot.to_string()));
        };
        SecretGrants::parse(&b.config.permissions.secrets)
    }

    /// Every secret the factory's bots are granted, by name, with each bot
    /// granted it and the command rules it's given to.
    pub fn secrets_named(&self) -> BTreeMap<&SecretName, Vec<(&Slug, &[String])>> {
        let mut named: BTreeMap<&SecretName, Vec<(&Slug, &[String])>> = BTreeMap::new();
        for (id, bot) in &self.bots {
            for grant in &bot.config.permissions.secrets {
                named
                    .entry(&grant.name)
                    .or_default()
                    .push((id, grant.commands.as_slice()));
            }
        }
        named
    }

    /// The factory's rules for a bot: its team rules from `bot.toml` and
    /// every policy that applies to it. Personal and run grants are added by
    /// the daemon. A rule that doesn't parse is an error, never left out: a
    /// dropped `never` would allow what it forbids (loading reports them
    /// first, so this is a factory that wasn't loaded). So is a bot the
    /// factory no longer has: no rules at all would drop its policies.
    pub fn rules_for(&self, bot: &Slug) -> Result<RuleSet, RuleError> {
        let Some(b) = self.bots.get(bot) else {
            return Err(RuleError::UnknownBot(bot.to_string()));
        };
        let mut set = bot_rules(&b.config.permissions)?;
        for policy in self.policies.values() {
            if policy.bots.is_empty() || policy.bots.contains(bot) {
                set.extend(rule_set(
                    &policy.commands,
                    policy.files,
                    policy.board,
                    RuleSource::FactoryPolicy,
                )?);
                set.mcp
                    .extend(mcp_rules(&policy.mcp, RuleSource::FactoryPolicy));
            }
        }
        Ok(set)
    }
}

/// A bot's team rules, from its `bot.toml`'s `[permissions]`, before any
/// grant or policy.
pub fn bot_rules(perms: &PermissionsSection) -> Result<RuleSet, RuleError> {
    let files = FileModes {
        read: Some(perms.files.read),
        write: Some(perms.files.write),
        delete: Some(perms.files.delete),
    };
    let mut set = rule_set(&perms.commands, files, perms.board, RuleSource::Bot)?;
    set.mcp = mcp_rules(&perms.mcp, RuleSource::Bot);
    let git = &perms.git;
    for (action, mode) in [
        (GitAction::Read, git.read),
        (GitAction::Write, git.write),
        (GitAction::Push, git.push),
    ] {
        set.git.push(GitRule {
            action,
            mode,
            source: RuleSource::Bot,
        });
    }
    set.hooks.push((git.hooks, RuleSource::Bot));
    set.projects = perms.projects;
    set.bots = perms.bots;
    Ok(set)
}

/// MCP rules from one source, as written in TOML.
fn mcp_rules(rules: &[McpRuleToml], source: RuleSource) -> Vec<McpRule> {
    rules
        .iter()
        .map(|r| McpRule {
            server: r.server.to_string(),
            tools: r.tools.clone(),
            mode: r.mode,
            source,
        })
        .collect()
}

/// Rules from one source, as written in TOML.
fn rule_set(
    commands: &[CommandRuleToml],
    files: FileModes,
    board: BoardModes,
    source: RuleSource,
) -> Result<RuleSet, RuleError> {
    Ok(RuleSet {
        commands: commands
            .iter()
            .map(|r| CommandRule::parse(&r.rule, r.mode, source))
            .collect::<Result<_, _>>()?,
        files: FileOp::ALL
            .iter()
            .filter_map(|&op| files.get(op).map(|mode| FileRule { op, mode, source }))
            .collect(),
        board: BoardAction::ALL
            .iter()
            .filter_map(|&action| {
                let mode = board.get(action)?;
                Some(BoardRule {
                    action,
                    mode,
                    source,
                })
            })
            .collect(),
        ..RuleSet::default()
    })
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
