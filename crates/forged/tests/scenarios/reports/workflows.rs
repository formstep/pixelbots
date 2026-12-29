//! What a workflow run on no card gives the lead to report: a failure that
//! holds it up, once each round; never an attempt that was retried, nor
//! what you did to it yourself.

use super::*;
use crate::gates::{GATED, gate};
use crate::harness::{command, next_ask};
use crate::routines::project;
use crate::workflows::{ONE, begin, start, until, workflow};
use forge_proto::{WorkflowRunInfo, WorkflowStatus};

fn broken(why: &str) -> FakeTurn {
    FakeTurn::Fail(LlmError::Provider(why.into()))
}

/// The kinds of the facts that wait to be reported.
async fn waiting(d: &Daemon) -> Vec<reports::Kind> {
    let batches = d.store().read(|c| reports::ready(c, i64::MAX)).await;
    let batches = batches.expect("the pending batches");
    let items = batches.iter().flat_map(|b| &b.items);
    items.map(|i| i.kind).collect()
}

async fn control(client: &Client, method: &str, number: u64) {
    let _: WorkflowRunInfo = call(client, method, json!({ "number": number })).await;
}

/// The lead says `text` in the report that's due now.
async fn reported(d: &Daemon, client: &Client, text: &str) {
    d.fake.push_for("Lead", [FakeTurn::text(text)]);
    d.clock.sleep(Duration::from_secs(31));
    eventually(text, async || {
        let said = history(client, "all").await;
        said.iter().any(|m| m.text == text).then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_retried_step_is_no_failure_and_each_rounds_failure_is_reported_once() {
    let d = Daemon::start_with([], |f| workflow(f, "one", ONE)).await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    let begun = || start(&client, begin("one", Some(MAIN)));

    let retried = [broken("a passing fault"), FakeTurn::text("Built.")];
    d.fake.push_for("Developer", retried);
    let n = begun().await.expect("it starts").number;
    until(&client, n, WorkflowStatus::Completed).await;
    assert_eq!(waiting(&d).await, [], "its second attempt passed");

    let faults = |why: &str| [broken(why), broken(why)];
    d.fake.push_for("Developer", faults("the first fault"));
    let n = begun().await.expect("it starts").number;
    until(&client, n, WorkflowStatus::Paused).await;
    assert_eq!(waiting(&d).await, [reports::Kind::Failed]);
    reported(&d, &client, "The build is held up.").await;

    d.fake.push_for("Developer", faults("the second fault"));
    control(&client, method::WORKFLOW_RESUME, n).await;
    until(&client, n, WorkflowStatus::Paused).await;
    assert_eq!(waiting(&d).await, [reports::Kind::Failed], "another one");
    reported(&d, &client, "The build is held up again.").await;

    let told = asked(&d, d.fake.requests().len() - 1);
    assert!(told.contains("the second fault"), "why it failed: {told}");
    assert!(!told.contains("the first fault"), "{told}");

    // Its tokens are used up: resumed, it pauses again before any attempt.
    let store = d.store();
    let used_up = store.write(d.clock.now_ms(), |tx| {
        let sql = "UPDATE workflow_runs SET budget_tokens = 0";
        Ok(tx.conn().execute(sql, [])?)
    });
    used_up.await.expect("no tokens left");
    control(&client, method::WORKFLOW_RESUME, n).await;
    until(&client, n, WorkflowStatus::Paused).await;
    reported(&d, &client, "The build has no tokens left.").await;
    let told = asked(&d, d.fake.requests().len() - 1);
    assert!(told.contains("all of its 0"), "why it's held up: {told}");
    assert!(!told.contains("the second fault"), "it's over: {told}");
}

#[tokio::test(flavor = "multi_thread")]
async fn your_no_at_a_gate_is_not_reported_as_a_failure() {
    for on_card in [false, true] {
        let input = if on_card { "input = \"card\"\n" } else { "" };
        let gated = format!("{input}{GATED}");
        let d = Daemon::start_with([], |f| workflow(f, "gated", &gated)).await;
        let dir = project();
        d.link(dir.path()).await;
        let client = d.client().await;
        d.fake.push_for("Developer", [FakeTurn::text("Built.")]);
        if on_card {
            create(&client, MAIN, "ready", Some("developer")).await;
        } else {
            let started = start(&client, begin("gated", Some(MAIN))).await;
            started.expect("it starts");
        }
        let answer = async |scope: GrantScope| {
            until(&client, 1, WorkflowStatus::WaitingGate).await;
            let (ask, _) = gate(&client).await;
            let answered = resolve(&client, ask, scope, None).await;
            answered.expect("answered");
        };

        answer(GrantScope::Deny).await;
        let paused = until(&client, 1, WorkflowStatus::Paused).await;
        assert_eq!(paused.error.as_deref(), Some("you stopped it at `approve`"));
        let told = waiting(&d).await;
        assert!(
            !told.contains(&reports::Kind::Failed),
            "{on_card}: {told:?}"
        );

        // The same run, held up past its gate by a real fault, is the
        // positive control.
        d.fake
            .push_for("Developer", [(); 3].map(|()| broken("a fault")));
        control(&client, method::WORKFLOW_RESUME, 1).await;
        answer(GrantScope::Once).await;
        until(&client, 1, WorkflowStatus::Paused).await;
        let told = waiting(&d).await;
        assert!(told.contains(&reports::Kind::Failed), "{on_card}: {told:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_run_you_paused_or_whose_step_you_stopped_is_not_reported_as_a_failure() {
    let asks = [command("ls"), command("ls")];
    let d = Daemon::start_with(asks, |f| workflow(f, "one", ONE)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let started = start(&client, begin("one", Some(MAIN))).await;
    let n = started.expect("it starts").number;
    let paused_as = async |why: &str| {
        let paused = until(&client, n, WorkflowStatus::Paused).await;
        assert_eq!(paused.error.as_deref(), Some(why));
        waiting(&d).await.contains(&reports::Kind::Failed)
    };
    let stop = async |run: u64| {
        let _: RunSummary = call(&client, method::RUN_CANCEL, json!({ "run": run })).await;
    };

    next_ask(&mut notes).await;
    stop(1).await;
    assert!(!paused_as("you stopped step `build`").await);

    control(&client, method::WORKFLOW_RESUME, n).await;
    next_ask(&mut notes).await;
    control(&client, method::WORKFLOW_PAUSE, n).await;
    assert!(!paused_as("you paused it").await);

    // The same run, held up by a real fault, is the positive control.
    let faults = [broken("a fault"), broken("a fault")];
    d.fake.push_for("Developer", faults);
    control(&client, method::WORKFLOW_RESUME, n).await;
    stop(2).await;
    assert!(paused_as("step `build` failed 2 times").await);
}
