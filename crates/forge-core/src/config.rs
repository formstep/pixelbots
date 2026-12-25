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
mod narrowing;
mod read;
mod schema;
mod skills;
mod team;

pub use boards::left_boards;
pub use channels::{
    Added, ChangeError, Changed, ChannelChange, MAX_INSTRUCTIONS, NewChannelError, Removed,
    add_channel, change_channel, remove_channel,
};
pub use duration::parse_duration;
pub use grants::{GrantError, grant_in_bot_toml};
pub use guarded::{Found, MAX_GUARDED, guarded_files, is_guarded, read_guarded};
pub use load::mcp::{Auth, Instances, McpServer, Reach, ServerToml, ServersToml};
pub use load::routines::{ActionToml, GuardsToml, On, RoutineSection, RoutineToml, TriggerToml};
pub use load::workflows::{StepToml, WorkflowSection, WorkflowToml};
pub use load::{Verified, load_factory, load_factory_with};
pub use narrowing::{narrowed, taken as narrowing_taken, widenings};
pub use read::{Unread, read_bytes, read_text};
pub use schema::{
    AutoMerge, BoardModes, BotBudgets, BotSection, BotToml, Budgets, ChannelToml, ChannelsToml,
    ChatSection, CommandRuleToml, ContextSection, Defaults, FactorySection, FileModes, FilePerms,
    ForgeToml, GitPerms, McpRuleToml, ModelSection, PermissionsSection, PolicyToml,
    RoutinesSection, Sandbox, SetupSection,
};
pub use skills::{MAX_DESCRIPTION, MAX_SKILL, Skill, SkillError, front_matter, read_skill};
pub use team::Team;

use crate::board::BoardAction;
use crate::board::columns::Columns;
use crate::chat::Place;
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

/// The channel every bot is in (spec §6.1); a factory has it whether its
/// `channels.toml` lists it or not, and it lists no members.
pub const ALL_CHANNEL: &str = "all";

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
}

impl Factory {
    pub fn id(&self) -> &Slug {
        &self.forge.factory.id
    }

    pub fn channel(&self, name: &str) -> Option<&ChannelToml> {
        self.channels.iter().find(|c| c.name.as_str() == name)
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

    /// Its bots, with the one that leads them.
    pub fn team(&self) -> Team<'_> {
        Team::of(Some(&self.forge), &self.bots)
    }

    /// Whether `bot` reads the messages of the place called `name` when it's
    /// asked there (spec §6.2): a channel that lists no members has every
    /// bot, any other those it lists and the lead, a bot's chat only its
    /// bot, a card whichever bot is asked on it, and what's no place of the
    /// factory's none.
    pub fn is_member(&self, bot: &str, name: &str) -> bool {
        match Place::read(name) {
            Some(Place::Bot(owner)) => owner == bot,
            Some(Place::Card(_)) => self.bots.contains_key(bot),
            Some(Place::Channel(name)) => self
                .channel(name)
                .is_some_and(|c| self.team().is_in(c, bot)),
            None => false,
        }
    }

    /// The bot that answers a message of yours in the chat called `name`
    /// that names none (spec §6.2): the bot itself in its own chat; in a
    /// shared channel the default bot it names, else the factory's lead.
    /// None in a factory with neither. On a card it depends on the card:
    /// [`answers_on_card`](crate::chat::answers_on_card).
    pub fn default_bot_for(&self, name: &str) -> Option<&Slug> {
        match Place::read(name)? {
            Place::Bot(bot) => self.bots.get_key_value(bot).map(|(id, _)| id),
            Place::Channel(name) => self.team().answers_in(self.channel(name)?),
            Place::Card(_) => None,
        }
    }

    /// The bots that read `channel` (spec §6.2): its members and the lead,
    /// every bot when it lists none, or the bot of a bot chat.
    pub fn members_of(&self, channel: &str) -> Vec<&Slug> {
        self.bots
            .keys()
            .filter(|bot| self.is_member(bot.as_str(), channel))
            .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bots_are_in_the_channels_that_list_them_or_list_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let write = |rel: &str, text: &str| {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "forge.toml",
            "[factory]\nid = \"acme\"\nname = \"ACME\"\nschema_version = 3\n",
        );
        for bot in ["ops", "qa"] {
            write(
                &format!("bots/{bot}/bot.toml"),
                &format!("[bot]\nid = \"{bot}\"\nname = \"{bot}\"\n"),
            );
            write(&format!("bots/{bot}/system.md"), "x");
        }
        write(
            "channels.toml",
            "[[channel]]\nname = \"incidents\"\nmembers = [\"ops\"]\ndefault_bot = \"ops\"\n",
        );
        let f = load_factory(dir.path()).unwrap();
        assert!(f.is_member("ops", "all") && f.is_member("qa", "all"));
        assert!(f.is_member("ops", "incidents"));
        assert!(!f.is_member("qa", "incidents"));
        assert!(f.is_member("qa", "@qa"));
        assert!(
            !f.is_member("ops", "@qa"),
            "a bot's chat is its bot's alone"
        );
        assert!(!f.is_member("ops", "retro"), "a channel there isn't");
        assert!(f.is_member("ops", "#80"), "asked on a card, it reads it");
        assert!(!f.is_member("ghost", "#80") && !f.is_member("ops", "#80x"));

        // #all is every bot's: one that lists some is refused.
        write(
            "channels.toml",
            "[[channel]]\nname = \"all\"\nmembers = [\"ops\"]\n",
        );
        let issues = load_factory(dir.path()).unwrap_err();
        assert!(
            issues
                .iter()
                .any(|i| i.file == "channels.toml" && i.message.starts_with("#all is every bot's")),
            "{issues:?}"
        );
    }
}
