//! `workflow.*`: workflow runs (spec §9.2), started by you and seen with
//! their steps' attempts. Yours alone: a bot's session can't call them.

use crate::status::{AttemptStatus, WorkflowStatus};
use serde::{Deserialize, Serialize};

/// `workflow.start`: start a run of one of the factory's workflows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowStartParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// Its id: its file's name in `workflows/`.
    pub workflow: String,
    /// The linked project it works on; one that works in a branch needs
    /// one.
    #[serde(default)]
    pub project: Option<String>,
    /// The commit its branch starts from; the project's newest if none.
    #[serde(default)]
    pub commit: Option<String>,
    /// The channel it tells and asks you in; `all` if none.
    #[serde(default)]
    pub channel: Option<String>,
    /// The card it works on.
    #[serde(default)]
    pub card: Option<u64>,
}

/// `workflow.get_run`, `workflow.pause`, `workflow.resume` and
/// `workflow.cancel`: one workflow run, by its number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowRunParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub number: u64,
}

/// `workflow.runs`: the newest workflow runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowRunsParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default = "crate::methods::default_limit")]
    pub limit: u32,
}

/// One of the factory's workflows, from `workflow.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowInfo {
    pub id: String,
    pub version: u32,
    /// What starts it: `card`, `incident` or `none`.
    pub input: String,
    /// Where it works: `branch` or `none`.
    pub workspace: String,
    /// Its steps' keys, in order.
    pub steps: Vec<String>,
}

/// A workflow run, and each attempt at its steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowRunInfo {
    pub number: u64,
    pub workflow: String,
    pub version: u32,
    pub status: WorkflowStatus,
    /// Why it's paused or failed.
    pub error: Option<String>,
    pub channel: String,
    pub project: Option<String>,
    pub card: Option<u64>,
    /// Its branch, for one that works in a branch.
    pub branch: Option<String>,
    /// The commit its branch started from.
    pub base_sha: Option<String>,
    /// Each time you resume it, its steps get their attempts again.
    pub round: u32,
    pub budget_tokens: u64,
    /// The tokens its steps' runs have used.
    pub tokens_used: u64,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    /// In the order they began.
    pub attempts: Vec<WorkflowAttempt>,
}

/// One attempt at one step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowAttempt {
    pub step: String,
    pub attempt: u32,
    pub round: u32,
    pub status: AttemptStatus,
    /// The bot's run, for a bot step.
    pub run: Option<u64>,
    /// Why it failed or was stopped.
    pub error: Option<String>,
}
