//! `workflows/<id>.toml`: a pipeline of steps (spec §9.2, Appendix B). A
//! trusted file is checked whole when the factory loads; one with any
//! issue isn't loaded.

use super::{Files, Issues, read_toml};
use crate::command::{parse, sets_variable};
use crate::config::Bot;
use crate::ids::Slug;
use crate::workflow::{
    Action, Check, CheckName, Does, Input, MergePolicy, OnFail, OnRegression, Step, System,
    Workflow, Workspace,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// One file, as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowToml {
    pub workflow: WorkflowSection,
    #[serde(default, rename = "step")]
    pub steps: Vec<StepToml>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowSection {
    /// The file's name without `.toml`.
    pub id: Slug,
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Input>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<Workspace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_tokens: Option<u64>,
    /// Each bot and check step's, unless it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempts: Option<u32>,
}

/// `[[step]]`: one table for every kind, so a key of another kind is
/// refused by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepToml {
    pub key: Slug,
    pub kind: Kind,
    #[serde(default)]
    pub needs: Vec<Slug>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<Slug>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_fail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_regression: Option<String>,
}

str_enum!(
    /// The kinds of step (spec §9.2).
    Kind {
        Bot => "bot",
        Check => "check",
        System => "system",
    }
);

/// The most steps a workflow has.
const MAX_STEPS: usize = 50;
/// The most attempts a step has.
const MAX_ATTEMPTS: u32 = 10;
/// The longest instruction, in characters.
const MAX_INSTRUCTION: usize = 20_000;
/// The longest watch, in minutes: a day.
const MAX_WATCH: u32 = 24 * 60;

