//! What bots did with their tools, to show under their messages in chat
//! (mockups `Main` and `QaChat`): read from the `tool.called` events of the
//! log and kept current from the subscription. The run's steps on the Runs
//! screen come from `run.get`, not from here.

use forge::text::clean;
use forge_proto::{EventQueryParams, EventRecord, StepStatus, ToolCalled};
use serde::Deserialize;
use std::collections::HashMap;

/// The most tool calls kept per run; older ones fall off.
const KEEP: usize = 200;

/// The most tool calls loaded from the log when the TUI connects.
const LOAD: u32 = 500;

/// One finished tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    seq: i64,
    pub ts_ms: i64,
    /// What it did in a word: `run`, `read`, `write`, `delete`, or the
    /// tool's own name.
    pub verb: String,
    /// The command or the path.
    pub target: String,
    pub status: StepStatus,
}

/// Tool calls by the id of the run that made them, oldest first.
#[derive(Debug, Default)]
pub struct Activity {
    by_run: HashMap<String, Vec<ToolCall>>,
}

/// The newest tool calls of the log: the page chat's activity is loaded
/// from, found by their kind.
pub fn query(factory: Option<String>) -> EventQueryParams {
    EventQueryParams {
        factory,
        after_seq: None,
        before_seq: None,
        kind: Some(ToolCalled::KIND.into()),
        text: None,
        limit: LOAD,
    }
}

impl Activity {
    /// Take a `tool.called` event, from the log or as it happens, and
    /// return the call it holds. Any other event is `None` (a daemon from
    /// before kinds could be queried sends any), and one already taken is
    /// kept once.
    pub fn take(&mut self, e: &EventRecord) -> Option<ToolCalled> {
        if e.kind != ToolCalled::KIND {
            return None;
        }
        let called = ToolCalled::deserialize(&e.data).ok()?;
        let calls = self.by_run.entry(called.run_id.clone()).or_default();
        let at = calls.partition_point(|c| c.seq < e.seq);
        if calls.get(at).is_none_or(|c| c.seq != e.seq) {
            let (verb, target) = words(&called.tool, &called.summary);
            calls.insert(
                at,
                ToolCall {
                    seq: e.seq,
                    ts_ms: e.ts_ms,
                    verb,
                    target,
                    status: called.status,
                },
            );
            if calls.len() > KEEP {
                calls.remove(0);
            }
        }
        Some(called)
    }

    /// The calls a run finished from `from_ms` on and before `until_ms`:
    /// those between one of its messages and its next.
    pub fn between(
        &self,
        run_id: &str,
        from_ms: i64,
        until_ms: Option<i64>,
    ) -> impl Iterator<Item = &ToolCall> {
        self.by_run
            .get(run_id)
            .into_iter()
            .flatten()
            .filter(move |c| c.ts_ms >= from_ms && until_ms.is_none_or(|until| c.ts_ms < until))
    }
}

/// A tool and its journal line (`read_file src/lib.rs`) as a verb and a
/// target, cleaned of terminal escapes: both come from a bot.
pub fn words(tool: &str, summary: &str) -> (String, String) {
    let summary = clean(summary).replace('\n', " ");
    let target = summary
        .strip_prefix(tool)
        .map_or(summary.as_str(), str::trim_start)
        .to_string();
    let verb = match tool {
        "run_command" => "run",
        "read_file" => "read",
        "search_files" => "search",
        "write_file" => "write",
        "edit_file" => "edit",
        "delete_file" => "delete",
        "ask_bot" => "asked",
        other => other,
    };
    (clean(verb), target)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A call of `run` that finished.
    pub fn call(run: &str, tool: &str, target: &str) -> ToolCalled {
        ToolCalled {
            run_id: run.into(),
            run: 1,
            step: 1,
            tool: tool.into(),
            summary: format!("{tool} {target}"),
            status: StepStatus::Finished,
        }
    }

    /// The event forged appends for `called`.
    pub fn event(seq: i64, ts_ms: i64, called: &ToolCalled) -> EventRecord {
        EventRecord {
            seq,
            factory: "acme".into(),
            ts_ms,
            kind: ToolCalled::KIND.into(),
            subject: format!("run:{}", called.run),
            data: serde_json::to_value(called).unwrap(),
        }
    }

    pub fn called(seq: i64, ts_ms: i64, run: &str, tool: &str, target: &str) -> EventRecord {
        event(seq, ts_ms, &call(run, tool, target))
    }

    #[test]
    fn calls_are_kept_per_run_in_order_and_once() {
        let mut activity = Activity::default();
        activity.take(&called(5, 50, "r1", "read_file", "src/lib.rs"));
        activity.take(&called(3, 30, "r1", "run_command", "cargo test"));
        activity.take(&called(5, 50, "r1", "read_file", "src/lib.rs"));
        activity.take(&called(4, 40, "r2", "read_file", "other.rs"));
        let mut other = called(6, 60, "r1", "run_command", "ls");
        other.kind = "run.completed".into();
        assert_eq!(activity.take(&other), None, "not a tool call");
        let all: Vec<(&str, &str)> = activity
            .between("r1", 0, None)
            .map(|c| (c.verb.as_str(), c.target.as_str()))
            .collect();
        assert_eq!(all, [("run", "cargo test"), ("read", "src/lib.rs")]);
    }

    #[test]
    fn calls_belong_to_the_message_before_them() {
        let mut activity = Activity::default();
        activity.take(&called(1, 10, "r1", "run_command", "cargo test"));
        activity.take(&called(2, 20, "r1", "read_file", "src/lib.rs"));
        let first: Vec<&str> = activity
            .between("r1", 5, Some(20))
            .map(|c| c.target.as_str())
            .collect();
        assert_eq!(first, ["cargo test"]);
        let second: Vec<&str> = activity
            .between("r1", 20, None)
            .map(|c| c.target.as_str())
            .collect();
        assert_eq!(second, ["src/lib.rs"]);
    }

    #[test]
    fn a_failed_call_says_so_and_escapes_never_show() {
        let mut activity = Activity::default();
        let mut failed = call("r1", "run_command", "\u{1b}]0;title\u{7}cargo test");
        failed.status = StepStatus::Failed;
        activity.take(&event(1, 10, &failed));
        let call = activity.between("r1", 0, None).next().unwrap();
        assert_eq!(call.status, StepStatus::Failed);
        assert_eq!(call.target, "cargo test");
        assert_eq!(
            words("mcp_tool", "mcp_tool x"),
            ("mcp_tool".into(), "x".into())
        );
    }

    #[test]
    fn a_call_that_doesnt_read_as_one_is_left_out() {
        let mut activity = Activity::default();
        let mut odd = called(1, 10, "r1", "run_command", "ls");
        odd.data["status"] = serde_json::json!("ok");
        assert_eq!(activity.take(&odd), None);
        assert_eq!(activity.between("r1", 0, None).count(), 0);
    }

    #[test]
    fn chat_loads_tool_calls_by_their_kind_not_by_a_search() {
        let params = query(Some("acme".into()));
        assert_eq!(params.kind.as_deref(), Some(ToolCalled::KIND));
        assert_eq!(
            params.text, None,
            "a search would match any event that mentions it"
        );
        assert_eq!(
            (params.after_seq, params.before_seq),
            (None, None),
            "the newest page"
        );
    }
}
