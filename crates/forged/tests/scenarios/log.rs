//! The log (spec §10.4): every event, tool calls included, searchable
//! through `event.query`, with secrets removed.

use crate::harness::{Daemon, bot_toml, run_to_end};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{EventQueryParams, EventRecord, method};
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
