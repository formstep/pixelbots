use super::*;
use crate::runs::{self, NewRun, StartedBy};
use crate::testing::store;
use forge_core::run::{RunMode, WorkspaceKind};

fn new_workflow<'a>(
    id: &'a str,
    inputs: &'a Value,
    chain: Option<(&'a str, i64)>,
) -> NewWorkflowRun<'a> {
    NewWorkflowRun {
        id,
        number: 1,
        workflow: "build-feature",
        version: 1,
        config_snapshot: "snap",
        inputs,
        channel: "all",
        project: "shop",
        card: Some(7),
        worktree: Some(Worktree {
            path: "/w/wf",
            branch: "forge/build-feature-1",
        }),
        authorization: Authorization::Workflow,
        chain,
        budget_tokens: 2_000_000,
        routine: None,
    }
}

fn step_run<'a>(id: &'a str, workflow: &'a WorkflowRun) -> NewRun<'a> {
    NewRun {
        id,
        bot: "developer",
        channel: "all",
        authorization: Authorization::Workflow,
        mode: RunMode::WorkflowStep,
        workspace: WorkspaceKind::Branch,
        started_by: StartedBy::Step(workflow),
        config_snapshot: "snap",
        budget_tokens: 1000,
        project: "shop",
        workspace_path: None,
        budget: None,
    }
}

/// A workflow run starts in its chain, and each attempt at a step is kept
/// with its outcome; a step's run is in the workflow run's chain, at its
/// depth, not one deeper.
#[tokio::test]
async fn a_workflow_run_keeps_each_attempt_at_each_step() {
    let (_dir, store) = store().await;
    let (wf, attempts, run) = store
        .write(5, |tx| {
            let inputs = json!({ "card": 7 });
            let wf = insert(tx, new_workflow("wf", &inputs, Some(("root-run", 2))))?;
            runs::insert(tx, step_run("r1", &wf))?;
            // A run it leads to, a question it asks, is of the workflow too.
            let r1 = runs::get(tx.conn(), "r1")?.expect("r1");
            let asked = NewRun {
                started_by: StartedBy::Question(&r1),
                mode: RunMode::Question,
                ..step_run("q1", &wf)
            };
            let q1 = runs::insert(tx, asked)?;
            assert_eq!(q1.workflow_run.as_deref(), Some("wf"));
            assert_eq!((q1.root_id.as_str(), q1.depth), ("root-run", 3));
            assert!(q1.unattended() && r1.unattended());
            start_attempt(tx, &wf, "build", 1, Some("r1"))?;
            end_attempt(tx, &wf, "build", 1, Ended::Failed("the tests failed"))?;
            start_attempt(tx, &wf, "build", 2, None)?;
            let done = json!({ "summary": "done" });
            end_attempt(tx, &wf, "build", 2, Ended::Passed(&done))?;
            let attempts = attempts(tx.conn(), "wf")?;
            let run = runs::get(tx.conn(), "r1")?.expect("there");
            Ok((get(tx.conn(), "wf")?.expect("there"), attempts, run))
        })
        .await
        .unwrap()
        .0;
    assert_eq!((wf.number, wf.status), (1, WorkflowStatus::Running));
    assert_eq!((wf.root_id.as_str(), wf.depth), ("root-run", 2));
    assert_eq!(wf.inputs, json!({ "card": 7 }));
    assert_eq!(wf.branch.as_deref(), Some("forge/build-feature-1"));
    assert_eq!((run.root_id.as_str(), run.depth), ("root-run", 2));
    let seen: Vec<_> = attempts
        .iter()
        .map(|a| (a.step.as_str(), a.attempt, a.status, a.error.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            ("build", 1, AttemptStatus::Failed, Some("the tests failed")),
            ("build", 2, AttemptStatus::Passed, None)
        ]
    );
    assert_eq!(attempts[1].outputs, Some(json!({ "summary": "done" })));
    let of_run = store
        .read(|c| attempt_of_run(c, "r1"))
        .await
        .unwrap()
        .expect("a step's");
    assert_eq!((of_run.step.as_str(), of_run.attempt), ("build", 1));
}

