//! Workflows: a factory's written-down pipelines of bot, check and system
//! steps (spec §9.2, Appendix B). The file's form is in
//! `config::load::workflows`; this is what it means.

use crate::ids::Slug;
use serde::Serialize;

/// A workflow, as its file says once it's checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub key: Slug,
    /// The steps whose outputs it reads; each runs before it.
    pub needs: Vec<Slug>,
    pub does: Does,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Check {
    /// The commands pass: each exits 0, run in the worktree, sandboxed.
    Tests { commands: Vec<String> },
    /// The new test fails on the commit before the fix and passes after
    /// (heal-incident); `commands` run the tests.
    RegressionProof { commands: Vec<String> },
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum OnFail {
    /// The workflow pauses and asks you in its channel.
    Pause,
    /// The workflow goes back to this earlier bot step, and on from there.
    Retry(Slug),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
        }
    }
}

impl Workflow {
    /// The step called `key`.
    pub fn step(&self, key: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.key.as_str() == key)
    }
}
