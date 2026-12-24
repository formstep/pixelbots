//! `automations/<name>.toml`: what starts a bot without you typing (spec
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
        let dir = format!("{}automations", crate::template::top(template));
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
                        "automation.name `{}` must match its file name",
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
mod tests {
    use super::*;
    use crate::board::Column;
    use crate::config::{Issue, load_factory};

    /// The factory with `automations/watch.toml`: `[trigger]` and, after it,
    /// `rest`.
    fn loaded(trigger: &str, rest: &str) -> Result<Automation, Vec<String>> {
        let dir = forge_testkit::temp_factory();
        let text = format!(
            "[automation]\nname = \"watch\"\n[trigger]\n{trigger}\n{}",
            if rest.is_empty() { ACTION } else { rest }
        );
        forge_testkit::write(dir.path(), "automations/watch.toml", &text);
        match load_factory(dir.path()) {
            Ok(mut factory) => Ok(factory.automations.remove("watch").expect("it's there")),
            Err(issues) => Err(issues.into_iter().map(|i: Issue| i.message).collect()),
        }
    }

    const ACTION: &str = "[action]\nbot = \"developer\"\ninstruction = \"Look at it.\"\n";

    /// An automation runs as the versions you trust say: one edited on disk
    /// since runs as it was, one added isn't there, and one deleted still is.
    #[test]
    fn automations_are_only_the_verified_versions() {
        use crate::config::{Verified, guarded_files, load_factory_with};
        let dir = forge_testkit::temp_factory();
        let file = |name: &str, instruction: &str| {
            format!(
                "[automation]\nname = \"{name}\"\n[trigger]\non = \"commit\"\n\
                 [action]\nbot = \"developer\"\ninstruction = \"{instruction}\"\n"
            )
        };
        forge_testkit::write(
            dir.path(),
            "automations/kept.toml",
            &file("kept", "As trusted."),
        );
        forge_testkit::write(dir.path(), "automations/gone.toml", &file("gone", "Gone."));
        let mut verified: Verified = guarded_files(dir.path())
            .keys()
            .filter_map(|rel| Some((rel.clone(), std::fs::read(dir.path().join(rel)).ok()?)))
            .collect();
        assert!(verified.contains_key("automations/kept.toml"));
        forge_testkit::write(
            dir.path(),
            "automations/kept.toml",
            &file("kept", "Edited."),
        );
        forge_testkit::write(
            dir.path(),
            "automations/added.toml",
            &file("added", "Added."),
        );
        std::fs::remove_file(dir.path().join("automations/gone.toml")).expect("deleted");
        let factory = load_factory_with(dir.path(), &verified).expect("it loads");
        let names: Vec<&str> = factory.automations.keys().map(Slug::as_str).collect();
        assert_eq!(names, ["gone", "kept"]);
        assert_eq!(factory.automations["kept"].instruction, "As trusted.");

        verified.remove("automations/kept.toml");
        let factory = load_factory_with(dir.path(), &verified).expect("it loads");
        assert!(
            !factory.automations.contains_key("kept"),
            "on disk isn't enough"
        );
    }

    fn refused(trigger: &str, rest: &str, why: &str) {
        let said = loaded(trigger, rest).expect_err(trigger).join("; ");
        assert!(said.contains(why), "{trigger} {rest}: {said}");
    }

    #[test]
    fn the_specs_example_loads() {
        let review = loaded(
            "on = \"commit\"\nbranches = [\"*\"]",
            r#"
            [action]
            bot = "developer"
            instruction = "Review the diff against the coding standards and the card's spec."
            [guards]
            once_per = "commit"
            daily_tokens = 200_000
            skip_if_author = ["lead"]
            "#,
        )
        .expect("it loads");
        assert_eq!(
            review.action,
            Action::Bot(Slug::new("developer").expect("an id"))
        );
        assert_eq!(review.guards.daily_tokens, Some(200_000));
        assert_eq!(review.guards.skip_if_author[0].as_str(), "lead");
        assert!(matches!(review.trigger, Trigger::Commit { .. }));
    }

