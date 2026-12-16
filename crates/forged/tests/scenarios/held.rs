//! A session's call held for your answer (ADR 0006): what happens when you
//! cancel, say no, restart forged, or the session dies meanwhile. Whatever
//! ends the session, the next one hears what came of the calls the old one
//! may have lost.

use crate::harness::{
    Daemon, budget, event, next_ask, next_ask_of, next_event, post, resolve, resume_note,
    run_detail,
};
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, GrantScope, RunStatus, StepKind};
use serde_json::json;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

fn echo(word: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "run_command",
        &json!({ "command": format!("echo {word}") }),
    )
}

/// A daemon whose developer may always run `echo`, with these budgets, and
/// a linked project.
async fn daemon(turns: Vec<FakeTurn>, budgets: &'static str) -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with(turns, move |f| {
        crate::harness::bot_toml(
            f,
            "developer",
            &format!(
                "[permissions]\ncommands = [{{ rule = \"echo …\", mode = \"always\" }}]\n\
                 [budgets]\n{budgets}"
            ),
        );
    })
    .await;
    let project = tempfile::tempdir().expect("a project folder");
    d.link(project.path()).await;
    (d, project)
}

/// The pid of the run's fake `claude`.
pub(crate) fn session_pid(d: &Daemon, run_id: &str) -> String {
    std::fs::read_to_string(d.session_dir(run_id).join("fake-claude.pid"))
        .expect("the session's pid")
        .trim()
        .to_string()
}

/// The pid of the session's `forged mcp`, its only child.
fn bridge_pid(session: &str) -> String {
    let out = Command::new("pgrep")
        .args(["-P", session])
        .output()
        .expect("pgrep");
    let pid = String::from_utf8(out.stdout)
        .expect("a pid")
        .trim()
        .to_string();
    assert!(!pid.is_empty(), "the bridge is the session's child");
    pid
}

pub(crate) fn kill(pid: &str) {
    let killed = Command::new("kill")
        .args(["-9", pid])
        .status()
        .expect("kill");
    assert!(killed.success(), "{pid} was killed");
}

fn alive(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("kill -0")
        .success()
}

/// Wait until forged has seen the run's session end: it removes the
/// session's config then.
pub(crate) async fn session_gone(dir: &Path) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while dir.join("mcp.json").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("forged sees the session end");
}

/// Say yes at each budget ask until the run completes.
async fn go_on_until_done(
    client: &forge::Client,
    notes: &mut tokio::sync::mpsc::UnboundedReceiver<forge_proto::Notification>,
    number: u64,
    mut ask: u64,
) {
    loop {
        resolve(client, ask, GrantScope::Once, None)
            .await
            .expect("go on");
        let e = next_event(notes, "a budget ask or the end", |e| {
            (e.kind == "approval.requested"
                && e.data["kind"] == "budget"
                && e.data["id"].as_u64() != Some(ask))
                || (e.subject == format!("run:{number}")
                    && (e.kind == "run.completed" || e.kind == "run.failed"))
        })
        .await;
        if e.kind != "approval.requested" {
            assert_eq!(e.kind, "run.completed");
            return;
        }
        ask = e.data["id"].as_u64().expect("an ask's id");
    }
}

fn tool_steps(run: &forge_proto::RunDetail) -> usize {
    run.steps
        .iter()
        .filter(|s| s.kind == StepKind::ToolCall)
        .count()
}

/// A call that ran, held at the token budget before its result went back,
/// whose session died: the next session hears the result, not only Claude
/// Code's "cut off".
#[tokio::test(flavor = "multi_thread")]
async fn a_result_held_at_the_budget_reaches_the_next_session() {
    let (d, _project) = daemon(
        vec![echo("ran-once"), FakeTurn::text("Done.")],
        "tokens = 10",
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Budget).await;
    assert_eq!(budget(&ask).reached, "its token budget (10 tokens)");
    let run = run_detail(&client, number).await;
    assert_eq!(tool_steps(&run), 1, "the call ran");
    kill(&session_pid(&d, &run.run.id));
    session_gone(&d.session_dir(&run.run.id)).await;

    go_on_until_done(&client, &mut notes, number, ask.id).await;
    assert_eq!(
        tool_steps(&run_detail(&client, number).await),
        1,
        "it ran once"
    );
    assert!(
        resume_note(&d).contains("ran-once\n[exit code 0]"),
        "{}",
        resume_note(&d)
    );
}

/// The same after forged restarts while the result is held.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_held_at_the_budget_reaches_the_session_after_a_restart() {
    let turns = vec![echo("before-restart"), FakeTurn::text("Done.")];
    let (mut d, _project) = daemon(turns, "tokens = 10").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Budget).await;
    drop((client, notes));
    d.restart().await;

    let (client, mut notes) = d.watcher_after(0).await;
    go_on_until_done(&client, &mut notes, number, ask.id).await;
    assert!(
        resume_note(&d).contains("before-restart\n[exit code 0]"),
        "{}",
        resume_note(&d)
    );
}

