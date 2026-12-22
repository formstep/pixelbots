//! `automation.*`: what starts bots without you typing (spec §9.1), as the
//! Runs screen's automations tab and `forge automation` show it, and
//! switching it on and off on this Mac. Yours alone: a bot's session can't
//! call them.

use crate::RunSummary;
use crate::status::{AutomationSwitch, FireOutcome, RunStatus, TriggerKind, WorkflowStatus};
use serde::{Deserialize, Serialize};

/// One of the factory's automations, by its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub name: String,
}

/// `automation.history`: what last happened to one, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationHistoryParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub name: String,
    pub limit: u32,
}

/// `automation.list`'s reply: the factory's automations, and whether this
/// Mac runs them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationList {
    /// The Mac the factory says runs them (`[automations] host`).
    pub host: Option<String>,
    /// Whether that's this one.
    pub here: bool,
    /// This Mac's name, to say so in `forge.toml`.
    pub this_mac: Option<String>,
    /// When you paused them all; none while they run.
    pub paused_at_ms: Option<i64>,
    pub automations: Vec<AutomationInfo>,
}

/// An `automations/<name>.toml`, and how it is on this Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationInfo {
    pub name: String,
    pub on: TriggerKind,
    /// When it starts what it starts, in words.
    pub when: String,
    /// The project it watches or works in, if its file names one.
    pub project: Option<String>,
    pub action: AutomationAction,
    /// The channel its bot's runs answer in, if its file names one; its
    /// bot's chat if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// What its bot is told to do; empty for a workflow, whose file says
    /// what each step does.
    pub instruction: String,
    /// What holds it back, in words.
    pub guards: Vec<String>,
    pub switch: AutomationSwitch,
    /// What last happened to it.
    pub last: Option<AutomationFire>,
    /// When it's due next, for one on a schedule that would start here.
    pub next_ms: Option<i64>,
}

/// What an automation starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AutomationAction {
    Bot { bot: String },
    Workflow { workflow: String },
}

/// `automation.run_now`'s reply: what it started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AutomationStarted {
    Run { run: Box<RunSummary> },
    WorkflowRun { number: u64, workflow: String },
}

/// An event that was for an automation, and what came of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationFire {
    /// What happened, in words: `commit c41e7a2`.
    pub event: String,
    pub outcome: FireOutcome,
    /// The run it started, if it did.
    pub run: Option<FiredRun>,
    /// The workflow run it started, if it did.
    #[serde(default)]
    pub workflow_run: Option<FiredWorkflowRun>,
    pub fired_at_ms: i64,
}

/// A workflow run an automation started, and how it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FiredWorkflowRun {
    pub number: u64,
    pub status: WorkflowStatus,
}

/// A run an automation started, and how it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FiredRun {
    pub number: u64,
    pub status: RunStatus,
}

/// `automation.pause_all`'s reply: the runs automations started that go on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationsPaused {
    pub under_way: Vec<u64>,
    /// The workflow runs automations started that go on.
    #[serde(default)]
    pub workflow_runs: Vec<u64>,
}
