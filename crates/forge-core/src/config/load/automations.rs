//! `routines/<name>.toml`: what starts a bot without you typing (spec
//! §9.1). A trusted file is checked whole when the factory loads, so an
//! automation that's there can fire.

use super::{Files, Issues, read_toml};
use crate::automation::{
    Action, Automation, Branches, CardEvent, Guards, Level, OncePer, PullEvent, ToColumn, Trigger,
};
use crate::board::columns::{ColumnId, Columns};
use crate::config::{ALL_CHANNEL, Board, Bot, ChannelToml};
use crate::ids::Slug;
use crate::run::RunStatus;
use crate::schedule::{Cron, Schedule};
use crate::workflow::{Input, Workflow};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// One file, as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationToml {
    #[serde(rename = "routine")]
    pub automation: AutomationSection,
    pub trigger: TriggerToml,
    pub action: ActionToml,
    #[serde(default)]
    pub guards: GuardsToml,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationSection {
    /// The file's name without `.toml`.
    pub name: Slug,
}

/// `[trigger]`: what `on` names, and the keys that kind of trigger takes.
/// One table for every kind, so a key of another kind is refused by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggerToml {
    pub on: On,
    /// The project it watches, every linked one if absent; on a schedule,
    /// the one it works in, your default one if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Slug>,
    /// `commit`: branch names, `*` for any text. Every branch if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branches: Option<Vec<String>>,
    /// `pull_request` and `card`: what happened. Without it, opened and
    /// updated, or moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<String>>,
    /// `schedule`: a cron line, in the Mac's own time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron: Option<String>,
    /// `schedule`: once, such as `2026-12-24T09:00`, in the Mac's own time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// `error_source`: error and fatal if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<Vec<Level>>,
    /// `card`: only one that comes into this column: one of the five words,
    /// for every column that acts as it, or the id of one on the board of
    /// `project`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<ColumnId>,
    /// `run_finished`: only this bot's runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<Slug>,
    /// `run_finished`: completed if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Vec<RunStatus>>,
}

str_enum!(
    /// The kinds of trigger (spec §9.1).
    On {
        Commit => "commit",
        PullRequest => "pull_request",
        Schedule => "schedule",
        ErrorSource => "error_source",
        Card => "card",
        RunFinished => "run_finished",
    }
);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionToml {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<Slug>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<Slug>,
    /// The channel the bot's runs answer in; its chat if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<Slug>,
    #[serde(default)]
    pub instruction: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct GuardsToml {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub once_per: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_tokens: Option<u64>,
    pub skip_if_author: Vec<Slug>,
}

/// The longest instruction, in characters.
const MAX_INSTRUCTION: usize = 20_000;

/// The factory's automations by name; one with any issue isn't one (its
/// issues are recorded).
pub(super) fn load(
    root: &Path,
    files: Files<'_>,
    templates: &[Slug],
    named: &Named<'_>,
    issues: &mut Issues,
) -> BTreeMap<Slug, Automation> {
    let mut all = BTreeMap::<Slug, (String, Automation)>::new();
    for template in std::iter::once(None).chain(templates.iter().map(Some)) {
        let top = crate::template::top(template);
        refuse_old_folder(root, &top, issues);
        let dir = format!("{top}routines");
        for (rel, mut automation) in in_folder(root, files, &dir, named, issues) {
            let name = automation.name.clone();
            if let Some((first, _)) = all.get(&name) {
                let suggest = template.map_or_else(String::new, |t| format!(" (`{t}-{name}`)"));
                issues.push(
                    &rel,
                    format!("automation `{name}` is also {first}: rename this one{suggest}"),
                );
                continue;
            }
            automation.template = template.cloned();
            all.insert(name, (rel, automation));
        }
    }
    all.into_iter().map(|(name, (_, a))| (name, a)).collect()
}

/// Routines were automations until schema 3. A file left in the old folder
/// is in no version in force, so it would start nothing and nobody would
/// be told: it's an issue instead.
fn refuse_old_folder(root: &Path, top: &str, issues: &mut Issues) {
    let old = format!("{top}automations");
    if !Files::Disk.tomls_in(root, &old).is_empty() {
        issues.push(
            format!("{old}/"),
            format!(
                "is called {top}routines/ since schema_version 3: move its files there, with \
                 `[routine]` for `[automation]` in each and `[routines]` for `[automations]` \
                 in forge.toml"
            ),
        );
    }
}

/// What an automation may name: the factory's bots, channels, workflows,
/// and the columns of its boards.
pub(super) struct Named<'a> {
    pub(super) bots: &'a BTreeMap<Slug, Bot>,
    pub(super) channels: &'a [ChannelToml],
    pub(super) boards: &'a [Board],
    pub(super) workflows: &'a BTreeMap<Slug, Workflow>,
}

