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
    /// What it did in a word: `run`, `read`, `propose`; see [`words`].
    pub verb: String,
    /// What it acted on: the command, the path, `card` and its title.
    pub target: String,
    /// The project file it was to write, as the bot named it: by its name or
    /// its number.
    pub file: Option<String>,
    pub status: StepStatus,
}

impl ToolCall {
    /// The project file it wrote, as the bot named it.
    pub fn wrote(&self) -> Option<&str> {
        let done = self.status == StepStatus::Finished;
        self.file.as_deref().filter(|_| done)
    }
}

/// What [`words`] has before the name of a project's file.
const PROJECT_FILE: &str = "project file ";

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
            let file = target.strip_prefix(PROJECT_FILE);
            let file = file.filter(|_| called.tool == "write_kept_file");
            calls.insert(
                at,
                ToolCall {
                    seq: e.seq,
                    ts_ms: e.ts_ms,
                    verb,
                    file: file.map(|file| file.trim().to_string()),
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

/// A tool and its journal line (`read_file src/lib.rs`) as a verb and what
/// it acted on, cleaned of terminal escapes: both come from a bot. No name
/// Forge has for a tool inside shows; one it doesn't know is said as it is.
pub fn words(tool: &str, summary: &str) -> (String, String) {
    let tool = clean(tool).replace('\n', " ");
    let summary = clean(summary).replace('\n', " ");
    let on = summary
        .strip_prefix(tool.as_str())
        .map_or(summary.as_str(), str::trim_start);
    let (verb, target) = match tool.as_str() {
        // An event from before its tool was kept apart says it all itself.
        "" => ("", on.to_string()),
        "read_file" => ("read", on.to_string()),
        "list_files" => ("list", on.to_string()),
        "search_files" => ("search", on.to_string()),
        "write_file" => ("write", on.to_string()),
        "edit_file" => ("edit", on.to_string()),
        "delete_file" => ("delete", on.to_string()),
        "run_command" => ("run", on.to_string()),
        // Forged says `Export in shop` of one in another project.
        "create_card" | "create_card_in_project" => ("create", format!("card {on}")),
        "create_ready_card" => ("create", format!("Ready card {on}")),
        "comment_on_card" => ("comment", format!("on {on}")),
        "read_card_comments" => ("read", format!("comments on {on}")),
        "move_card" | "move_card_to_project" => ("move", format!("card {on}")),
        "edit_card" => ("edit", format!("card {on}")),
        "propose_project" => ("propose", format!("project {on}")),
        "change_project" => ("propose", format!("change to project {on}")),
        "read_bot" => ("read", format!("bot {on}")),
        "propose_bot" => ("propose", format!("bot {on}")),
        "change_bot" => ("propose", format!("instructions for {on}")),
        "read_skill" => ("read", format!("skill {on}")),
        // Forged says a path in the factory or a term, and nothing of the
        // list.
        "read_knowledge" if on.is_empty() => ("list", "the factory's knowledge".to_string()),
        "read_knowledge" if on.contains('/') => ("read", on.to_string()),
        "read_knowledge" => ("read", format!("term {on}")),
        "propose_skill_change" => ("propose", format!("change to skill {on}")),
        "propose_brief" => ("propose", format!("brief {on}")),
        // The journal has the glossary's path before the term.
        "propose_glossary_term" => {
            let term = on.split_once(": ").map_or(on, |(_, term)| term);
            ("propose", format!("term {term}"))
        }
        "propose_adr" => ("propose", format!("decision {on}")),
        "save_memory" => ("save", format!("memory: {on}")),
        // Forged says `5: it's wrong` of one that's dropped, and the words
        // or the number of what's looked up.
        "drop_memory" => ("drop", format!("memory {on}")),
        // `held 3, 5; wrong 7`.
        "judge_memories" => ("judge", format!("memories: {on}")),
        "find_memories" => ("find", format!("memory: {on}")),
        "leave_note" => ("leave", format!("note {on}")),
        "show_result" => ("show", format!("result: {on}")),
        "list_kept_files" => ("list", "the project's files".to_string()),
        "read_kept_file" => ("read", format!("{PROJECT_FILE}{on}")),
        "write_kept_file" => ("write", format!("{PROJECT_FILE}{on}")),
        "remove_kept_file" => ("remove", format!("{PROJECT_FILE}{on}")),
        "ask_bot" => ("ask", on.to_string()),
        "ask_you" => ("ask", format!("you {on}")),
        "factory_overview" => {
            let part = match on {
                "board" => "the boards",
                "runs" => "the runs",
                "waiting" => "what waits for you",
                "next" => "what's next",
                // The whole, or a part it hasn't.
                _ => "how the factory is",
            };
            ("read", part.to_string())
        }
        // Of a run from when bots had setups (ADR 23): no bot has it now.
        "finish_setup" => ("finish", "setup".to_string()),
        other => match other.split_once("__") {
            Some((server, tool)) => ("call", format!("{server} {tool} {on}")),
            None => ("use", format!("{other} {on}")),
        },
    };
    (verb.to_string(), target.trim_end().to_string())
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
            ("use".into(), "mcp_tool x".into())
        );
    }

    /// The names of Forge's tools are forged's, which this crate can't use:
    /// they're read from its source, so a new tool can't be forgotten here.
    fn forges_tools() -> Vec<String> {
        let source = concat!(env!("CARGO_MANIFEST_DIR"), "/../forged/src/tools/named.rs");
        let source = std::fs::read_to_string(source).expect("forged's tools");
        let many: usize = source
            .split_once("pub const ALL: [Self; ")
            .and_then(|(_, rest)| rest.split_once(']'))
            .and_then(|(many, _)| many.parse().ok())
            .expect("how many tools there are");
        let (_, names) = source
            .split_once("fn facts(self)")
            .expect("the tools' names");
        let (names, _) = names.split_once("pub fn ").expect("the next function");
        // Each tool's arm starts with its name: `=> ("read_file", …`.
        let names: Vec<String> = names
            .split("=> (")
            .skip(1)
            .filter_map(|arm| arm.split('"').nth(1))
            .map(str::to_string)
            .collect();
        assert_eq!(names.len(), many, "{names:?}");
        names
    }

    /// What `Step.words` in apps/ios says too: its test reads this
    /// (docs/spec-ios.md §8.9). Each of Forge's tools is in it, so a new one
    /// leaves the fixture behind until it's written anew, and then fails the
    /// app's test until the app has words for it.
    #[test]
    fn the_iphone_app_says_what_a_step_did_the_same() {
        let tools = forges_tools();
        // One of old runs, one of a server and one nobody knows.
        let others = ["finish_setup", "github__create__issue", "mcp_tool"];
        let named = tools
            .iter()
            .map(String::as_str)
            .chain(others)
            .map(|tool| (tool, format!("{tool} docs/A.md: a b ")));
        let odd = [
            ("", "read_file src/lib.rs"),
            ("read_card_comments", "read_card_comments #185 part 2"),
            ("list_kept_files", "list_kept_files"),
            ("read_knowledge", "read_knowledge"),
            ("read_knowledge", "read_knowledge Card's copy"),
            ("factory_overview", "factory_overview"),
            ("factory_overview", "factory_overview board"),
            ("factory_overview", "factory_overview runs"),
            ("factory_overview", "factory_overview waiting"),
            ("factory_overview", "factory_overview next"),
            ("run_command", "cargo test"),
            ("run_command", "run_command cargo\ntest"),
            ("propose_glossary_term", "propose_glossary_term Order"),
        ];
        let odd = odd.map(|(tool, summary)| (tool, summary.to_string()));
        let cases = named.chain(odd).map(|(tool, summary)| {
            let (verb, target) = words(tool, &summary);
            serde_json::json!({ "tool": tool, "summary": summary, "verb": verb, "on": target })
        });
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/phone/steps.json");
        forge_testkit::phone::fixture(file.as_ref(), &cases.collect());
    }

    #[test]
    fn a_call_reads_as_a_verb_and_what_it_acted_on() {
        for (tool, on, says) in [
            ("list_files", ".", "list ."),
            ("create_card", "Flaky test", "create card Flaky test"),
            ("create_ready_card", "Export", "create Ready card Export"),
            ("comment_on_card", "#12", "comment on #12"),
            (
                "read_card_comments",
                "#185 part 2",
                "read comments on #185 part 2",
            ),
            ("move_card", "#12 to Review", "move card #12 to Review"),
            ("edit_card", "#12", "edit card #12"),
            (
                "create_card_in_project",
                "Export in shop",
                "create card Export in shop",
            ),
            (
                "move_card_to_project",
                "#12 to shop",
                "move card #12 to shop",
            ),
            (
                "propose_project",
                "csv-export",
                "propose project csv-export",
            ),
            ("change_project", "shop", "propose change to project shop"),
            ("read_bot", "qa", "read bot qa"),
            ("propose_bot", "docs", "propose bot docs"),
            ("change_bot", "qa", "propose instructions for qa"),
            ("read_skill", "tests/SKILL.md", "read skill tests/SKILL.md"),
            ("read_knowledge", "", "list the factory's knowledge"),
            (
                "read_knowledge",
                "bots/qa/system.md",
                "read bots/qa/system.md",
            ),
            ("read_knowledge", "Card's copy", "read term Card's copy"),
            (
                "propose_glossary_term",
                "knowledge/GLOSSARY.md: Order: a purchase",
                "propose term Order: a purchase",
            ),
            ("save_memory", "uses SQLite", "save memory: uses SQLite"),
            ("drop_memory", "5: it's wrong", "drop memory 5: it's wrong"),
            (
                "judge_memories",
                "held 3, 5; wrong 7",
                "judge memories: held 3, 5; wrong 7",
            ),
            ("find_memories", "tests", "find memory: tests"),
            ("leave_note", "for qa: look", "leave note for qa: look"),
            ("show_result", "It opens", "show result: It opens"),
            ("list_kept_files", "", "list the project's files"),
            ("read_kept_file", "plan.md", "read project file plan.md"),
            ("write_kept_file", "7", "write project file 7"),
            ("remove_kept_file", "a.md", "remove project file a.md"),
            ("ask_bot", "qa: is it done?", "ask qa: is it done?"),
            ("ask_you", "about the button", "ask you about the button"),
            ("factory_overview", "", "read how the factory is"),
            ("factory_overview", "board", "read the boards"),
            ("factory_overview", "runs", "read the runs"),
            ("factory_overview", "waiting", "read what waits for you"),
            ("factory_overview", "next", "read what's next"),
            ("factory_overview", "odd", "read how the factory is"),
            ("finish_setup", "", "finish setup"),
            (
                "github__create__issue",
                r#"{"title":"x"}"#,
                r#"call github create__issue {"title":"x"}"#,
            ),
            ("odd\u{1b}[2J", "x", "use odd x"),
        ] {
            let (verb, target) = words(tool, &format!("{tool} {on}"));
            assert_eq!(format!("{verb} {target}"), says, "{tool}");
        }
    }

    #[test]
    fn each_of_forges_tools_has_a_short_verb_and_never_shows_its_name() {
        for name in forges_tools() {
            let (verb, target) = words(&name, &format!("{name} x"));
            assert!((1..=7).contains(&verb.len()), "{name}: {verb}");
            assert_ne!(verb, "use", "{name} has no verb of its own");
            assert!(!format!("{verb} {target}").contains(&name), "{name}");
        }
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
