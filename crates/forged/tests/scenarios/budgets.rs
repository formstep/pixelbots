//! Run budgets (spec §7.3): a run that reaches one waits and asks you
//! whether to go on; going on grants one more allotment, stopping cancels
//! it. A tool call that runs too long is stopped.

use crate::harness::{Daemon, event, post, resolve, run_detail};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, EventRecord, GrantScope, Notification, RunStatus, WaitReason, code,
    notify,
};
use serde_json::json;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

fn echo(word: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "run_command",
        &json!({ "command": format!("echo {word}") }),
    )
}

/// The developer may run `echo` and `sleep`, within these budgets, in a
/// project folder that lives as long as the second value.
async fn daemon(turns: Vec<FakeTurn>, budgets: &'static str) -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with(turns, move |f| {
        crate::harness::bot_toml(
            f,
            "developer",
            &format!(
                "[permissions]\ncommands = [{{ rule = \"echo …\", mode = \"always\" }}, \
                 {{ rule = \"sleep …\", mode = \"always\" }}]\n[budgets]\n{budgets}"
            ),
        );
    })
    .await;
    let dir = tempfile::tempdir().expect("a project folder");
    d.link(dir.path()).await;
    (d, dir)
}

/// Wait for the next budget ask and read it.
async fn budget_ask(
    client: &forge::Client,
    notes: &mut UnboundedReceiver<Notification>,
) -> ApprovalInfo {
    let id = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let n = notes.recv().await.expect("notification");
            if n.method == notify::EVENT {
                let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                if e.kind == "approval.requested" && e.data["kind"] == "budget" {
                    return e.data["id"].as_u64().expect("an approval id");
                }
            }
        }
    })
    .await
    .expect("a budget ask");
    client
        .call(
            forge_proto::method::APPROVAL_GET,
            forge_proto::ApprovalParams { factory: None, id },
        )
        .await
        .expect("approval.get")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_at_its_tool_call_budget_asks_and_goes_on() {
    let turns = vec![echo("a"), echo("b"), echo("c"), FakeTurn::text("Done.")];
    let (d, _project) = daemon(turns, "tool_calls = 2").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo three words")
        .await
        .runs[0]
        .number;

    let ask = budget_ask(&client, &mut notes).await;
    assert_eq!(ask.kind, ApprovalKind::Budget);
    let budget = ask.budget.clone().expect("what ran out");
    assert_eq!(budget.reached, "its tool-call budget (2 calls)");
    assert_eq!(budget.more, "2 more tool calls");
    let waiting = run_detail(&client, number).await;
    assert_eq!(waiting.run.status, RunStatus::Waiting);
    assert_eq!(waiting.run.wait_reason, Some(WaitReason::Budget));
    assert_eq!(waiting.steps.iter().filter(|s| s.tool.is_some()).count(), 2);

    for scope in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, ask.id, scope, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    }
    let edited = resolve(&client, ask.id, GrantScope::Once, Some("echo x"))
        .await
        .unwrap_err();
    assert_eq!(edited.code, code::INVALID_PARAMS);

    resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .expect("go on");
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    let done = run_detail(&client, number).await;
    assert_eq!(done.steps.iter().filter(|s| s.tool.is_some()).count(), 3);
    let again = resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(again.code, code::CONFLICT, "answered once");
}

#[tokio::test(flavor = "multi_thread")]
async fn going_on_for_a_run_that_stopped_waiting_is_refused() {
    let turns = vec![echo("a"), echo("b"), FakeTurn::text("Done.")];
    let (d, _project) = daemon(turns, "tool_calls = 1").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = budget_ask(&client, &mut notes).await;
    d.stop_waiting(number).await;
    for answer in [GrantScope::Once, GrantScope::Deny] {
        let refused = resolve(&client, ask.id, answer, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT);
        assert_eq!(
            refused.message,
            format!(
                "the run that asked approval {} isn't waiting anymore",
                ask.id
            )
        );
    }
    let run = run_detail(&client, number).await;
    assert_eq!(run.run.status, RunStatus::Suspended);
    assert_eq!(run.steps.iter().filter(|s| s.tool.is_some()).count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_at_a_budget_cancels_the_run() {
    let turns = vec![echo("a"), echo("b"), FakeTurn::text("Done.")];
    let (d, _project) = daemon(turns, "tool_calls = 1").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = budget_ask(&client, &mut notes).await;
    resolve(&client, ask.id, GrantScope::Deny, None)
        .await
        .expect("stop");
    event(&mut notes, "run.cancelled", &format!("run:{number}")).await;
    let stopped = run_detail(&client, number).await;
    assert_eq!(stopped.run.status, RunStatus::Cancelled);
    assert_eq!(
        stopped.run.error.as_deref(),
        Some("stopped at its tool-call budget (1 call)")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn tokens_stop_the_next_model_turn_not_the_calls_already_made() {
    let turns = vec![echo("a"), FakeTurn::text("Done.")];
    let (d, _project) = daemon(turns, "tokens = 10").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = budget_ask(&client, &mut notes).await;
    assert_eq!(
        ask.budget.as_ref().unwrap().reached,
        "its token budget (10 tokens)"
    );
    let waiting = run_detail(&client, number).await;
    assert_eq!(
        waiting.steps.iter().filter(|s| s.tool.is_some()).count(),
        1,
        "the call of the turn already paid for ran"
    );
    // The first turn spent far more than 10 tokens: going on adds 10 more,
    // which is still spent, so it asks again.
    resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .expect("go on");
    let again = budget_ask(&client, &mut notes).await;
    assert_ne!(again.id, ask.id);
    resolve(&client, again.id, GrantScope::Deny, None)
        .await
        .expect("stop");
    event(&mut notes, "run.cancelled", &format!("run:{number}")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn time_spent_running_is_a_budget_and_a_long_call_is_stopped() {
    let sleep = FakeTurn::call("", "run_command", &json!({ "command": "sleep 5" }));
    let (d, _project) = daemon(
        vec![sleep, FakeTurn::text("Done.")],
        "wall_time = \"1s\"\ntool_timeout = \"1s\"",
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    let started = std::time::Instant::now();
    let number = post(&client, "all", "@developer wait").await.runs[0].number;
    let ask = budget_ask(&client, &mut notes).await;
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "sleep 5 was stopped"
    );
    assert_eq!(
        ask.budget.as_ref().unwrap().reached,
        "its time limit (1 second)"
    );
    assert_eq!(ask.budget.as_ref().unwrap().more, "1 more second");
    let waiting = run_detail(&client, number).await;
    let run_id = waiting.run.id.clone();
    let steps = d
        .store()
        .read(move |c| forge_store::steps::list(c, &run_id))
        .await
        .unwrap();
    let slept = steps.iter().find(|s| s.tool.is_some()).unwrap();
    let output = slept.output.as_deref().unwrap_or_default();
    assert!(
        output.contains("[stopped: it ran longer than 1s]"),
        "{output}"
    );
}