    #[test]
    fn each_kind_of_trigger_says_what_it_takes_and_has_a_default() {
        for (toml, trigger) in [
            (
                "on = \"commit\"",
                Trigger::Commit {
                    branches: vec![Branches::new("*")],
                },
            ),
            (
                "on = \"pull_request\"",
                Trigger::PullRequest {
                    on: vec![PullEvent::Opened, PullEvent::Updated],
                },
            ),
            (
                "on = \"pull_request\"\nevents = [\"reviewed\"]",
                Trigger::PullRequest {
                    on: vec![PullEvent::Reviewed],
                },
            ),
            (
                "on = \"schedule\"\ncron = \"0 9 * * 1-5\"",
                Trigger::Schedule(Schedule::Cron("0 9 * * 1-5".parse().expect("a line"))),
            ),
            (
                "on = \"schedule\"\nat = \"2026-12-24T09:00\"",
                Trigger::Schedule(Schedule::At("2026-12-24T09:00".parse().expect("a time"))),
            ),
            (
                "on = \"error_source\"",
                Trigger::ErrorSource {
                    levels: vec![Level::Error, Level::Fatal],
                },
            ),
            (
                "on = \"card\"\ncolumn = \"review\"",
                Trigger::Card {
                    on: vec![CardEvent::Moved],
                    to: Some(ToColumn::As(Column::Review)),
                },
            ),
            (
                "on = \"run_finished\"\nbot = \"developer\"\nstatus = [\"failed\"]",
                Trigger::RunFinished {
                    bot: Some(Slug::new("developer").expect("a slug")),
                    ended: vec![RunStatus::Failed],
                },
            ),
        ] {
            assert_eq!(loaded(toml, "").expect(toml).trigger, trigger, "{toml}");
        }
    }

    #[test]
    fn a_file_that_couldnt_fire_as_written_is_refused_with_why() {
        for (trigger, rest, why) in [
            ("on = \"push\"", "", "unknown variant `push`"),
            (
                "on = \"commit\"\nbranch = \"x\"",
                "",
                "unknown field `branch`",
            ),
            ("on = \"commit\"\nbranches = []", "", "name a branch"),
            ("on = \"commit\"\nbranches = [\" \"]", "", "name a branch"),
            (
                "on = \"commit\"\ncron = \"0 9 * * *\"",
                "",
                "trigger.cron isn't for `on = \"commit\"`",
            ),
            (
                "on = \"card\"\nbranches = [\"x\"]",
                "",
                "trigger.branches isn't for `on = \"card\"`",
            ),
            ("on = \"schedule\"", "", "a cron line or one time"),
            (
                "on = \"schedule\"\ncron = \"0 9 * * *\"\nat = \"2026-12-24T09:00\"",
                "",
                "a cron line or one time",
            ),
            (
                "on = \"schedule\"\ncron = \"0 25 * * *\"",
                "",
                "trigger.cron: `25` isn't an hour",
            ),
            (
                "on = \"schedule\"\nat = \"tomorrow\"",
                "",
                "trigger.at: `tomorrow` isn't a time",
            ),
            (
                "on = \"card\"\nevents = [\"merged\"]",
                "",
                "`merged` isn't one of created, moved, assigned",
            ),
            ("on = \"card\"\nevents = []", "", "trigger.events: name one"),
            (
                "on = \"error_source\"\nlevels = []",
                "",
                "trigger.levels: name one",
            ),
            (
                "on = \"run_finished\"\nbot = \"nobody\"",
                "",
                "trigger.bot: `nobody` isn't a bot",
            ),
            (
                "on = \"run_finished\"\nstatus = [\"waiting\"]",
                "",
                "a finished run is never `waiting`",
            ),
        ] {
            refused(trigger, rest, why);
        }
    }

    /// The `prospects` board has columns of its own, any other the five.
    #[test]
    fn a_column_of_a_boards_own_is_named_with_its_project() {
        const BOARDS: &str = r#"
[[board]]
project = "prospects"
columns = [
  { name = "Found", as = "backlog" },
  { name = "Draft it", as = "ready" },
  { name = "To send", as = "in_progress" },
  { name = "Sent", as = "review" },
  { name = "Customer", as = "done" },
]
"#;
        let watching = |project: &str, column: &str| {
            let dir = forge_testkit::temp_factory();
            forge_testkit::write(dir.path(), "boards.toml", BOARDS);
            let text = format!(
                "[automation]\nname = \"watch\"\n[trigger]\non = \"card\"\n{project}\n\
                 column = \"{column}\"\n{ACTION}"
            );
            forge_testkit::write(dir.path(), "automations/watch.toml", &text);
            match load_factory(dir.path()) {
                Ok(factory) => Ok(factory.automations["watch"].trigger.clone()),
                Err(issues) => Err(issues.into_iter().map(|i| i.message).collect::<Vec<_>>()),
            }
        };
        let prospects = "project = \"prospects\"";
        let at = |to| {
            Ok(Trigger::Card {
                on: vec![CardEvent::Moved],
                to: Some(to),
            })
        };
        let sent = ColumnId::new("sent").expect("an id");
        assert_eq!(watching(prospects, "sent"), at(ToColumn::One(sent)));
        // One of the five words is every column that acts as it, named or
        // not, on this board or any other.
        for project in [prospects, ""] {
            let done = ToColumn::As(Column::Done);
            assert_eq!(watching(project, "done"), at(done), "{project:?}");
        }
        for (project, column, why) in [
            (
                "",
                "sent",
                "`sent` isn't one of backlog, ready, in_progress, review, done; to name a board's \
                 own column, name its `project` too",
            ),
            (
                "project = \"shop\"",
                "sent",
                "the board of `shop` has no column `sent`; it has backlog, ready, in_progress",
            ),
            (
                prospects,
                "called",
                "the board of `prospects` has no column `called`; it has found, draft-it, to-send, \
                 sent, customer",
            ),
            (prospects, "To send", "`To send` can't be a column's id"),
        ] {
            let refused = watching(project, column).expect_err(why);
            assert_eq!(refused.len(), 1, "said once: {refused:?}");
            assert!(refused[0].contains(why), "{refused:?}");
        }
    }

