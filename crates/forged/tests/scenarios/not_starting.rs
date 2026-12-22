//! A Claude Code that says nothing after it was started (card #81), as
//! when macOS holds it to ask you about it: its run waits and you're told,
//! and the run goes on once Claude Code does.

use crate::harness::{Daemon, WAIT, history, next_event, post, run_detail};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    EventRecord, Notification, RunParams, RunStatus, StepStatus, WaitReason, method,
};
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/// How long these sessions may say nothing.
const WITHIN: Duration = Duration::from_millis(300);

/// A daemon whose sessions stop before they read their message, and a
/// client that asked `developer` for something.
async fn asked(d: &mut Daemon, within: Duration) -> (Client, UnboundedReceiver<Notification>) {
    d.starts_within = within;
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "frozen".into())];
    d.restart().await;
    let (client, notes) = d.watcher().await;
    // Longer than a pipe holds, which nobody reads while it's frozen.
    let long = format!("@developer sum this up: {}", "word ".repeat(18_000));
    post(&client, "all", &long).await;
    (client, notes)
}

/// How long one is left frozen, at least.
const FROZEN: Duration = Duration::from_secs(2);

/// Run #1 has used less of its time than its Claude Code was frozen for.
async fn frozen_time_isnt_counted(d: &Daemon) {
    let store = d.store();
    let run = store.read(|c| forge_store::runs::by_number(c, 1)).await;
    let ran = run.expect("read").expect("the run").running_ms;
    let frozen = i64::try_from(FROZEN.as_millis()).expect("a short time");
    assert!(ran < frozen, "{ran} ms counted");
}

/// The next change of run #1 to `status`.
async fn becomes(notes: &mut UnboundedReceiver<Notification>, status: &str) -> EventRecord {
    let kind = format!("run.{status}");
    next_event(notes, &kind, |e| e.subject == "run:1" && e.kind == kind).await
}

async fn folder(d: &Daemon, client: &Client) -> PathBuf {
    d.session_dir(&run_detail(client, 1).await.run.id)
}

/// How many notices in the chat say that Claude Code says nothing.
async fn told(client: &Client) -> usize {
    let said = history(client, "all").await;
    said.iter()
        .filter(|m| m.text.contains("has said nothing"))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_waits_for_a_claude_code_that_says_nothing_and_goes_on_with_it() {
    let mut d = Daemon::start([FakeTurn::text("Done.")]).await;
    let (client, mut notes) = asked(&mut d, WITHIN).await;
    let waits = becomes(&mut notes, "waiting").await;
    assert_eq!(waits.data["wait_reason"], "start");
    let run = run_detail(&client, 1).await.run;
    let is = (run.status, run.wait_reason);
    assert_eq!(is, (RunStatus::Waiting, Some(WaitReason::Start)));
    let notice = timeout(WAIT, d.noticed.recv()).await.expect("a notice");
    let notice = notice.expect("forged runs");
    assert_eq!(notice.title, "Claude Code doesn't start");
    assert!(notice.body.starts_with("developer waits"), "{notice:?}");

    // Time enough for its whole budget of it, were it counted.
    tokio::time::sleep(FROZEN).await;
    std::fs::write(folder(&d, &client).await.join("fake-claude.go"), "").unwrap();
    becomes(&mut notes, "running").await;
    becomes(&mut notes, "completed").await;
    assert_eq!(told(&client).await, 1);
    d.stop().await;
    frozen_time_isnt_counted(&d).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_waits_for_claude_code_can_be_cancelled() {
    let mut d = Daemon::start([]).await;
    let (client, mut notes) = asked(&mut d, WITHIN).await;
    becomes(&mut notes, "waiting").await;
    let held = folder(&d, &client).await.join("fake-claude.held");
    let pid = std::fs::read_to_string(held).expect("its pid");
    let cancel = RunParams {
        factory: None,
        run: 1,
    };
    let _: serde_json::Value = client.call(method::RUN_CANCEL, cancel).await.unwrap();
    becomes(&mut notes, "cancelled").await;
    let there = || {
        let mut kill = std::process::Command::new("kill");
        let kill = kill.args(["-0", pid.trim()]).output();
        kill.expect("kill runs").status.success()
    };
    timeout(WAIT, async {
        while there() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("its Claude Code is gone");
    d.restart().await;
    let ended = run_detail(&d.client().await, 1).await;
    let is = (ended.run.status, ended.run.error);
    assert_eq!(is, (RunStatus::Cancelled, None));
    let steps: Vec<_> = ended.steps.iter().map(|s| s.status).collect();
    assert_eq!(steps, [StepStatus::Failed], "its turn is over too");
}

/// Its next session is a new one, given what you asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_waits_for_claude_code_goes_on_with_a_restarted_forged() {
    let mut d = Daemon::start([FakeTurn::text("Done.")]).await;
    let (client, mut notes) = asked(&mut d, WITHIN).await;
    becomes(&mut notes, "waiting").await;
    drop(client);
    tokio::time::sleep(FROZEN).await;
    d.stop().await;
    frozen_time_isnt_counted(&d).await;
    d.session_env.clear();
    d.starts_within = WAIT;
    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    becomes(&mut notes, "completed").await;
    let requests = d.fake.requests();
    assert_eq!(requests.len(), 1);
    let asked = json!(requests[0].messages).to_string();
    assert!(asked.contains("sum this up"), "{asked}");
    assert_eq!(told(&client).await, 1);
}

/// One that takes its time, but not too long.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_start_is_no_news() {
    let mut d = Daemon::start([FakeTurn::text("Done.")]).await;
    let (client, mut notes) = asked(&mut d, WAIT).await;
    becomes(&mut notes, "running").await;
    std::fs::write(folder(&d, &client).await.join("fake-claude.go"), "").unwrap();
    let next = next_event(&mut notes, "its next state", |e| {
        e.subject == "run:1" && e.kind.starts_with("run.")
    })
    .await;
    assert_eq!(next.kind, "run.completed");
    assert_eq!(told(&client).await, 0);
}
