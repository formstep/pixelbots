//! A workflow's gate (ADR 17): a system step that waits for your OK. Only
//! your answer moves it: a look, a pause or a resume don't, and no answer
//! but yes or no is taken. A no pauses the run, and resuming it asks again;
//! a cancelled run closes its ask; a restarted forged finds it waiting.

use crate::harness::{self, Daemon, MAIN};
use crate::routines::{MANY_LOOKS, project};
use crate::workflows::{begin, get, start, tried, until, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalStatus, Ask, AttemptStatus, GateAsk, GrantScope,
    WorkflowRunInfo, WorkflowRunParams, WorkflowStatus, code, method,
};

/// Developer builds, you approve, developer finishes.
pub const GATED: &str = r#"workspace = "branch"

[[step]]
key = "build"
kind = "bot"
bot = "developer"
instruction = "Build it."

[[step]]
key = "approve"
kind = "system"
action = "approve"

[[step]]
key = "finish"
kind = "bot"
bot = "developer"
instruction = "Finish it."
"#;

const PASSED: AttemptStatus = AttemptStatus::Passed;

async fn asks(client: &Client, all: bool) -> Vec<ApprovalInfo> {
    let params = ApprovalListParams {
        factory: None,
        all,
        limit: 50,
    };
    client
        .call(method::APPROVAL_LIST, params)
        .await
        .expect("approval.list")
}

/// The one gate waiting, by its id.
pub async fn gate(client: &Client) -> (u64, GateAsk) {
    let asks = asks(client, false).await;
    let mut gates = asks.iter().filter_map(|a| match &a.ask {
        Ask::Gate(g) => Some((a.id, g.clone())),
        _ => None,
    });
    let one = gates.next().expect("a gate waits");
    assert!(gates.next().is_none(), "one gate: {asks:?}");
    one
}

async fn control(client: &Client, method: &str, number: u64) -> Result<WorkflowRunInfo, String> {
    let params = WorkflowRunParams {
        factory: None,
        number,
    };
    client.call(method, params).await.map_err(|e| e.to_string())
}

/// A daemon whose `gated` workflow run #1 waits at its gate.
pub async fn at_the_gate(turns: Vec<FakeTurn>) -> (Daemon, tempfile::TempDir, Client) {
    let d = Daemon::start_with(turns, |f| workflow(f, "gated", GATED)).await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    let started = start(&client, begin("gated", Some(MAIN))).await;
    assert_eq!(started.expect("it starts").number, 1);
    until(&client, 1, WorkflowStatus::WaitingGate).await;
    (d, dir, client)
}

fn two() -> Vec<FakeTurn> {
    vec![FakeTurn::text("Built."), FakeTurn::text("Finished.")]
}

/// The gate asks in Forge's words; nothing but `once` passes it, and then
/// the run goes on to its end.
#[tokio::test(flavor = "multi_thread")]
async fn only_your_ok_passes_a_gate() {
    let (_d, _dir, client) = at_the_gate(two()).await;
    let waiting = get(&client, 1).await;
    assert_eq!(
        tried(&waiting),
        [("build", 1, PASSED), ("approve", 1, AttemptStatus::Running)]
    );
    let (id, asked) = gate(&client).await;
    let want = GateAsk {
        workflow: "gated".into(),
        run: 1,
        step: "approve".into(),
        attempt: 1,
        card: None,
        commit: waiting.base_sha.clone(),
    };
    assert_eq!(
        asked, want,
        "Forge's facts, and the commit its branch is at"
    );

    for (what, m) in [
        ("pause", method::WORKFLOW_PAUSE),
        ("resume", method::WORKFLOW_RESUME),
    ] {
        let refused = control(&client, m, 1).await.expect_err(what);
        assert!(refused.contains("is waiting_gate"), "{what}: {refused}");
    }
    for scope in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = harness::resolve(&client, id, scope, None)
            .await
            .expect_err("a gate keeps no rule");
        assert_eq!(refused.code, code::CONFLICT);
        assert!(
            refused
                .message
                .contains("a gate ask is answered `once` (pass it) or `deny` (stop it there)"),
            "{}",
            refused.message
        );
    }
    tokio::time::sleep(MANY_LOOKS).await;
    let still = get(&client, 1).await;
    assert_eq!(
        still.status,
        WorkflowStatus::WaitingGate,
        "looks don't pass it"
    );

    harness::resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("passed");
    let done = until(&client, 1, WorkflowStatus::Completed).await;
    assert_eq!(
        tried(&done),
        [
            ("build", 1, PASSED),
            ("approve", 1, PASSED),
            ("finish", 1, PASSED)
        ]
    );
    let again = harness::resolve(&client, id, GrantScope::Once, None).await;
    assert_eq!(again.expect_err("answered").code, code::CONFLICT);
}