/// The model may speak while a result is held (its call failed when the
/// session's `forged mcp` died): what it says doesn't mean it got the
/// result, so the next session still hears it.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_reaches_the_next_session_though_the_model_spoke_after_it() {
    let turns = vec![
        echo("spoken-over"),
        FakeTurn::text("The tool failed; never mind."),
        FakeTurn::text("Done."),
    ];
    let (d, _project) = daemon(turns, "tokens = 10").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Budget).await;
    let run_id = run_detail(&client, number).await.run.id;
    kill(&bridge_pid(&session_pid(&d, &run_id)));
    session_gone(&d.session_dir(&run_id)).await;

    go_on_until_done(&client, &mut notes, number, ask.id).await;
    assert!(
        resume_note(&d).contains("spoken-over\n[exit code 0]"),
        "{}",
        resume_note(&d)
    );
}

/// Calls the model made together: one ran, the next waits for you, and the
/// session dies. Claude Code may have kept neither result, so the next
/// session hears both.
#[tokio::test(flavor = "multi_thread")]
async fn every_result_of_a_message_whose_session_died_reaches_the_next() {
    let d = Daemon::start_with(
        [
            FakeTurn::calls(
                "",
                &[
                    ("run_command", &json!({ "command": "echo first" })),
                    ("run_command", &json!({ "command": "ls" })),
                ],
            ),
            FakeTurn::text("Done."),
        ],
        |f| {
            crate::harness::bot_toml(
                f,
                "developer",
                "[permissions]\ncommands = [{ rule = \"echo …\", mode = \"always\" }]",
            );
        },
    )
    .await;
    let project = tempfile::tempdir().expect("a project folder");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer look").await;
    let ask = next_ask(&mut notes).await;
    let run_id = run_detail(&client, 1).await.run.id;
    kill(&session_pid(&d, &run_id));
    session_gone(&d.session_dir(&run_id)).await;

    resolve(&client, ask, GrantScope::Once, None)
        .await
        .expect("allow ls");
    event(&mut notes, "run.completed", "run:1").await;
    let note = resume_note(&d);
    let first = note.find("$ echo first\nfirst\n[exit code 0]");
    let second = note.find("$ ls\n");
    assert!(
        first.is_some() && second.is_some() && first < second,
        "both, in order: {note}"
    );
}

/// You approve a call after the model spoke while it waited (its call
/// failed when `forged mcp` died): the call still runs, and the next
/// session hears its result.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_you_approve_after_the_model_spoke_still_runs() {
    let d = Daemon::start([
        FakeTurn::call("", "run_command", &json!({ "command": "echo approved" })),
        FakeTurn::text("Done without it."),
        FakeTurn::text("Finished."),
    ])
    .await;
    let project = tempfile::tempdir().expect("a project folder");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer say hi").await;
    let ask = next_ask(&mut notes).await;
    let run_id = run_detail(&client, 1).await.run.id;
    kill(&bridge_pid(&session_pid(&d, &run_id)));
    session_gone(&d.session_dir(&run_id)).await;
    assert_eq!(run_detail(&client, 1).await.run.status, RunStatus::Waiting);

    resolve(&client, ask, GrantScope::Once, None)
        .await
        .expect("approve");
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(tool_steps(&run_detail(&client, 1).await), 1, "the call ran");
    assert!(
        resume_note(&d).contains("approved\n[exit code 0]"),
        "{}",
        resume_note(&d)
    );
}

/// You cancel a run whose call is held: the session is gone, nothing ran,
/// and a late answer is refused.
#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_held_call_ends_its_session_and_runs_nothing() {
    let d = Daemon::start([
        FakeTurn::call("", "run_command", &json!({ "command": "echo hi" })),
        FakeTurn::text("Done."),
    ])
    .await;
    let project = tempfile::tempdir().expect("a project folder");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer say hi").await;
    let ask = next_ask(&mut notes).await;
    let run_id = run_detail(&client, 1).await.run.id;
    let pid = session_pid(&d, &run_id);
    let _: forge_proto::RunSummary = client
        .call(
            forge_proto::method::RUN_CANCEL,
            forge_proto::RunParams {
                factory: None,
                run: 1,
            },
        )
        .await
        .expect("cancel");
    event(&mut notes, "run.cancelled", "run:1").await;
    session_gone(&d.session_dir(&run_id)).await;
    assert!(!alive(&pid), "the session is gone");
    let refused = resolve(&client, ask, GrantScope::Once, None)
        .await
        .expect_err("a late answer");
    assert_eq!(refused.code, forge_proto::code::CONFLICT);
    let run = run_detail(&client, 1).await;
    assert_eq!(run.run.status, RunStatus::Cancelled);
    assert_eq!(tool_steps(&run), 0, "nothing ran");
}

/// No at a budget while a call is held: the run is cancelled and the
/// session and its `forged mcp` are gone.
#[tokio::test(flavor = "multi_thread")]
async fn no_at_a_budget_ends_the_held_session_and_its_bridge() {
    let turns = vec![echo("a"), echo("b"), FakeTurn::text("Done.")];
    let (d, _project) = daemon(turns, "tool_calls = 1").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Budget).await;
    let run_id = run_detail(&client, number).await.run.id;
    let session = session_pid(&d, &run_id);
    let bridge = bridge_pid(&session);
    resolve(&client, ask.id, GrantScope::Deny, None)
        .await
        .expect("no");
    event(&mut notes, "run.cancelled", &format!("run:{number}")).await;
    session_gone(&d.session_dir(&run_id)).await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while alive(&session) || alive(&bridge) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the session and its bridge are gone");
    let run = run_detail(&client, number).await;
    assert_eq!(run.run.status, RunStatus::Cancelled);
    assert_eq!(tool_steps(&run), 1, "only the first call ran");
}
