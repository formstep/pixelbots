//! `automations/<name>.toml`: what starts a bot without you typing (spec
//! §9.1). A trusted file is checked whole when the factory loads, so an
//! automation that's there can fire.

use super::{Files, Issues, read_toml};
use crate::automation::{
    Automation, Branches, CardEvent, Guards, Level, OncePer, PullEvent, Trigger,
};
use crate::board::Column;
use crate::config::Bot;
use crate::ids::Slug;
use crate::run::RunStatus;
use crate::schedule::{Cron, Schedule};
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
    /// `card`: only one that comes into this column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<Column>,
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
    bots: &BTreeMap<Slug, Bot>,
    issues: &mut Issues,
) -> BTreeMap<Slug, Automation> {
    files
        .tomls_in(root, "automations")
        .into_iter()
        .filter_map(|name| {
            let rel = format!("automations/{name}");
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
            match check(file, bots) {
                Ok(automation) => Some((automation.name.clone(), automation)),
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
fn check(file: AutomationToml, bots: &BTreeMap<Slug, Bot>) -> Result<Automation, Vec<String>> {
    let mut wrong = Vec::new();
    let on = file.trigger.on;
    let project = file.trigger.project.clone();
    let trigger = trigger(file.trigger, bots, &mut wrong);
    let bot = match (file.action.bot, file.action.workflow) {
        (Some(bot), None) if bots.contains_key(&bot) => Some(bot),
        (Some(bot), None) => {
            wrong.push(format!("action.bot: `{bot}` isn't a bot in bots/"));
            None
        }
        (None, Some(workflow)) => {
            wrong.push(format!("action.workflow: there's no workflow `{workflow}`"));
            None
        }
        _ => {
            wrong.push("action: give it a bot or a workflow, not both".into());
            None
        }
    };
    let instruction = file.action.instruction.trim().to_string();
    if instruction.is_empty() {
        wrong.push("action.instruction: say what the bot should do".into());
    } else if instruction.chars().count() > MAX_INSTRUCTION {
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
    match (trigger, bot) {
        (Some(trigger), Some(bot)) if wrong.is_empty() => Ok(Automation {
            name: file.automation.name,
            project,
            trigger,
            bot,
            instruction,
            guards: Guards {
                once_per,
                daily_tokens: file.guards.daily_tokens,
                skip_if_author: file.guards.skip_if_author,
            },
        }),
        _ => Err(wrong),
    }
}

fn trigger(
    file: TriggerToml,
    bots: &BTreeMap<Slug, Bot>,
    wrong: &mut Vec<String>,
) -> Option<Trigger> {
    let TriggerToml {
        on,
        project: _project,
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
            to: column,
        }),
        On::RunFinished => {
            if let Some(bot) = &bot
                && !bots.contains_key(bot)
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
            skip_if_author = ["product-owner"]
            "#,
        )
        .expect("it loads");
        assert_eq!(review.bot.as_str(), "developer");
        assert_eq!(review.guards.daily_tokens, Some(200_000));
        assert_eq!(review.guards.skip_if_author[0].as_str(), "product-owner");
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
                    to: Some(Column::Review),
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
