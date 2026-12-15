//! What bots did with their tools, to show under their messages in chat
//! (mockups `Main` and `QaChat`): read from the `tool.called` events of the
//! log and kept current from the subscription. The run's steps on the Runs
//! screen come from `run.get`, not from here.

use forge::text::clean;
use forge_proto::EventRecord;
use std::collections::HashMap;

/// The most tool calls kept per run; older ones fall off.
const KEEP: usize = 200;

/// One finished tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    seq: i64,
    pub ts_ms: i64,
    /// What it did in a word: `run`, `read`, `write`, `delete`, or the
    /// tool's own name; empty if the event names no tool.
    pub verb: String,
    /// The command or the path.
    pub target: String,
    pub failed: bool,
}

/// Tool calls by the id of the run that made them, oldest first.
#[derive(Debug, Default)]
pub struct Activity {
    by_run: HashMap<String, Vec<ToolCall>>,
}

impl Activity {
    /// A `tool.called` event, from the log or as it happens; any other
    /// event, and one already taken, changes nothing.
    pub fn take(&mut self, e: &EventRecord) {
        if e.kind != "tool.called" {
            return;
        }
        let (Some(run), Some(summary)) = (e.data["run_id"].as_str(), e.data["summary"].as_str())
        else {
            return;
        };
        let calls = self.by_run.entry(run.to_string()).or_default();
        let at = calls.partition_point(|c| c.seq < e.seq);
        if calls.get(at).is_some_and(|c| c.seq == e.seq) {
            return;
        }
        let (verb, target) = words(e.data["tool"].as_str().unwrap_or_default(), summary);
        calls.insert(
            at,
            ToolCall {
                seq: e.seq,
                ts_ms: e.ts_ms,
                verb,
                target,
                failed: e.data["status"].as_str() == Some("failed"),
            },
        );
        if calls.len() > KEEP {
            calls.remove(0);
        }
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
        "write_file" => "write",
        "delete_file" => "delete",
        other => other,
    };
    (clean(verb), target)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub fn called(seq: i64, ts_ms: i64, run: &str, tool: &str, target: &str) -> EventRecord {
        EventRecord {
            seq,
            factory: "acme".into(),
            ts_ms,
            kind: "tool.called".into(),
            subject: "run:1".into(),
            data: json!({
                "run_id": run, "run": 1, "step": seq, "tool": tool,
                "summary": format!("{tool} {target}"), "status": "finished",
            }),
        }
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
        activity.take(&other);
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
        let mut failed = called(1, 10, "r1", "run_command", "\u{1b}]0;title\u{7}cargo test");
        failed.data["status"] = json!("failed");
        activity.take(&failed);
        let call = activity.between("r1", 0, None).next().unwrap();
        assert!(call.failed);
        assert_eq!(call.target, "cargo test");
        assert_eq!(
            words("mcp_tool", "mcp_tool x"),
            ("mcp_tool".into(), "x".into())
        );
    }
}
