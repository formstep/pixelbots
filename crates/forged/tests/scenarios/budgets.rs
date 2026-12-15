//! Run budgets (spec §7.3): a run that reaches one waits and asks you
//! whether to go on; going on grants one more allotment, stopping cancels
//! it. A tool call that runs too long is stopped.

use crate::harness::{
    Daemon, approval_notices, bot_toml, budget, event, next_ask_of, post, reload, resolve,
    run_detail,
};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalNotice, Budget, GrantScope, Notification, RunStatus,
    WaitReason, code,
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
    next_ask_of(client, notes, ApprovalKind::Budget).await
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
    assert_eq!(ask.ask.kind(), ApprovalKind::Budget);
    let budget = budget(&ask).clone();
    assert_eq!(budget.budget, Budget::ToolCalls);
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
    assert_eq!(
        approval_notices(&client, "all").await,
        [
            ApprovalNotice::Asks {
                id: ask.id,
                what: format!(
                    "Run #{number} of @developer reached its tool-call budget (2 calls). \
                     Continue with 2 more tool calls, or stop it"
                ),
            },
            ApprovalNotice::Answers { id: ask.id }
        ]
    );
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
    let about: Vec<u64> = approval_notices(&client, "all")
        .await
        .iter()
        .map(ApprovalNotice::id)
        .collect();
    assert_eq!(about, [ask.id, ask.id], "the ask, then your answer");
}

#[tokio::test(flavor = "multi_thread")]
async fn tokens_stop_the_next_model_turn_not_the_calls_already_made() {
    let turns = vec![echo("a"), FakeTurn::text("Done.")];
    let (d, _project) = daemon(turns, "tokens = 10").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = budget_ask(&client, &mut notes).await;
    assert_eq!(budget(&ask).reached, "its token budget (10 tokens)");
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
    assert_eq!(budget(&ask).reached, "its time limit (1 second)");
    assert_eq!(budget(&ask).more, "1 more second");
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

#[tokio::test(flavor = "multi_thread")]
async fn going_on_without_a_kept_budget_needs_the_bot() {
    let turns = vec![echo("a"), echo("b"), FakeTurn::text("Done.")];
    let (d, _project) = daemon(turns, "tool_calls = 1").await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer echo").await.runs[0].number;
    let ask = budget_ask(&client, &mut notes).await;
    // A run from before budgets were kept goes on with its bot's.
    d.forget_budget(number).await;

    // You delete its bot.
    let f = d.factory_path();
    std::fs::remove_dir_all(f.join("bots/developer")).expect("delete");
    forge_testkit::write(
        f,
        "channels.toml",
        "[[channel]]\nname = \"all\"\ndefault_bot = \"product-owner\"\n",
    );
    // Both changes wait for you (channels.toml is guarded too), and until
    // you trust the new channels.toml the one in force names a bot that's
    // gone, so this load fails.
    client
        .call::<_, forge_proto::FactorySummary>(
            forge_proto::method::FACTORY_RELOAD,
            forge_proto::FactoryParams { factory: None },
        )
        .await
        .expect_err("the channels in force name a bot that's gone");
    let mut asked = Vec::new();
    for _ in 0..2 {
        let trust = next_ask_of(&client, &mut notes, ApprovalKind::Trust).await;
        let forge_proto::Ask::Trust(file) = &trust.ask else {
            panic!("a trust ask: {:?}", trust.ask);
        };
        asked.push(file.path.clone());
        resolve(&client, trust.id, GrantScope::Once, None)
            .await
            .expect("trusted");
    }
    asked.sort();
    assert_eq!(asked, ["bots/developer/bot.toml", "channels.toml"]);
    let gone = resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .expect_err("no bot");
    assert_eq!(
        (gone.code, gone.message.as_str()),
        (code::CONFLICT, "the bot `developer` is gone")
    );

    // Then the factory can't be loaded at all.
    bot_toml(d.factory_path(), "product-owner", "[[[");
    reload(&client).await;
    let trust = next_ask_of(&client, &mut notes, ApprovalKind::Trust).await;
    resolve(&client, trust.id, GrantScope::Once, None)
        .await
        .expect("trusted");
    let broken = resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .expect_err("no factory");
    assert_eq!(broken.code, code::CONFLICT);
    assert!(
        broken.message.starts_with("the factory can't be used"),
        "{}",
        broken.message
    );
    // Stopping the run needs neither.
    resolve(&client, ask.id, GrantScope::Deny, None)
        .await
        .expect("stopped");
    assert_eq!(
        run_detail(&client, number).await.run.status,
        RunStatus::Cancelled
    );
}
