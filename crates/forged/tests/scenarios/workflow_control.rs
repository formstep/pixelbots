//! What you do to a workflow run (spec §9.2, §14.2): see the factory's
//! workflows and its runs, pause a run, resume it, cancel it; each refused
//! where the run's status doesn't let it be done.

use crate::automations::{MANY_LOOKS, project};
use crate::harness::{self, Daemon};
use crate::workflows::{TWO, begin, get, start, tried, until, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    AttemptStatus, FactoryParams, GrantScope, RunStatus, WorkflowInfo, WorkflowRunInfo,
    WorkflowRunParams, WorkflowRunsParams, WorkflowStatus, code, method,
};

async fn control(
    client: &Client,
    method: &str,
    number: u64,
) -> Result<WorkflowRunInfo, (i64, String)> {
    let params = WorkflowRunParams {
        factory: None,
        number,
    };
    let done = client.call(method, params).await;
    done.map_err(|e| match e {
        forge::ClientError::Rpc(e) => (e.code, e.message),
        other => panic!("{other}"),
    })
}

/// Wait for run `number` to complete.
async fn completed(client: &Client, number: u64) {
    let waited = tokio::time::timeout(harness::WAIT, async {
        while harness::run_detail(client, number).await.run.status != RunStatus::Completed {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    });
    waited.await.expect("it completes");
}

/// The plan step's run asks before its command, so the run is under way
/// while you act on its workflow run.
fn asks_first() -> [FakeTurn; 4] {
    [
        harness::command("ls"),
        FakeTurn::text("Planned."),
        FakeTurn::text("Built."),
        FakeTurn::text("Spare."),
    ]
}

/// A paused run starts no step more, though the step under way ends; a
/// resumed one goes on from there. You see the workflows and the runs.
#[tokio::test(flavor = "multi_thread")]
async fn you_pause_and_resume_a_workflow_run() {
    let d = Daemon::start_with(asks_first(), |f| workflow(f, "two", TWO)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let workflows: Vec<WorkflowInfo> = client
        .call(method::WORKFLOW_LIST, FactoryParams { factory: None })
        .await
        .expect("workflow.list");
    let two = workflows.iter().find(|w| w.id == "two").expect("two");
    assert_eq!(
        (two.workspace.as_str(), two.steps.clone()),
        ("branch", vec!["plan".into(), "build".into()])
    );

    let started = start(&client, begin("two", Some("app")))
        .await
        .expect("it starts");
    let n = started.number;
    let asked = harness::next_ask(&mut notes).await;
    let paused = control(&client, method::WORKFLOW_PAUSE, n)
        .await
        .expect("paused");
    assert_eq!(
        (paused.status, paused.error.as_deref()),
        (WorkflowStatus::Paused, Some("you paused it"))
    );
    harness::resolve(&client, asked, GrantScope::Once, None)
        .await
        .expect("allowed once");
    completed(&client, 1).await;
    tokio::time::sleep(MANY_LOOKS).await;
    let held = get(&client, n).await;
    assert_eq!(held.status, WorkflowStatus::Paused);
    assert_eq!(
        tried(&held),
        [("plan", 1, AttemptStatus::Running)],
        "no step more"
    );

    let resumed = control(&client, method::WORKFLOW_RESUME, n)
        .await
        .expect("resumed");
    assert_eq!(
        (resumed.status, resumed.round),
        (WorkflowStatus::Running, 2)
    );
    let done = until(&client, n, WorkflowStatus::Completed).await;
    let ok = AttemptStatus::Passed;
    assert_eq!(tried(&done), [("plan", 1, ok), ("build", 1, ok)]);
    let listed: Vec<WorkflowRunInfo> = client
        .call(
            method::WORKFLOW_RUNS,
            WorkflowRunsParams {
                factory: None,
                limit: 10,
            },
        )
        .await
        .expect("workflow.runs");
    assert_eq!(listed.iter().map(|r| r.number).collect::<Vec<_>>(), [n]);
}

/// A cancelled run ends, and so does its step's run; nothing starts after.
#[tokio::test(flavor = "multi_thread")]
async fn you_cancel_a_workflow_run_and_its_step() {
    let d = Daemon::start_with(asks_first(), |f| workflow(f, "two", TWO)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let started = start(&client, begin("two", Some("app")))
        .await
        .expect("it starts");
    let n = started.number;
    harness::next_ask(&mut notes).await;

    let cancelled = control(&client, method::WORKFLOW_CANCEL, n)
        .await
        .expect("cancelled");
    assert_eq!(cancelled.status, WorkflowStatus::Cancelled);
    assert_eq!(tried(&cancelled), [("plan", 1, AttemptStatus::Stopped)]);
    let step = harness::run_detail(&client, 1).await;
    assert_eq!(step.run.status, RunStatus::Cancelled);
    tokio::time::sleep(MANY_LOOKS).await;
    let after = get(&client, n).await;
    assert_eq!(after.attempts.len(), 1, "no step more");
}

/// Each is refused where the run's status doesn't let it be done, and for
/// a run that isn't there.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_workflow_run_s_status_refuses() {
    let d = Daemon::start_with(asks_first(), |f| workflow(f, "two", TWO)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let n = start(&client, begin("two", Some("app")))
        .await
        .expect("it starts")
        .number;
    harness::next_ask(&mut notes).await;

    let refused = |said: &str| (code::CONFLICT, format!("workflow run #{n} is {said}"));
    let resume = control(&client, method::WORKFLOW_RESUME, n)
        .await
        .expect_err("running");
    assert_eq!(resume, refused("running; only a paused one can be resumed"));
    control(&client, method::WORKFLOW_PAUSE, n)
        .await
        .expect("paused");
    let pause = control(&client, method::WORKFLOW_PAUSE, n)
        .await
        .expect_err("paused");
    assert_eq!(pause, refused("paused; only a running one can be paused"));
    control(&client, method::WORKFLOW_CANCEL, n)
        .await
        .expect("cancelled");
    for (m, only) in [
        (method::WORKFLOW_PAUSE, "running one can be paused"),
        (method::WORKFLOW_RESUME, "paused one can be resumed"),
        (
            method::WORKFLOW_CANCEL,
            "running or paused one can be cancelled",
        ),
    ] {
        let again = control(&client, m, n).await.expect_err(m);
        assert_eq!(again, refused(&format!("cancelled; only a {only}")), "{m}");
    }
    let missing = control(&client, method::WORKFLOW_CANCEL, 99)
        .await
        .expect_err("none");
    assert_eq!(missing.0, code::NOT_FOUND, "{missing:?}");
}