/// A no stops the run there and it waits for you; resuming it asks again,
/// and only that answer passes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_gate_you_deny_pauses_its_run_and_asks_again_on_resume() {
    let (_d, _dir, client) = at_the_gate(two()).await;
    let (first, _) = gate(&client).await;
    harness::resolve(&client, first, GrantScope::Deny, None)
        .await
        .expect("denied");
    let paused = until(&client, 1, WorkflowStatus::Paused).await;
    assert_eq!(paused.error.as_deref(), Some("you stopped it at `approve`"));
    assert_eq!(
        tried(&paused).last().copied(),
        Some(("approve", 1, AttemptStatus::Stopped))
    );

    control(&client, method::WORKFLOW_RESUME, 1)
        .await
        .expect("resumed");
    until(&client, 1, WorkflowStatus::WaitingGate).await;
    let (second, asked) = gate(&client).await;
    assert_ne!(second, first, "a new ask");
    assert_eq!(asked.step, "approve");
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(get(&client, 1).await.status, WorkflowStatus::WaitingGate);
    harness::resolve(&client, second, GrantScope::Once, None)
        .await
        .expect("passed");
    until(&client, 1, WorkflowStatus::Completed).await;
}

/// Cancelling a run at its gate closes the ask: it can't be answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_run_closes_its_gate() {
    let (_d, _dir, client) = at_the_gate(two()).await;
    let (id, _) = gate(&client).await;
    let cancelled = control(&client, method::WORKFLOW_CANCEL, 1)
        .await
        .expect("cancelled");
    assert_eq!(cancelled.status, WorkflowStatus::Cancelled);
    let all = asks(&client, true).await;
    let closed = all.iter().find(|a| a.id == id).expect("still listed");
    assert_eq!(closed.status, ApprovalStatus::Expired);
    let refused = harness::resolve(&client, id, GrantScope::Once, None).await;
    let refused = refused.expect_err("closed");
    assert_eq!(refused.code, code::CONFLICT);
    assert!(
        refused.message.contains("already expired"),
        "{}",
        refused.message
    );
}

/// A forged that stops and starts again finds the run at its gate and the
/// ask open; your answer then moves it.
#[tokio::test(flavor = "multi_thread")]
async fn a_gate_waits_across_a_restart() {
    let (mut d, _dir, _) = at_the_gate(two()).await;
    d.restart().await;
    let client = d.client().await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(get(&client, 1).await.status, WorkflowStatus::WaitingGate);
    let (id, _) = gate(&client).await;
    harness::resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("passed");
    until(&client, 1, WorkflowStatus::Completed).await;
}

/// An answer whose run no longer waits at that very attempt is refused,
/// and changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_to_a_gate_its_run_has_left_is_refused() {
    let (mut d, _dir, _) = at_the_gate(two()).await;
    let (id, _) = gate(&d.client().await).await;
    for (sql, why) in [
        (
            "UPDATE workflow_runs SET status = 'paused'",
            "workflow run #1 is paused; only one waiting at a gate takes an answer",
        ),
        (
            "UPDATE workflow_steps SET status = 'passed' WHERE step = 'approve'",
            "workflow run #1 doesn't wait at `approve` (attempt 1) now",
        ),
    ] {
        d.stop().await;
        let left = move |tx: &mut forge_store::Tx<'_>| {
            tx.conn()
                .execute("UPDATE workflow_runs SET status = 'waiting_gate'", [])?;
            tx.conn().execute(
                "UPDATE workflow_steps SET status = 'running' WHERE step = 'approve'",
                [],
            )?;
            tx.conn().execute(sql, [])?;
            Ok(())
        };
        d.store().write(0, left).await.expect("left the gate");
        d.restart().await;
        let client = d.client().await;
        let refused = harness::resolve(&client, id, GrantScope::Once, None).await;
        let refused = refused.expect_err(why);
        assert_eq!(refused.code, code::CONFLICT);
        assert!(refused.message.contains(why), "{}", refused.message);
        let still = asks(&client, false).await;
        assert!(still.iter().any(|a| a.id == id), "still open");
    }
}