    /// The factory with `workflows/heal.toml`, which starts from `input`,
    /// and `automations/watch.toml` on `trigger` starting it with `rest`.
    fn starting(input: &str, trigger: &str, rest: &str) -> Result<Automation, Vec<String>> {
        let look = "[[step]]\nkey = \"look\"\nkind = \"bot\"\nbot = \"developer\"\n\
                    instruction = \"Look.\"\n";
        starting_with(input, look, trigger, rest)
    }

    fn starting_with(
        input: &str,
        steps: &str,
        trigger: &str,
        rest: &str,
    ) -> Result<Automation, Vec<String>> {
        let dir = forge_testkit::temp_factory();
        let workspace = if input == "none" { "none" } else { "branch" };
        let heal = format!(
            "[workflow]\nid = \"heal\"\nversion = 1\ninput = \"{input}\"\n\
             workspace = \"{workspace}\"\n{steps}"
        );
        forge_testkit::write(dir.path(), "workflows/heal.toml", &heal);
        let text = format!(
            "[automation]\nname = \"watch\"\n[trigger]\n{trigger}\n[action]\n\
             workflow = \"heal\"\n{rest}"
        );
        forge_testkit::write(dir.path(), "automations/watch.toml", &text);
        match load_factory(dir.path()) {
            Ok(mut factory) => Ok(factory.automations.remove("watch").expect("it's there")),
            Err(issues) => Err(issues.into_iter().map(|i: Issue| i.message).collect()),
        }
    }

    /// A workflow starts from what its trigger gives, and its file says
    /// what each step does.
    #[test]
    fn an_automation_starts_a_workflow_that_starts_from_what_it_gives() {
        let heal = Action::Workflow(Slug::new("heal").expect("an id"));
        for (input, on) in [
            ("none", "on = \"schedule\"\ncron = \"0 9 * * *\""),
            ("none", "on = \"run_finished\""),
            ("card", "on = \"card\""),
            ("commit", "on = \"commit\""),
            ("commit", "on = \"pull_request\""),
            ("pull_request", "on = \"pull_request\""),
            ("incident", "on = \"error_source\""),
        ] {
            let loaded = starting(input, on, "").map(|a| (a.action, a.instruction));
            assert_eq!(
                loaded,
                Ok((heal.clone(), String::new())),
                "{input} from {on}"
            );
        }
        for (input, on, why) in [
            (
                "card",
                "on = \"commit\"",
                "`heal` starts from a card, and `on = \"commit\"` doesn't give one",
            ),
            (
                "commit",
                "on = \"card\"",
                "starts from a commit, and `on = \"card\"`",
            ),
            (
                "pull_request",
                "on = \"commit\"",
                "starts from a pull request",
            ),
            ("incident", "on = \"commit\"", "starts from an incident"),
        ] {
            let wrong = starting(input, on, "").expect_err(on);
            assert!(
                wrong.iter().any(|w| w.contains(why)),
                "{why:?} in {wrong:?}"
            );
        }
        let told = starting("none", "on = \"commit\"", "instruction = \"Fix it.\"\n");
        let wrong = told.expect_err("told");
        assert!(
            wrong
                .iter()
                .any(|w| w.contains("the workflow's file says what each step does")),
            "{wrong:?}"
        );
    }