/// The automations in the folder `dir`, each with its file.
fn in_folder(
    root: &Path,
    files: Files<'_>,
    dir: &str,
    named: &Named<'_>,
    issues: &mut Issues,
) -> Vec<(String, Automation)> {
    files
        .tomls_in(root, dir)
        .into_iter()
        .filter_map(|name| {
            let rel = format!("{dir}/{name}");
            let file: AutomationToml = read_toml(root, files, &rel, issues)?;
            let stem = Path::new(&name).file_stem().unwrap_or_default();
            if *stem != *file.automation.name.as_str() {
                issues.push(
                    &rel,
                    format!(
                        "routine.name `{}` must match its file name",
                        file.automation.name
                    ),
                );
                return None;
            }
            match check(file, named) {
                Ok(automation) => Some((rel, automation)),
                Err(found) => {
                    for problem in found {
                        issues.push(&rel, problem);
                    }
                    None
                }
            }
        })
        .collect()
}

/// The automation a file says, or everything wrong with it.
fn check(file: AutomationToml, named: &Named<'_>) -> Result<Automation, Vec<String>> {
    let (bots, workflows) = (named.bots, named.workflows);
    let mut wrong = Vec::new();
    let on = file.trigger.on;
    let project = file.trigger.project.clone();
    let trigger = trigger(file.trigger, named, &mut wrong);
    let instruction = file.action.instruction.trim().to_string();
    let channel = channel(&file.action, named.channels, &mut wrong);
    let action = action(file.action, on, bots, workflows, &mut wrong);
    if instruction.chars().count() > MAX_INSTRUCTION {
        wrong.push(format!(
            "action.instruction is longer than {MAX_INSTRUCTION} characters"
        ));
    }
    let once_per = once_per(on, file.guards.once_per.as_deref(), &mut wrong);
    if file.guards.daily_tokens == Some(0) {
        wrong.push("guards.daily_tokens must be at least 1".into());
    }
    for author in &file.guards.skip_if_author {
        if !bots.contains_key(author) {
            wrong.push(format!(
                "guards.skip_if_author: `{author}` isn't a bot in bots/"
            ));
        }
    }
    match (trigger, action) {
        (Some(trigger), Some(action)) if wrong.is_empty() => Ok(Automation {
            name: file.automation.name,
            project,
            trigger,
            action,
            channel,
            instruction,
            guards: Guards {
                once_per,
                daily_tokens: file.guards.daily_tokens,
                skip_if_author: file.guards.skip_if_author,
            },
            template: None,
        }),
        _ => Err(wrong),
    }
}

/// What `[action]` starts: a bot, told what to do, or a workflow whose
/// file says it, which starts from what the trigger `on` gives.
fn action(
    file: ActionToml,
    on: On,
    bots: &BTreeMap<Slug, Bot>,
    workflows: &BTreeMap<Slug, Workflow>,
    wrong: &mut Vec<String>,
) -> Option<Action> {
    let told = !file.instruction.trim().is_empty();
    match (file.bot, file.workflow) {
        (Some(bot), None) if !bots.contains_key(&bot) => {
            wrong.push(format!("action.bot: `{bot}` isn't a bot in bots/"));
            None
        }
        (Some(_), None) if !told => {
            wrong.push("action.instruction: say what the bot should do".into());
            None
        }
        (Some(bot), None) => Some(Action::Bot(bot)),
        (None, Some(id)) => {
            let Some(workflow) = workflows.get(&id) else {
                wrong.push(format!(
                    "action.workflow: there's no workflow `{id}` in workflows/"
                ));
                return None;
            };
            let before = wrong.len();
            if told {
                wrong.push(format!(
                    "action.instruction: the workflow's file says what each step does; leave \
                     it out for `{id}`"
                ));
            }
            if !starts(workflow.input, on) {
                wrong.push(format!(
                    "action.workflow: `{id}` starts from {}, and `on = \"{}\"` doesn't give one",
                    input_words(workflow.input),
                    on.as_str()
                ));
            }
            // Its branch starts at the pull request's commit, which may be
            // anyone's: a check would run their code here, unasked, where
            // the sandbox reads your files and reaches the network.
            if on == On::PullRequest && workflow.runs_commands() {
                wrong.push(format!(
                    "action.workflow: `{id}` runs commands in a check, which `on = \"pull_request\"` \
                     would run on anyone's pull request with no ask; start it by hand, or on a commit"
                ));
            }
            (wrong.len() == before).then_some(Action::Workflow(id))
        }
        _ => {
            wrong.push("action: give it a bot or a workflow, not both".into());
            None
        }
    }
}