/// An attempt ends once; a run that has ended doesn't move again; one in
/// no chain is its own root.
#[tokio::test]
async fn what_has_ended_stays_ended() {
    let (_dir, store) = store().await;
    let (wf, twice, again) = store
        .write(5, |tx| {
            let inputs = json!({});
            let wf = insert(tx, new_workflow("wf", &inputs, None))?;
            start_attempt(tx, &wf, "a", 1, None)?;
            end_attempt(tx, &wf, "a", 1, Ended::Passed(&json!({})))?;
            let twice = end_attempt(tx, &wf, "a", 1, Ended::Failed("no"));
            set_status(tx, "wf", WorkflowStatus::Paused, Some("step `a` failed"))?;
            let wf = set_status(tx, "wf", WorkflowStatus::Running, None)?;
            assert_eq!(wf.round, 2, "resumed");
            start_attempt(tx, &wf, "b", 1, None)?;
            end_attempt(tx, &wf, "b", 1, Ended::Stopped("you stopped it"))?;
            let b = attempts(tx.conn(), "wf")?.pop().expect("b's");
            assert_eq!((b.round, b.status), (2, AttemptStatus::Stopped));
            let wf = set_status(tx, "wf", WorkflowStatus::Completed, None)?;
            let again = set_status(tx, "wf", WorkflowStatus::Running, None);
            Ok((wf, twice, again))
        })
        .await
        .unwrap()
        .0;
    assert!(matches!(twice, Err(StoreError::Conflict(_))));
    assert!(matches!(again, Err(StoreError::Conflict(_))));
    assert_eq!((wf.root_id.as_str(), wf.depth), ("wf", 0));
    assert_eq!(wf.status, WorkflowStatus::Completed);
    assert!(wf.ended_at_ms.is_some());
    let running = store
        .read(|c| with_status(c, WorkflowStatus::Running))
        .await
        .unwrap();
    assert!(running.is_empty());
}

/// Resumed, it stands as what passed left it, until a step is tried again:
/// a fault from before is over.
#[tokio::test]
async fn an_earlier_rounds_fault_doesnt_say_how_it_stands() {
    let (_dir, store) = store().await;
    store
        .write(5, |tx| {
            let inputs = json!({});
            let mut wf = insert(tx, new_workflow("wf", &inputs, None))?;
            let mut says = |step: &str, attempt, ended: Ended<'_>, resumed: bool| {
                let id = format!("{step}-{attempt}");
                runs::insert(tx, step_run(&id, &wf))?;
                start_attempt(tx, &wf, step, attempt, Some(&id))?;
                end_attempt(tx, &wf, step, attempt, ended)?;
                if resumed {
                    set_status(tx, "wf", WorkflowStatus::Paused, Some("it waits"))?;
                    wf = set_status(tx, "wf", WorkflowStatus::Running, None)?;
                }
                last_word(tx.conn(), &wf)
            };
            let broke = Ended::Failed("it broke");
            assert_eq!(says("plan", 1, broke, true)?, None);
            let passed = says("plan", 2, Ended::Passed(&Value::Null), false)?;
            assert_eq!(passed.as_deref(), Some("plan-2"));
            let failed = says("build", 1, broke, false)?;
            assert_eq!(failed.as_deref(), Some("build-1"), "in this round");
            let resumed = says("build", 2, broke, true)?;
            assert_eq!(resumed.as_deref(), Some("plan-2"));
            Ok(())
        })
        .await
        .unwrap();
}

/// A workflow run's branch starts from a commit once its worktree is
/// made, and only once: a look that made it again doesn't move it.
#[tokio::test]
async fn a_worktree_s_base_is_kept_once() {
    let (_dir, store) = store().await;
    let inputs = json!({});
    let (before, made, again) = store
        .write(5, move |tx| {
            let wf = insert(tx, new_workflow("wf", &inputs, None))?;
            // Its card's copy, in place of the one it was started with.
            let copy = Worktree {
                path: "/w/card-7",
                branch: "forge/card-7",
            };
            let made = set_base(tx, "wf", copy, "abc")?;
            let again = set_base(tx, "wf", copy, "def")?;
            Ok((wf.base_sha, made, again.base_sha))
        })
        .await
        .unwrap()
        .0;
    assert_eq!(before, None);
    assert_eq!(made.base_sha.as_deref(), Some("abc"));
    assert_eq!(made.branch.as_deref(), Some("forge/card-7"));
    assert_eq!(again.as_deref(), Some("abc"));
}