    /// A pull request's commit may be anyone's: no automation on one starts
    /// a workflow whose check would run their code unasked. On a commit, or
    /// with only bots' steps, whose commands are ruled, it starts.
    #[test]
    fn no_pull_request_starts_a_workflow_that_runs_its_code_in_a_check() {
        let tests = "[[step]]\nkey = \"test\"\nkind = \"check\"\nrun = \"tests\"\n\
                     commands = [\"cargo test\"]\n";
        let proof = "[[step]]\nkey = \"proof\"\nkind = \"check\"\nrun = \"regression_proof\"\n\
                     commands = [\"cargo test\"]\n";
        let lint = "[[step]]\nkey = \"lint\"\nkind = \"check\"\nrun = \"glossary_lint\"\n";
        for steps in [tests, proof] {
            for input in ["pull_request", "commit"] {
                let wrong =
                    starting_with(input, steps, "on = \"pull_request\"", "").expect_err(steps);
                assert!(
                    wrong.iter().any(|w| w.contains(
                        "runs commands in a check, which `on = \"pull_request\"` would run on \
                         anyone's pull request with no ask"
                    )),
                    "{wrong:?}"
                );
            }
            starting_with("commit", steps, "on = \"commit\"", "").expect("on a commit");
        }
        starting_with("pull_request", lint, "on = \"pull_request\"", "")
            .expect("a lint reads the diff and runs nothing");
    }

    #[test]
    fn an_action_or_a_guard_that_names_nothing_real_is_refused() {
        let guards = |guards: &str| format!("{ACTION}[guards]\n{guards}\n");
        for (trigger, rest, why) in [
            (
                "on = \"commit\"",
                "[action]\ninstruction = \"x\"",
                "give it a bot or a workflow",
            ),
            (
                "on = \"commit\"",
                "[action]\nbot = \"nobody\"\ninstruction = \"x\"",
                "`nobody` isn't a bot",
            ),
            (
                "on = \"commit\"",
                "[action]\nworkflow = \"heal\"\ninstruction = \"x\"",
                "there's no workflow `heal`",
            ),
            (
                "on = \"commit\"",
                "[action]\nbot = \"developer\"\ninstruction = \" \"",
                "say what the bot should do",
            ),
            (
                "on = \"commit\"",
                &guards("once_per = \"day\""),
                "`day` isn't what `on = \"commit\"` counts by; use \"commit\"",
            ),
            (
                "on = \"card\"",
                &guards("once_per = \"commit\""),
                "use \"change\" or \"card\"",
            ),
            (
                "on = \"commit\"",
                &guards("daily_tokens = 0"),
                "daily_tokens must be at least 1",
            ),
            (
                "on = \"commit\"",
                &guards("skip_if_author = [\"nobody\"]"),
                "skip_if_author: `nobody` isn't a bot",
            ),
        ] {
            refused(trigger, rest, why);
        }
        let long = format!(
            "[action]\nbot = \"developer\"\ninstruction = \"{}\"",
            "a".repeat(20_001)
        );
        refused("on = \"commit\"", &long, "longer than 20000");
    }

    /// A bot's runs answer in the channel `[action]` names, one the
    /// factory has with the bot in it; a workflow's answer in `#all`.
    #[test]
    fn a_bot_s_runs_answer_in_a_channel_it_is_in() {
        let to = |bot: &str, channel: &str| {
            format!("[action]\nbot = \"{bot}\"\nchannel = \"{channel}\"\ninstruction = \"x\"")
        };
        for channel in ["incidents", "all"] {
            let automation = loaded("on = \"commit\"", &to("developer", channel)).expect(channel);
            assert_eq!(automation.channel.as_ref().map(Slug::as_str), Some(channel));
        }
        let mine = loaded("on = \"commit\"", ACTION).expect("its chat");
        assert_eq!(mine.channel, None);
        for (rest, why) in [
            (to("developer", "retro"), "there's no channel `retro`"),
            (
                to("lead", "incidents"),
                "`lead` isn't in the channel `incidents`",
            ),
            (
                "[action]\nworkflow = \"build\"\nchannel = \"all\"".into(),
                "give a channel only to a bot",
            ),
        ] {
            refused("on = \"commit\"", &rest, why);
        }
    }

    #[test]
    fn its_name_is_its_files() {
        let dir = forge_testkit::temp_factory();
        let text = format!("[automation]\nname = \"other\"\n[trigger]\non = \"commit\"\n{ACTION}");
        forge_testkit::write(dir.path(), "automations/watch.toml", &text);
        let issues = load_factory(dir.path()).expect_err("a name of its own");
        assert!(
            issues[0].message.contains("must match its file name"),
            "{issues:?}"
        );
    }
}