/// The channel `[action]` names for its bot's runs: one the factory has,
/// with the bot in it. A workflow's runs answer in `#all`.
fn channel(file: &ActionToml, channels: &[ChannelToml], wrong: &mut Vec<String>) -> Option<Slug> {
    let name = file.channel.as_ref()?;
    let Some(bot) = &file.bot else {
        wrong.push(format!(
            "action.channel: a workflow's runs answer in #{ALL_CHANNEL}; give a channel only to a bot"
        ));
        return None;
    };
    if name.as_str() == ALL_CHANNEL {
        return Some(name.clone());
    }
    let Some(found) = channels.iter().find(|c| c.name == *name) else {
        wrong.push(format!(
            "action.channel: there's no channel `{name}` in channels.toml"
        ));
        return None;
    };
    if !found.has(bot.as_str()) {
        wrong.push(format!(
            "action.channel: `{bot}` isn't in the channel `{name}`"
        ));
        return None;
    }
    Some(name.clone())
}

/// Whether what the trigger `on` gives is what a workflow that starts
/// from `input` needs: a card from a card, a commit from a commit or a
/// pull request's newest one, and so on. One that starts from nothing
/// starts from any.
fn starts(input: Input, on: On) -> bool {
    match input {
        Input::Nothing => true,
        Input::Card => on == On::Card,
        Input::Commit => matches!(on, On::Commit | On::PullRequest),
        Input::PullRequest => on == On::PullRequest,
        Input::Incident => on == On::ErrorSource,
    }
}

fn input_words(input: Input) -> &'static str {
    match input {
        Input::Card => "a card",
        Input::Incident => "an incident",
        Input::Commit => "a commit",
        Input::PullRequest => "a pull request",
        Input::Nothing => "nothing",
    }
}

fn trigger(file: TriggerToml, names: &Named<'_>, wrong: &mut Vec<String>) -> Option<Trigger> {
    let TriggerToml {
        on,
        project,
        branches,
        events,
        cron,
        at,
        levels,
        column,
        bot,
        status,
    } = file;
    for (key, given, kinds) in [
        ("branches", branches.is_some(), &[On::Commit][..]),
        ("events", events.is_some(), &[On::PullRequest, On::Card]),
        ("cron", cron.is_some(), &[On::Schedule]),
        ("at", at.is_some(), &[On::Schedule]),
        ("levels", levels.is_some(), &[On::ErrorSource]),
        ("column", column.is_some(), &[On::Card]),
        ("bot", bot.is_some(), &[On::RunFinished]),
        ("status", status.is_some(), &[On::RunFinished]),
    ] {
        if given && !kinds.contains(&on) {
            wrong.push(format!("trigger.{key} isn't for `on = \"{on}\"`"));
        }
    }
    match on {
        On::Commit => {
            let branches = branches.unwrap_or_else(|| vec!["*".into()]);
            if branches.is_empty() || branches.iter().any(|b| b.trim().is_empty()) {
                wrong.push("trigger.branches: name a branch, or leave it out for all".into());
            }
            Some(Trigger::Commit {
                branches: branches.into_iter().map(Branches::new).collect(),
            })
        }
        On::PullRequest => Some(Trigger::PullRequest {
            on: named(events, PullEvent::ALL, PullEvent::parse, wrong)
                .unwrap_or_else(|| vec![PullEvent::Opened, PullEvent::Updated]),
        }),
        On::Schedule => schedule(cron, at, wrong).map(Trigger::Schedule),
        On::ErrorSource => Some(Trigger::ErrorSource {
            levels: some_of("levels", levels, wrong)
                .unwrap_or_else(|| vec![Level::Error, Level::Fatal]),
        }),
        On::Card => Some(Trigger::Card {
            on: named(events, CardEvent::ALL, CardEvent::parse, wrong)
                .unwrap_or_else(|| vec![CardEvent::Moved]),
            to: column.and_then(|id| to_column(id, project.as_ref(), names.boards, wrong)),
        }),
        On::RunFinished => {
            if let Some(bot) = &bot
                && !names.bots.contains_key(bot)
            {
                wrong.push(format!("trigger.bot: `{bot}` isn't a bot in bots/"));
            }
            let ended = some_of("status", status, wrong);
            if let Some(status) = ended.iter().flatten().find(|s| !s.is_terminal()) {
                wrong.push(format!(
                    "trigger.status: a finished run is never `{status}`"
                ));
            }
            Some(Trigger::RunFinished {
                bot,
                ended: ended.unwrap_or_else(|| vec![RunStatus::Completed]),
            })
        }
    }
}

