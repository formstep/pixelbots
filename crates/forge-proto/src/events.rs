//! The event log on the wire (spec §10.4, §15.1): reading it with
//! `event.query`, a stored event, and the payloads clients act on, typed.
//! Other events' data stays JSON: the log shows it, nothing decides by it.

use crate::methods::default_limit;
use crate::status::StepStatus;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventQueryParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// Read forward from here, oldest first. Without it, the newest page
    /// before `before_seq` comes back (still oldest first).
    #[serde(default)]
    pub after_seq: Option<i64>,
    #[serde(default)]
    pub before_seq: Option<i64>,
    /// Only events of this kind, e.g. [`ToolCalled::KIND`].
    #[serde(default)]
    pub kind: Option<String>,
    /// Only events whose kind, subject or data contain this, any case.
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// A stored event (the outbox and audit log, spec §15.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventRecord {
    pub seq: i64,
    pub factory: String,
    pub ts_ms: i64,
    /// e.g. `message.posted`, `run.started`, `run.interrupted`.
    pub kind: String,
    /// What the event is about, e.g. `run:152` or `channel:all`.
    pub subject: String,
    pub data: Value,
}

/// A tool call a run finished, the data of a [`ToolCalled::KIND`] event:
/// the log's line for it, and what chat shows under the bot's message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCalled {
    pub run_id: String,
    /// The run's number, as in `run #152`.
    pub run: u64,
    /// The step of the run's journal it was.
    pub step: u32,
    /// e.g. `run_command`
    pub tool: String,
    /// The journal's line for it, without secrets: `run_command cargo test`.
    pub summary: String,
    /// `finished`, or `failed` when it was refused or didn't work.
    pub status: StepStatus,
}

impl ToolCalled {
    /// The kind of the event that carries one.
    pub const KIND: &'static str = "tool.called";
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_tool_call_reads_as_forged_has_always_written_it() {
        let stored = json!({
            "run_id": "r1", "run": 3, "step": 2, "tool": "run_command",
            "summary": "run_command cargo test", "status": "failed",
        });
        let called: ToolCalled = serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(called.status, StepStatus::Failed);
        assert_eq!(called.run, 3);
        assert_eq!(serde_json::to_value(&called).unwrap(), stored, "round trip");
        for bad in [
            json!({ "run_id": "r1", "run": 3, "step": 2, "tool": "t", "summary": "s",
                "status": "ok" }),
            json!({ "run_id": "r1", "run": 3, "step": 2, "tool": "t", "status": "finished" }),
            json!({ "run_id": "r1", "run": -3, "step": 2, "tool": "t", "summary": "s",
                "status": "finished" }),
        ] {
            serde_json::from_value::<ToolCalled>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_query_from_before_kinds_matches_every_kind() {
        let old: EventQueryParams = serde_json::from_value(json!({ "text": "cargo" })).unwrap();
        assert_eq!(old.kind, None);
        assert_eq!(old.limit, 50);
        let kind = json!({ "kind": ToolCalled::KIND, "limit": 500 });
        let params: EventQueryParams = serde_json::from_value(kind).unwrap();
        assert_eq!(params.kind.as_deref(), Some("tool.called"));
    }
}