/// The factory's workflows by id; one with any issue isn't one (its
/// issues are recorded).
pub(super) fn load(
    root: &Path,
    files: Files<'_>,
    bots: &BTreeMap<Slug, Bot>,
    issues: &mut Issues,
) -> BTreeMap<Slug, Workflow> {
    files
        .tomls_in(root, "workflows")
        .into_iter()
        .filter_map(|name| {
            let rel = format!("workflows/{name}");
            let file: WorkflowToml = read_toml(root, files, &rel, issues)?;
            let stem = Path::new(&name).file_stem().unwrap_or_default();
            if *stem != *file.workflow.id.as_str() {
                let id = &file.workflow.id;
                issues.push(&rel, format!("workflow.id `{id}` must match its file name"));
                return None;
            }
            match check(file, bots) {
                Ok(workflow) => Some((workflow.id.clone(), workflow)),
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

/// The workflow a file says, or everything wrong with it.
fn check(file: WorkflowToml, bots: &BTreeMap<Slug, Bot>) -> Result<Workflow, Vec<String>> {
    let mut wrong = Vec::new();
    let head = file.workflow;
    if head.version == 0 {
        wrong.push("workflow.version must be at least 1".into());
    }
    if head.budget_tokens == Some(0) {
        wrong.push("workflow.budget_tokens must be at least 1".into());
    }
    let attempts = head.attempts.unwrap_or(3);
    if !(1..=MAX_ATTEMPTS).contains(&attempts) {
        wrong.push(format!("workflow.attempts must be 1 to {MAX_ATTEMPTS}"));
    }
    let workspace = head.workspace.unwrap_or(Workspace::Nothing);
    if file.steps.is_empty() {
        wrong.push("give it a step: [[step]]".into());
    } else if file.steps.len() > MAX_STEPS {
        wrong.push(format!("a workflow has at most {MAX_STEPS} steps"));
    }
    let mut steps: Vec<Step> = Vec::new();
    for given in file.steps {
        let at = format!("step `{}`", given.key);
        if steps.iter().any(|s| s.key == given.key) {
            wrong.push(format!("{at}: another step has this key"));
            continue;
        }
        for need in &given.needs {
            if !steps.iter().any(|s| s.key == *need) {
                wrong.push(format!(
                    "{at}: needs `{need}`, which isn't a step before it"
                ));
            }
        }
        let mut said = Said {
            at: &at,
            wrong: &mut wrong,
        };
        if let Some(does) = said.does(&given, bots, attempts, workspace, &steps) {
            steps.push(Step {
                key: given.key,
                needs: given.needs,
                does,
            });
        }
    }
    if wrong.is_empty() {
        Ok(Workflow {
            id: head.id,
            version: head.version,
            input: head.input.unwrap_or(Input::Nothing),
            workspace,
            budget_tokens: head.budget_tokens,
            steps,
        })
    } else {
        Err(wrong)
    }
}

/// Where a step's problems go, named by the step.
struct Said<'a> {
    at: &'a str,
    wrong: &'a mut Vec<String>,
}

impl Said<'_> {
    fn push(&mut self, problem: impl std::fmt::Display) {
        self.wrong.push(format!("{}: {problem}", self.at));
    }

    /// What the step does, if it says so rightly; `before` are the steps
    /// before it.
    fn does(
        &mut self,
        step: &StepToml,
        bots: &BTreeMap<Slug, Bot>,
        attempts: u32,
        workspace: Workspace,
        before: &[Step],
    ) -> Option<Does> {
        self.keys_of_its_kind(step);
        let attempts = match step.attempts {
            Some(n) if !(1..=MAX_ATTEMPTS).contains(&n) => {
                self.push(format!("attempts must be 1 to {MAX_ATTEMPTS}"));
                attempts
            }
            Some(n) => n,
            None => attempts,
        };
        match step.kind {
            Kind::Bot => self.bot(step, bots, attempts),
            Kind::Check => self.check(step, attempts, workspace, before),
            Kind::System => self.system(step, workspace, before).map(Does::System),
        }
    }

    /// Each key given is one its kind takes.
    fn keys_of_its_kind(&mut self, step: &StepToml) {
        use Kind::{Bot, Check, System};
        for (key, given, kinds) in [
            ("bot", step.bot.is_some(), &[Bot][..]),
            ("instruction", step.instruction.is_some(), &[Bot]),
            ("attempts", step.attempts.is_some(), &[Bot, Check]),
            ("run", step.run.is_some(), &[Check]),
            ("commands", step.commands.is_some(), &[Check]),
            ("on_fail", step.on_fail.is_some(), &[Check]),
            ("action", step.action.is_some(), &[System]),
            ("policy", step.policy.is_some(), &[System]),
            ("minutes", step.minutes.is_some(), &[System]),
            ("on_regression", step.on_regression.is_some(), &[System]),
        ] {
            if given && !kinds.contains(&step.kind) {
                let kind = step.kind;
                self.push(format!("`{key}` isn't for kind = \"{kind}\""));
            }
        }
    }

    fn bot(&mut self, step: &StepToml, bots: &BTreeMap<Slug, Bot>, attempts: u32) -> Option<Does> {
        let Some(bot) = step.bot.clone() else {
            self.push("name its bot: bot = \"…\"");
            return None;
        };
        if !bots.contains_key(&bot) {
            self.push(format!("`{bot}` isn't a bot in bots/"));
            return None;
        }
        let instruction = match step.instruction.as_deref().map(str::trim) {
            Some("") => {
                self.push("instruction: say what the bot should do, or leave it out");
                return None;
            }
            Some(text) if text.chars().count() > MAX_INSTRUCTION => {
                self.push(format!(
                    "instruction is longer than {MAX_INSTRUCTION} characters"
                ));
                return None;
            }
            Some(text) => text.to_string(),
            None => format!("Do the `{}` step of this workflow.", step.key),
        };
        Some(Does::Bot {
            bot,
            instruction,
            attempts,
        })
    }

    fn check(
        &mut self,
        step: &StepToml,
        attempts: u32,
        workspace: Workspace,
        before: &[Step],
    ) -> Option<Does> {
        let Some(run) = step.run.as_deref() else {
            self.push("name what it checks: run = \"…\"");
            return None;
        };
        // What it checks is the work on the run's branch, never your
        // checkout.
        if workspace != Workspace::Branch {
            self.push(format!("run = \"{run}\" needs workspace = \"branch\""));
        }
        let Some(name) = CheckName::parse(run) else {
            let all: Vec<_> = CheckName::ALL.iter().map(ToString::to_string).collect();
            self.push(format!("run: `{run}` isn't one of {}", all.join(", ")));
            return None;
        };
        let commands = step.commands.clone();
        if let Some(commands) = &commands
            && (commands.is_empty() || commands.iter().any(|c| c.trim().is_empty()))
        {
            self.push("commands: name each command");
            return None;
        }
        if let Some((command, why)) = commands
            .iter()
            .flatten()
            .find_map(|c| Some((c, unrunnable(c)?)))
        {
            self.push(format!("commands: `{command}` can't be run: {why}"));
            return None;
        }
        let check = match (name, commands) {
            (CheckName::Tests, None) => {
                self.push("`tests` needs the commands that run the tests: commands = [\"…\"]");
                return None;
            }
            (CheckName::Tests, Some(commands)) => Check::Tests { commands },
            (CheckName::RegressionProof, commands) => Check::RegressionProof { commands },
            (_, Some(_)) => {
                self.push(format!("`commands` isn't for run = \"{run}\""));
                return None;
            }
            (CheckName::GlossaryLint, None) => Check::GlossaryLint,
            (CheckName::PermissionFixtures, None) => Check::PermissionFixtures,
        };
        let on_fail = match step.on_fail.as_deref() {
            None | Some("pause") => OnFail::Pause,
            Some(said) => {
                let back = said.strip_prefix("retry:").and_then(|k| Slug::new(k).ok());
                let to_bot = |key: &Slug| {
                    before
                        .iter()
                        .any(|s| s.key == *key && matches!(s.does, Does::Bot { .. }))
                };
                match back {
                    Some(key) if to_bot(&key) => OnFail::Retry(key),
                    _ => {
                        self.push(format!(
                            "on_fail: `{said}` isn't `pause` or `retry:<a bot step before it>`"
                        ));
                        return None;
                    }
                }
            }
        };
        Some(Does::Check {
            check,
            attempts,
            on_fail,
        })
    }

    fn system(&mut self, step: &StepToml, workspace: Workspace, before: &[Step]) -> Option<System> {
        let Some(said) = step.action.as_deref() else {
            self.push("name what forged does: action = \"…\"");
            return None;
        };
        let Some(action) = Action::parse(said) else {
            let all: Vec<_> = Action::ALL.iter().map(ToString::to_string).collect();
            self.push(format!("action: `{said}` isn't one of {}", all.join(", ")));
            return None;
        };
        for (key, given, of) in [
            ("policy", step.policy.is_some(), Action::Merge),
            ("minutes", step.minutes.is_some(), Action::Watch),
            ("on_regression", step.on_regression.is_some(), Action::Watch),
        ] {
            if given && action != of {
                self.push(format!("`{key}` isn't for action = \"{action}\""));
            }
        }
        let needs_branch = matches!(
            action,
            Action::OpenPr | Action::WaitChecks | Action::Merge | Action::Revert
        );
        if needs_branch && workspace != Workspace::Branch {
            self.push(format!("`{action}` needs workspace = \"branch\""));
        }
        let had = |of: Action| {
            before
                .iter()
                .any(|s| matches!(&s.does, Does::System(x) if x.action() == of))
        };
        let after = match action {
            Action::WaitChecks | Action::Merge => Some(Action::OpenPr),
            Action::WaitDeploy | Action::Watch | Action::Revert => Some(Action::Merge),
            Action::OpenPr | Action::Approve => None,
        };
        if let Some(first) = after.filter(|first| !had(*first)) {
            self.push(format!("`{action}` needs an `{first}` step before it"));
        }
        Some(match action {
            Action::OpenPr => System::OpenPr,
            Action::WaitChecks => System::WaitChecks,
            Action::Merge => {
                let policy = step
                    .policy
                    .as_deref()
                    .map_or(Some(MergePolicy::You), MergePolicy::parse);
                let Some(policy) = policy else {
                    self.push("policy: say `you` or `auto_merge`");
                    return None;
                };
                System::Merge { policy }
            }
            Action::WaitDeploy => System::WaitDeploy,
            Action::Watch => {
                let minutes = step.minutes.unwrap_or(30);
                if !(1..=MAX_WATCH).contains(&minutes) {
                    self.push(format!("minutes must be 1 to {MAX_WATCH}"));
                }
                let given = step.on_regression.as_deref();
                let Some(on_regression) =
                    given.map_or(Some(OnRegression::Tell), OnRegression::parse)
                else {
                    self.push("on_regression: say `tell` or `revert`");
                    return None;
                };
                System::Watch {
                    minutes,
                    on_regression,
                }
            }
            Action::Revert => System::Revert,
            Action::Approve => System::Approve,
        })
    }
}

#[cfg(test)]
mod tests;

/// Why forged couldn't run a check's command, as it wouldn't run a bot's,
/// if it couldn't.
fn unrunnable(command: &str) -> Option<String> {
    let line = match parse(command) {
        Ok(line) => line,
        Err(e) => return Some(e.to_string()),
    };
    // No shell reads it.
    let mut programs = line.segments.iter().filter_map(|s| s.command().first());
    let sets = programs.any(|word| sets_variable(word));
    sets.then(|| "nothing sets a variable before a command; write `env NAME=value command`".into())
}
