//! A run whose Claude Code session forged stopped (spec §7.3): one Forge
//! heard nothing from is started afresh, with the message it had; one that
//! said or did anything is resumed.

use crate::harness::{
    Daemon, WAIT, file_permissions, next_event, post, resume_note, run_detail, tool_results,
};
use forge::Client;
use forge_llm::{ChatMessage, FakeTurn, Role};
use forge_proto::{Notification, RunParams, RunStatus, RunSummary, StepKind, method, notify};
use serde_json::json;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/// Makes the fake `claude` stop at a point of its session.
const HOLD: &str = "FORGE_FAKE_HOLD";

/// What you ask in these tests.
const ASKED: &str = "@developer write it down";

/// Points before a session's first event: before Claude Code saved it, and
/// after.
const UNHEARD: [&str; 2] = ["unsaved", "saved"];

/// Wait for run #1's session to stop where it's held; its pid.
async fn held(d: &Daemon, client: &Client) -> String {
    let run_id = run_detail(client, 1).await.run.id;
    let path = d.session_dir(&run_id).join("fake-claude.held");
    timeout(WAIT, async {
        loop {
            if let Ok(pid) = std::fs::read_to_string(&path)
                && pid.ends_with('\n')
            {
                return pid.trim().to_string();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the session is held")
}

/// Wait for run #1 to end, which must be well.
async fn completes(notes: &mut UnboundedReceiver<Notification>, point: &str) {
    let ended = next_event(notes, "end of run #1", |e| {
        e.subject == "run:1" && ["run.completed", "run.failed"].contains(&e.kind.as_str())
    })
    .await;
    assert_eq!(ended.kind, "run.completed", "{point}: {}", ended.data);
}

/// How often the model was given what you asked.
fn times_asked(messages: &[ChatMessage]) -> usize {
    messages
        .iter()
        .map(|m| m.content.matches(ASKED).count())
        .sum()
}

/// The model was asked once, by a session that began with what you asked
/// and knows of no other.
fn began_afresh(d: &Daemon, point: &str) {
    let requests = d.fake.requests();
    assert_eq!(requests.len(), 1, "{point}");
    let told: Vec<&ChatMessage> = requests[0]
        .messages
        .iter()
        .filter(|m| m.role != Role::System)
        .collect();
    assert_eq!(told.len(), 1, "{point}: {told:#?}");
    assert_eq!(times_asked(&requests[0].messages), 1, "{point}: {told:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_suspended_before_its_session_said_anything_starts_it_afresh() {
    for point in UNHEARD {
        let mut d = Daemon::start([FakeTurn::text("Done.")]).await;
        d.session_env = vec![(HOLD.into(), point.into())];
        d.restart().await;
        let client = d.client().await;
        post(&client, "all", ASKED).await;
        held(&d, &client).await;
        drop(client);

        d.session_env.clear();
        d.restart().await;
        let (_client, mut notes) = d.watcher().await;
        completes(&mut notes, point).await;
        began_afresh(&d, point);
    }
}

/// With the real binary, so `kill -9` is one.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_killed_before_its_session_said_anything_starts_it_afresh_when_resumed() {
    for point in UNHEARD {
        let mut d = Daemon::start([FakeTurn::text("Done.")]).await;
        d.stop().await;
        let mut forged = tokio::process::Command::new(env!("CARGO_BIN_EXE_forged"))
            .env("FORGE_HOME", d.home.path())
            .env("FORGE_CLAUDE", env!("CARGO_BIN_EXE_forge-fake-claude"))
            .env("FORGE_FAKE_MODEL", d.home.path().join("model.sock"))
            .env(HOLD, point)
            .env("FORGE_LOG", "warn")
            .stdout(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("start forged");
        timeout(WAIT, async {
            while Client::connect(d.socket()).await.is_err() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("forged comes up");
        let client = d.client().await;
        post(&client, "all", ASKED).await;
        let session = held(&d, &client).await;
        drop(client);
        forged.kill().await.expect("kill forged");
        // Held before it started `forged mcp`, which would end it.
        let killed = std::process::Command::new("kill")
            .args(["-9", &session])
            .status()
            .expect("kill");
        assert!(killed.success(), "{point}: the session was there");

        d.boot().await;
        let (client, mut notes) = d.watcher().await;
        let status = run_detail(&client, 1).await.run.status;
        assert_eq!(status, RunStatus::Interrupted, "{point}");
        let resume = RunParams {
            factory: None,
            run: 1,
        };
        let _: RunSummary = client
            .call(method::RUN_RESUME, resume)
            .await
            .expect("resume");
        completes(&mut notes, point).await;
        began_afresh(&d, point);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_spoke_or_called_a_tool_is_resumed_never_started_afresh() {
    for (point, calls) in [("spoke", 0), ("called", 1)] {
        let write = json!({ "path": "a.txt", "content": "a" });
        let mut d = Daemon::start_with(
            [
                FakeTurn::call("Writing it.", "write_file", &write),
                FakeTurn::text("Done."),
            ],
            |f| file_permissions(f, "developer", "read = \"always\"\nwrite = \"always\""),
        )
        .await;
        let project = tempfile::tempdir().expect("a project folder");
        d.link(project.path()).await;
        d.session_env = vec![(HOLD.into(), point.into())];
        d.restart().await;
        let (client, mut notes) = d.streams().await;
        post(&client, "all", ASKED).await;
        // Forge heard it speak.
        timeout(WAIT, async {
            while notes.recv().await.expect("a notification").method != notify::RUN_DELTA {}
        })
        .await
        .expect("it speaks");
        held(&d, &client).await;
        drop((client, notes));

        d.session_env.clear();
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        completes(&mut notes, point).await;

        let requests = d.fake.requests();
        assert_eq!(requests.len(), 2, "{point}");
        let messages = &requests[1].messages;
        assert_eq!(times_asked(messages), 1, "{point}: {messages:#?}");
        assert_eq!(tool_results(messages).len(), calls, "{point}");
        assert!(resume_note(&d).starts_with("Forge paused this session"));
        let steps = run_detail(&client, 1).await.steps;
        let made = steps.iter().filter(|s| s.kind == StepKind::ToolCall);
        assert_eq!(made.count(), calls, "{point}");
    }
}
