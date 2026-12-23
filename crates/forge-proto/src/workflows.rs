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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn a_start_names_its_workflow_and_nothing_it_isnt_asked() {
        let bare: WorkflowStartParams = read(json!({ "workflow": "ship" }));
        assert_eq!(
            bare,
            WorkflowStartParams {
                factory: None,
                workflow: "ship".into(),
                project: None,
                commit: None,
                channel: None,
                card: None,
            }
        );
        on_the_wire(
            &WorkflowStartParams {
                factory: Some("acme".into()),
                workflow: "ship".into(),
                project: Some("shop".into()),
                commit: Some("4f2a91c".into()),
                channel: Some("dev".into()),
                card: Some(62),
            },
            &json!({
                "factory": "acme", "workflow": "ship", "project": "shop", "commit": "4f2a91c",
                "channel": "dev", "card": 62,
            }),
        );
        refused::<WorkflowStartParams>(json!({}));
        // What a run is allowed and how much it may spend isn't the caller's.
        for extra in ["authorization", "budget_tokens", "inputs", "automation"] {
            let mut start = json!({ "workflow": "ship" });
            start[extra] = json!("x");
            refused::<WorkflowStartParams>(start);
        }
    }

    #[test]
    fn a_run_is_asked_for_by_its_number_and_a_list_has_fifty() {
        on_the_wire(
            &WorkflowRunParams {
                factory: None,
                number: 3,
            },
            &json!({ "factory": null, "number": 3 }),
        );
        refused::<WorkflowRunParams>(json!({ "number": -1 }));
        refused::<WorkflowRunParams>(json!({ "number": 3, "id": "wf-3" }));
        let runs: WorkflowRunsParams = read(json!({}));
        assert_eq!((runs.factory, runs.limit), (None, 50));
        refused::<WorkflowRunsParams>(json!({ "status": "running" }));
    }

    #[test]
    fn a_workflow_run_carries_its_attempts() {
        let run = WorkflowRunInfo {
            number: 3,
            workflow: "ship".into(),
            version: 2,
            status: WorkflowStatus::WaitingGate,
            error: None,
            channel: "dev".into(),
            project: Some("shop".into()),
            card: Some(62),
            branch: Some("forge/ship-3".into()),
            base_sha: None,
            round: 1,
            budget_tokens: 1000,
            tokens_used: 250,
            started_at_ms: 5,
            ended_at_ms: None,
            attempts: vec![WorkflowAttempt {
                step: "build".into(),
                attempt: 2,
                round: 1,
                status: AttemptStatus::Passed,
                run: Some(152),
                error: None,
            }],
        };
        on_the_wire(
            &run,
            &json!({
                "number": 3, "workflow": "ship", "version": 2, "status": "waiting_gate",
                "error": null, "channel": "dev", "project": "shop", "card": 62,
                "branch": "forge/ship-3", "base_sha": null, "round": 1, "budget_tokens": 1000,
                "tokens_used": 250, "started_at_ms": 5, "ended_at_ms": null,
                "attempts": [{
                    "step": "build", "attempt": 2, "round": 1, "status": "passed", "run": 152,
                    "error": null,
                }],
            }),
        );
        on_the_wire(
            &WorkflowInfo {
                id: "ship".into(),
                version: 2,
                input: "A card.".into(),
                workspace: "worktree".into(),
                steps: vec!["build".into(), "review".into()],
            },
            &json!({
                "id": "ship", "version": 2, "input": "A card.", "workspace": "worktree",
                "steps": ["build", "review"],
            }),
        );
    }
}
