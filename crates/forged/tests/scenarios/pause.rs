//! A person's factory pause defers every source of work, including
//! starts authorized before pausing and waits answered while paused.

use crate::harness::{
    Daemon, MAC, approval, approvals, call, command, event, history, next_ask, next_event, post,
    resolve, run_detail, runs,
};
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{Ask, CardInfo, GrantScope, RunStatus, WorkState, method};
use serde_json::json;
use std::time::Duration;

async fn pause(client: &Client) -> WorkState {
    let state: WorkState = call(client, method::FACTORY_PAUSE, json!({})).await;
    assert!(state.paused_at_ms.is_some());
    state
}

async fn resume(client: &Client) {
    let state: WorkState = call(client, method::FACTORY_RESUME, json!({})).await;
    assert_eq!(state.paused_at_ms, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn messages_ready_cards_and_automatic_routines_wait_across_a_restart() {
    let routine = r#"[trigger]
on = "card"
events = ["created"]
column = "backlog"
[action]
bot = "developer"
instruction = "Triage it."
"#;
    let mut d = Daemon::start_with([], crate::routines::with(MAC, &[("triage", routine)])).await;
    let (client, mut notes) = d.watcher().await;
    crate::routines::looked(&d).await;
    let paused = pause(&client).await;
    assert_eq!(
        pause(&client).await,
        paused,
        "pausing twice preserves its date"
    );
    let said = post(&client, "all", "@developer saved while paused").await;
    assert_eq!(
        said.note.as_deref(),
        Some("Everything is paused. Bots answer when you resume.")
    );
    assert!(
        history(&client, "all")
            .await
            .iter()
            .any(|m| m.author == "forge" && m.text == said.note.as_ref().unwrap().as_str())
    );
    let card: CardInfo = call(
        &client,
        method::CARD_CREATE,
        json!({"title":"Triage this", "assignee":{"bot":"developer"}}),
    )
    .await;
    next_event(&mut notes, "routine queued", |e| {
        e.kind == "run.queued" && e.data["routine"] == "triage"
    })
    .await;
    let _: CardInfo = call(
        &client,
        method::CARD_MOVE,
        json!({"number":card.number,"version":card.version,"column":"ready"}),
    )
    .await;
    assert_eq!(runs(&client).await.len(), 3);
    assert!(
        runs(&client)
            .await
            .iter()
            .all(|r| r.status == RunStatus::Queued)
    );
    assert!(d.fake.requests().is_empty());
    drop((client, notes));
    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    let state: WorkState = call(&client, method::FACTORY_WORK_STATE, json!({})).await;
    assert_eq!(state, paused);
    assert!(
        runs(&client)
            .await
            .iter()
            .all(|r| r.status == RunStatus::Queued)
    );
    assert!(d.fake.requests().is_empty());
    resume(&client).await;
    // The card and routine may wait on the same copy; all three eventually
    // run exactly once, with no model request made during the pause.
    let mut completed = std::collections::BTreeSet::new();
    while completed.len() < 3 {
        let e = next_event(&mut notes, "run completion", |e| e.kind == "run.completed").await;
        completed.insert(e.subject);
    }
    assert_eq!(d.fake.requests().len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_session_suspends_and_stays_suspended_after_restart_until_you_resume() {
    for explicit_run_resume in [false, true] {
        let mut d = Daemon::start([FakeTurn::text("Done.")]).await;
        d.session_env = vec![("FORGE_FAKE_HOLD".into(), "unsaved".into())];
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        let run = post(&client, "all", "@developer work").await.runs.remove(0);
        crate::harness::held(&d, &run.id).await;
        pause(&client).await;
        event(&mut notes, "run.suspended", "run:1").await;
        assert_eq!(
            run_detail(&client, 1).await.run.status,
            RunStatus::Suspended
        );
        drop((client, notes));
        d.session_env.clear();
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        assert_eq!(
            run_detail(&client, 1).await.run.status,
            RunStatus::Suspended
        );
        assert!(d.fake.requests().is_empty());
        if explicit_run_resume {
            // An explicit run resume is also queued, not an escape hatch.
            let _: forge_proto::RunSummary =
                call(&client, method::RUN_RESUME, json!({"run":1})).await;
            assert_eq!(run_detail(&client, 1).await.run.status, RunStatus::Queued);
        }
        resume(&client).await;
        event(&mut notes, "run.completed", "run:1").await;
        assert_eq!(d.fake.requests().len(), 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_limit_reset_queues_but_does_not_resume_work_while_paused() {
    let d = Daemon::start([
        FakeTurn::Fail(LlmError::RateLimited { retry_after: None }),
        FakeTurn::text("Done."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer work").await;
    event(&mut notes, "run.waiting", "run:1").await;
    pause(&client).await;
    d.clock.sleep(Duration::from_secs(7200));
    event(&mut notes, "run.queued", "run:1").await;
    // Read the durable claim, not merely the returned post result.
    assert_eq!(run_detail(&client, 1).await.run.status, RunStatus::Queued);
    assert_eq!(d.fake.requests().len(), 1);
    resume(&client).await;
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(d.fake.requests().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bots_message_you_approve_waits_for_factory_resume() {
    let d = Daemon::start_with(
        [
            FakeTurn::text("@qa please check it."),
            FakeTurn::text("Checked."),
        ],
        crate::harness::qa_bot,
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer work").await;
    event(&mut notes, "run.completed", "run:1").await;
    let ask = approvals(&client)
        .await
        .into_iter()
        .find(|a| matches!(a.ask, Ask::RunStart(_)))
        .expect("bot request");
    pause(&client).await;
    resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .unwrap();
    assert_eq!(runs(&client).await.len(), 2);
    assert_eq!(run_detail(&client, 2).await.run.status, RunStatus::Queued);
    assert_eq!(d.fake.requests().len(), 1);
    resume(&client).await;
    event(&mut notes, "run.completed", "run:2").await;
    assert_eq!(d.fake.requests().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wait_you_answer_while_paused_does_not_go_on_in_its_live_session() {
    let d = Daemon::start([command("echo waiting"), FakeTurn::text("Done.")]).await;
    let dir = tempfile::tempdir().unwrap();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer work").await;
    let ask = next_ask(&mut notes).await;
    assert!(matches!(
        approval(&client, ask).await.ask,
        Ask::Permission(_)
    ));
    pause(&client).await;
    resolve(&client, ask, GrantScope::Once, None).await.unwrap();
    assert_eq!(d.fake.requests().len(), 1);
    resume(&client).await;
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(d.fake.requests().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workflows_steps_wait_across_restart_and_resume_in_order() {
    let definition = r#"workspace = "none"
[[step]]
key = "plan"
kind = "bot"
bot = "lead"
instruction = "Plan it."
[[step]]
key = "build"
kind = "bot"
bot = "developer"
needs = ["plan"]
instruction = "Build it."
"#;
    let mut d = Daemon::start_with(
        [FakeTurn::text("Planned."), FakeTurn::text("Built.")],
        |f| {
            crate::workflows::workflow(f, "two", definition);
        },
    )
    .await;
    let client = d.client().await;
    pause(&client).await;
    let begun = crate::workflows::start(&client, crate::workflows::begin("two", None))
        .await
        .unwrap();
    drop(client);
    d.restart().await;
    let client = d.client().await;
    assert!(
        crate::workflows::get(&client, begun.number)
            .await
            .attempts
            .is_empty()
    );
    assert!(d.fake.requests().is_empty());
    resume(&client).await;
    let ended = crate::workflows::until(
        &client,
        begun.number,
        forge_proto::WorkflowStatus::Completed,
    )
    .await;
    assert_eq!(ended.attempts.len(), 2);
    assert_eq!(d.fake.requests().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_suspending_run_does_not_resurrect_it_on_resume() {
    let mut d = Daemon::start([]).await;
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "unsaved".into())];
    d.restart().await;
    let client = d.client().await;
    let run = post(&client, "all", "@developer work").await.runs.remove(0);
    crate::harness::held(&d, &run.id).await;
    pause(&client).await;
    let _: forge_proto::RunSummary = call(&client, method::RUN_CANCEL, json!({"run":1})).await;
    resume(&client).await;
    drop(client);
    d.session_env.clear();
    d.restart().await;
    assert_eq!(
        run_detail(&d.client().await, 1).await.run.status,
        RunStatus::Cancelled
    );
    assert!(d.fake.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_question_queued_as_pause_wins_does_not_start_its_answering_session() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "ask_bot", &json!({"bot":"qa","question":"Which test?"})),
            FakeTurn::text("The export test."),
            FakeTurn::text("Done."),
        ],
        crate::harness::qa_bot,
    )
    .await;
    // Deterministically put the person's pause between the question's
    // insertion and spawn. This test-only trigger supplies that interleaving
    // without changing production authorization or relying on a sleep.
    d.store()
        .write(1, |tx| {
            tx.conn().execute_batch(
                "CREATE TRIGGER pause_question AFTER INSERT ON runs
            WHEN NEW.mode = 'question' BEGIN
                INSERT INTO factory_pause (id, paused_at) VALUES (1, 1);
            END;",
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer work").await;
    event(&mut notes, "run.queued", "run:2").await;
    let state: WorkState = call(&client, method::FACTORY_WORK_STATE, json!({})).await;
    assert_eq!(state.paused_at_ms, Some(1));
    assert_eq!(run_detail(&client, 2).await.run.status, RunStatus::Queued);
    assert_eq!(d.fake.requests().len(), 1);
    resume(&client).await;
    event(&mut notes, "run.completed", "run:2").await;
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(d.fake.requests().len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paired_device_controls_work_through_the_relay_and_retries_do_not_repause() {
    use crate::phone_pairing::{PASS, paired_phone};
    use forge_testkit::relay::Relay;
    let d = Daemon::start([FakeTurn::text("Done.")]).await;
    let relay = Relay::start(&[PASS]).await;
    let mut phone = paired_phone(&d, &relay).await.connect().await.unwrap();
    let paused = json!({"factory": crate::harness::MAIN, "request_id":"0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e01"});
    let answer = phone
        .call(method::FACTORY_PAUSE, paused.clone())
        .await
        .unwrap();
    assert!(answer["paused_at_ms"].is_i64());
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer work").await;
    assert_eq!(run_detail(&client, 1).await.run.status, RunStatus::Queued);
    assert!(d.fake.requests().is_empty());
    let resumed = json!({"factory": crate::harness::MAIN, "request_id":"0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e02"});
    assert!(phone.call(method::FACTORY_RESUME, resumed).await.unwrap()["paused_at_ms"].is_null());
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(
        phone.call(method::FACTORY_PAUSE, paused).await.unwrap(),
        answer
    );
    let state: WorkState = call(&client, method::FACTORY_WORK_STATE, json!({})).await;
    assert_eq!(state.paused_at_ms, None);
    assert_eq!(d.fake.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn forgeds_own_workflow_checks_wait_for_resume_too() {
    let definition = r#"workspace = "branch"
[[step]]
key = "test"
kind = "check"
run = "tests"
commands = ["true"]
"#;
    let mut d =
        Daemon::start_with([], |f| crate::workflows::workflow(f, "check", definition)).await;
    let dir = crate::routines::project();
    d.link(dir.path()).await;
    let client = d.client().await;
    pause(&client).await;
    let begun = crate::workflows::start(&client, crate::workflows::begin("check", None))
        .await
        .unwrap();
    drop(client);
    d.restart().await;
    let client = d.client().await;
    assert!(
        crate::workflows::get(&client, begun.number)
            .await
            .attempts
            .is_empty()
    );
    resume(&client).await;
    let ended = crate::workflows::until(
        &client,
        begun.number,
        forge_proto::WorkflowStatus::Completed,
    )
    .await;
    assert_eq!(ended.attempts.len(), 1);
    assert_eq!(ended.attempts[0].status, forge_proto::AttemptStatus::Passed);
    assert!(
        d.fake.requests().is_empty(),
        "checks start no model session"
    );
}
