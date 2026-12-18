//! The log (spec §10.4): every event, tool calls included, searchable
//! through `event.query`, with secrets removed.

use crate::harness::{Daemon, bot_toml, events, run_to_end};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    EventQueryParams, EventRecord, PostResult, RunChanged, RunStatus, ShellRecordParams,
    StepStatus, ToolCalled, method,
};
use serde_json::json;

const TOKEN: &str = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";

async fn find(client: &Client, text: Option<&str>, before_seq: Option<i64>) -> Vec<EventRecord> {
    client
        .call(
            method::EVENT_QUERY,
            EventQueryParams {
                factory: None,
                after_seq: None,
                before_seq,
                kind: None,
                text: text.map(Into::into),
                limit: 3,
            },
        )
        .await
        .expect("event.query")
}

#[tokio::test(flavor = "multi_thread")]
async fn tool_calls_are_in_the_log_and_it_can_be_searched() {
    let line = format!("echo {TOKEN}");
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "run_command", &json!({ "command": line })),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\ncommands = [{ rule = \"echo …\", mode = \"always\" }]",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer echo it", "completed").await;

    let tools = find(&client, Some("TOOL.called"), None).await;
    assert_eq!(tools.len(), 1, "{tools:?}");
    let called = &tools[0];
    assert_eq!(called.subject, "run:1");
    assert_eq!(called.data["tool"], "run_command");
    assert_eq!(called.data["status"], "finished");
    let summary = called.data["summary"].as_str().unwrap();
    assert!(summary.contains("echo [redacted]"), "{summary}");

    let newest = find(&client, None, None).await;
    assert_eq!(newest.len(), 3);
    assert!(
        newest.windows(2).all(|w| w[0].seq < w[1].seq),
        "oldest first"
    );
    assert_eq!(newest[2].kind, "run.completed");
    let older = find(&client, None, Some(newest[0].seq)).await;
    assert!(older.iter().all(|e| e.seq < newest[0].seq));
    assert!(find(&client, Some("no such thing"), None).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kind_finds_its_events_and_not_words_that_mention_it() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "run_command", &json!({ "command": "echo hi" })),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\ncommands = [{ rule = \"echo …\", mode = \"always\" }]",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer echo it", "completed").await;
    // Your shell output, which mentions the kind, after the call.
    let _: PostResult = client
        .call(
            method::SHELL_RECORD,
            ShellRecordParams {
                factory: None,
                channel: "all".into(),
                command: format!("echo {}", ToolCalled::KIND),
                cwd: dir.path().display().to_string(),
                output: format!("{}\n", ToolCalled::KIND),
                exit_code: Some(0),
            },
        )
        .await
        .expect("shell.record");

    let found: Vec<EventRecord> = client
        .call(
            method::EVENT_QUERY,
            EventQueryParams {
                factory: None,
                after_seq: None,
                before_seq: None,
                kind: Some(ToolCalled::KIND.into()),
                text: None,
                limit: 500,
            },
        )
        .await
        .expect("event.query");
    let kinds: Vec<&str> = found.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, [ToolCalled::KIND], "only the call: {found:?}");
    let called: ToolCalled = serde_json::from_value(found[0].data.clone()).expect("typed");
    assert_eq!(
        (called.run, called.tool.as_str(), called.status),
        (1, "run_command", StepStatus::Finished)
    );
    assert!(called.summary.contains("echo hi"), "{}", called.summary);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runs_events_read_as_the_run_they_changed() {
    let d = Daemon::start([FakeTurn::text("Hi.")]).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer hi", "completed").await;
    let changes: Vec<RunChanged> = events(&client)
        .await
        .into_iter()
        .filter(|e| e.kind.starts_with("run."))
        .map(|e| {
            let run: RunChanged = serde_json::from_value(e.data).expect("a run");
            assert_eq!(
                e.kind,
                format!("run.{}", run.status),
                "its kind says its status"
            );
            run
        })
        .collect();
    let statuses: Vec<RunStatus> = changes.iter().map(|r| r.status).collect();
    assert_eq!(
        statuses,
        [RunStatus::Queued, RunStatus::Running, RunStatus::Completed]
    );
    assert!(
        changes
            .iter()
            .all(|r| (r.run, r.bot.as_str(), r.channel.as_str()) == (1, "developer", "all")),
        "{changes:?}"
    );
}

/// A model may call a tool by any name: the log has it without secrets,
/// cleared before it's cut, so no part of one is left at the cut.
#[tokio::test(flavor = "multi_thread")]
async fn a_tools_name_is_logged_without_secrets() {
    let name = format!("{} {TOKEN}", "a".repeat(39));
    let d = Daemon::start_with(
        [
            FakeTurn::call("", &name, &json!({})),
            FakeTurn::text("Done."),
        ],
        |_| {},
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer go", "completed").await;
    let tools = find(&client, Some("TOOL.called"), None).await;
    assert_eq!(tools.len(), 1, "{tools:?}");
    let logged = tools[0].data.to_string();
    assert!(!logged.contains("ghp_"), "{logged}");
    assert!(logged.contains("[redacted]"), "{logged}");
}