/// `trigger.column`: one of the five words, or a column that's on the board
/// of the trigger's project, so one that's renamed away is said and not
/// waited for.
fn to_column(
    id: ColumnId,
    project: Option<&Slug>,
    boards: &[Board],
    wrong: &mut Vec<String>,
) -> Option<ToColumn> {
    if let Some(column) = id.word() {
        return Some(ToColumn::As(column));
    }
    let Some(project) = project else {
        wrong.push(format!(
            "trigger.column: `{id}` isn't one of {}; to name a board's own column, name its \
             `project` too",
            Columns::five().ids()
        ));
        return None;
    };
    let columns = Board::columns_of(boards, Some(project.as_str()));
    if columns.get(id.as_str()).is_none() {
        wrong.push(format!(
            "trigger.column: the board of `{project}` has no column `{id}`; it has {}",
            columns.ids()
        ));
        return None;
    }
    Some(ToColumn::One(id))
}

fn schedule(cron: Option<String>, at: Option<String>, wrong: &mut Vec<String>) -> Option<Schedule> {
    match (cron, at) {
        (Some(line), None) => match line.parse::<Cron>() {
            Ok(cron) => return Some(Schedule::Cron(cron)),
            Err(e) => wrong.push(format!("trigger.cron: {e}")),
        },
        (None, Some(at)) => match at.parse() {
            Ok(time) => return Some(Schedule::At(time)),
            Err(_not_a_time) => wrong.push(format!(
                "trigger.at: `{at}` isn't a time like `2026-12-24T09:00`"
            )),
        },
        _ => wrong.push("trigger: a schedule has a cron line or one time (at)".into()),
    }
    None
}

/// A list that names something if it's there.
fn some_of<T>(key: &str, given: Option<Vec<T>>, wrong: &mut Vec<String>) -> Option<Vec<T>> {
    if given.as_ref().is_some_and(Vec::is_empty) {
        wrong.push(format!("trigger.{key}: name one, or leave it out"));
    }
    given
}

/// `events`, each one of its trigger's own.
fn named<T: Copy + std::fmt::Display>(
    given: Option<Vec<String>>,
    all: &[T],
    parse: fn(&str) -> Option<T>,
    wrong: &mut Vec<String>,
) -> Option<Vec<T>> {
    let given = some_of("events", given, wrong)?;
    let mut events = Vec::new();
    for name in &given {
        if let Some(event) = parse(name) {
            events.push(event);
        } else {
            let all: Vec<String> = all.iter().map(ToString::to_string).collect();
            wrong.push(format!(
                "trigger.events: `{name}` isn't one of {}",
                all.join(", ")
            ));
        }
    }
    Some(events)
}

/// `guards.once_per`, by the names its trigger gives its events.
fn once_per(on: On, given: Option<&str>, wrong: &mut Vec<String>) -> OncePer {
    let names: &[(&str, OncePer)] = match on {
        On::Commit => &[("commit", OncePer::Event)],
        On::PullRequest => &[("head", OncePer::Event), ("pull_request", OncePer::Subject)],
        On::Schedule => &[("time", OncePer::Event)],
        On::ErrorSource => &[("issue", OncePer::Event)],
        On::Card => &[("change", OncePer::Event), ("card", OncePer::Subject)],
        On::RunFinished => &[("run", OncePer::Event)],
    };
    let Some(given) = given else {
        return OncePer::default();
    };
    let found = names.iter().find(|(name, _)| *name == given);
    found.map_or_else(
        || {
            let names: Vec<String> = names.iter().map(|(n, _)| format!("\"{n}\"")).collect();
            wrong.push(format!(
                "guards.once_per: `{given}` isn't what `on = \"{on}\"` counts by; use {}",
                names.join(" or ")
            ));
            OncePer::default()
        },
        |(_, once)| *once,
    )
}

#[cfg(test)]
mod tests;
