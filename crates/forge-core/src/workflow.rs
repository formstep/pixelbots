//! Workflows: a factory's written-down pipelines of bot, check and system
//! steps (spec §9.2, Appendix B). The file's form is in
//! `config::load::workflows`; this is what it means.

use crate::ids::Slug;
use serde::{Deserialize, Serialize};

/// A workflow, as its file says once it's checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    pub id: Slug,
    pub version: u32,
    /// What a run of it starts from.
    pub input: Input,
    /// Whether its runs change code, in a worktree on a branch of their own.
    pub workspace: Workspace,
    /// What one run of it may spend; the factory's run budget if none.
    pub budget_tokens: Option<u64>,
    /// In the order they run (v1 runs one at a time).
    pub steps: Vec<Step>,
}

impl Workflow {
    /// Whether what it changes ends as a pull request.
    pub fn opens_pull_request(&self) -> bool {
        let opens = |step: &Step| step.does == Does::System(System::OpenPr);
        self.steps.iter().any(opens)
    }
}

str_enum!(
    /// What a workflow run starts from.
    Input {
        Card => "card",
        Incident => "incident",
        Commit => "commit",
        PullRequest => "pull_request",
        Nothing => "none",
    }
);

str_enum!(
    /// Where a workflow run works.
    Workspace {
        /// A worktree on its own branch, `forge/<workflow>-<n>`, made from
        /// the commit it starts from, ending as a pull request (spec §7.1).
        Branch => "branch",
        /// No folder: its steps change no code.
        Nothing => "none",
    }
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub key: Slug,
    /// The steps whose outputs it reads; each runs before it.
    pub needs: Vec<Slug>,
    pub does: Does,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Does {
    /// A bot's run, as many times as `attempts` until it passes.
    Bot {
        bot: Slug,
        instruction: String,
        attempts: u32,
    },
    /// A check forged runs itself, its pass decided by forged (spec §16.3).
    Check {
        check: Check,
        attempts: u32,
        on_fail: OnFail,
    },
    /// Something forged does itself.
    System(System),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Check {
    /// The commands pass: each exits 0, run in the worktree, sandboxed.
    Tests { commands: Vec<String> },
    /// The new test fails on the commit before the fix and passes after
    /// (heal-incident, ADR 20). `commands` run it; the new test is what
    /// the steps it needs committed. With no `commands`, it can't be done.
    RegressionProof { commands: Option<Vec<String>> },
    /// The diff uses no word the glossary says to avoid.
    GlossaryLint,
    /// A change may add permission test cases, never remove or weaken a
    /// deny case (spec §22).
    PermissionFixtures,
}

str_enum!(
    /// The checks, by the name a file gives them.
    CheckName {
        Tests => "tests",
        RegressionProof => "regression_proof",
        GlossaryLint => "glossary_lint",
        PermissionFixtures => "permission_fixtures",
    }
);

/// What a check that fails its attempts does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnFail {
    /// The workflow pauses and asks you where it's told of.
    Pause,
    /// The workflow goes back to this earlier bot step, and on from there.
    Retry(Slug),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum System {
    /// Push the branch and open its pull request.
    OpenPr,
    /// Wait for the pull request's required checks.
    WaitChecks,
    /// Merge the pull request, pinned to the commit that was checked.
    Merge {
        policy: MergePolicy,
    },
    WaitDeploy,
    /// Watch the errors for a while after the deploy.
    Watch {
        minutes: u32,
        on_regression: OnRegression,
    },
    Revert,
    /// Wait for your OK (a gate, ADR 17).
    Approve,
}

str_enum!(
    /// The system actions, by the name a file gives them.
    Action {
        OpenPr => "open_pr",
        WaitChecks => "wait_checks",
        Merge => "merge",
        WaitDeploy => "wait_deploy",
        Watch => "watch",
        Revert => "revert",
        Approve => "approve",
    }
);

str_enum!(
    /// Who merges.
    MergePolicy {
        /// You, with one key.
        You => "you",
        /// forged, when every auto-merge rule holds (spec §9.5); else you.
        AutoMerge => "auto_merge",
    }
);

str_enum!(
    /// What a regression seen while watching does.
    OnRegression {
        Tell => "tell",
        Revert => "revert",
    }
);

str_enum!(
    /// Where a workflow run is.
    WorkflowStatus {
        Running => "running",
        /// Waiting for your OK at a gate (ADR 17): only your answer moves it.
        WaitingGate => "waiting_gate",
        /// Waiting for you: a step failed its attempts.
        Paused => "paused",
        Completed => "completed",
        Failed => "failed",
        Cancelled => "cancelled",
    }
);

impl WorkflowStatus {
    /// Whether it has ended, for good.
    pub fn is_over(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

str_enum!(
    /// Where one attempt at a step is.
    AttemptStatus {
        Running => "running",
        Passed => "passed",
        Failed => "failed",
        /// You stopped its run, or said no at its gate: the workflow waits
        /// for you, and spends no attempt on it.
        Stopped => "stopped",
    }
);

impl System {
    /// What it does, by the name a file gives it.
    pub fn action(&self) -> Action {
        match self {
            Self::OpenPr => Action::OpenPr,
            Self::WaitChecks => Action::WaitChecks,
            Self::Merge { .. } => Action::Merge,
            Self::WaitDeploy => Action::WaitDeploy,
            Self::Watch { .. } => Action::Watch,
            Self::Revert => Action::Revert,
            Self::Approve => Action::Approve,
        }
    }
}

impl Workflow {
    /// Whether a step of it runs commands on its branch's code, with no
    /// ask: a check that runs tests.
    pub fn runs_commands(&self) -> bool {
        self.steps.iter().any(|s| {
            matches!(
                &s.does,
                Does::Check {
                    check: Check::Tests { .. } | Check::RegressionProof { .. },
                    ..
                }
            )
        })
    }

    /// The step called `key`.
    pub fn step(&self, key: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.key.as_str() == key)
    }

    /// The step after `key`, in the order they run.
    fn after(&self, key: &str) -> Option<&Step> {
        let at = self.steps.iter().position(|s| s.key.as_str() == key)?;
        self.steps.get(at + 1)
    }
}

impl Step {
    /// How many times it may fail before the workflow asks you, and the
    /// step a failure goes back to.
    fn on_failure(&self) -> (u32, &Slug) {
        match &self.does {
            Does::Bot { attempts, .. } => (*attempts, &self.key),
            Does::Check {
                attempts, on_fail, ..
            } => match on_fail {
                OnFail::Pause => (*attempts, &self.key),
                OnFail::Retry(back) => (*attempts, back),
            },
            Does::System(_) => (1, &self.key),
        }
    }
}

/// One attempt at a step, as far as what comes next goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tried<'a> {
    pub step: &'a str,
    /// The round of attempts it was in: each time you resume a paused
    /// workflow run, its steps get their attempts again.
    pub round: u32,
    pub status: AttemptStatus,
}

/// What a workflow run does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next<'w> {
    /// Begin attempt `attempt` at `step`.
    Start { step: &'w Step, attempt: u32 },
    /// An attempt is under way: its run goes on, or waits.
    Wait,
    /// Ask you, saying why.
    Pause(String),
    /// Every step passed.
    Done,
}

impl Workflow {
    /// What comes next for a run of it that `tried` these attempts, in the
    /// order they began, and is in round `round`. Steps run in order; one
    /// that fails goes again, or back to the step it names, until it has
    /// failed its attempts in this round, since it last passed.
    pub fn next(&self, tried: &[Tried<'_>], round: u32) -> Next<'_> {
        let start = |step| Next::Start {
            step,
            attempt: attempt_at(tried, step.key.as_str()),
        };
        let Some(last) = tried.last() else {
            return self.steps.first().map_or(Next::Done, start);
        };
        let Some(step) = self.step(last.step) else {
            return Next::Pause(format!("the workflow has no step `{}` now", last.step));
        };
        match last.status {
            AttemptStatus::Running => Next::Wait,
            AttemptStatus::Passed => self.after(last.step).map_or(Next::Done, start),
            AttemptStatus::Stopped if last.round == round => {
                Next::Pause(format!("you stopped step `{}`", last.step))
            }
            AttemptStatus::Failed | AttemptStatus::Stopped => {
                let (attempts, back) = step.on_failure();
                let failed = failed_since_it_passed(tried, last.step, round);
                if failed >= attempts {
                    return Next::Pause(format!(
                        "step `{}` failed {failed} {}",
                        last.step,
                        if failed == 1 { "time" } else { "times" }
                    ));
                }
                self.step(back.as_str()).map_or_else(
                    || Next::Pause(format!("the workflow has no step `{back}` now")),
                    start,
                )
            }
        }
    }
}

/// The number of the next attempt at `step`: one more than it has had.
fn attempt_at(tried: &[Tried<'_>], step: &str) -> u32 {
    let had = tried.iter().filter(|t| t.step == step).count();
    u32::try_from(had).unwrap_or(u32::MAX).saturating_add(1)
}

/// How many times `step` failed in `round` since it last passed.
fn failed_since_it_passed(tried: &[Tried<'_>], step: &str, round: u32) -> u32 {
    let mut failed = 0;
    for t in tried.iter().rev().filter(|t| t.step == step) {
        match t.status {
            AttemptStatus::Passed => break,
            AttemptStatus::Failed if t.round == round => failed += 1,
            _ => {}
        }
    }
    failed
}

#[cfg(test)]
mod tests;
