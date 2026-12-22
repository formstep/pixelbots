//! What you do to a workflow run (spec §9.2): pause it, resume it, cancel
//! it. Each checks the run's status and changes it in one transaction, so
//! two that race do one thing.

use super::{pause, say};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_core::workflow::{AttemptStatus, WorkflowStatus};
use forge_store::workflow_runs::{self, Ended, WorkflowRun};
use forge_store::{StoreError, runs};
use std::sync::Arc;

/// Why a workflow run you paused is paused, as its `error` says: the
/// board tells a run you paused from one whose step asks you by it.
pub const YOU_PAUSED: &str = "you paused it";

/// What you do to a workflow run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// It starts no step more; the step under way goes on to its end.
    Pause,
    /// It goes on, and its steps get their attempts again.
    Resume,
    /// It ends, and its step's run is stopped.
    Cancel,
}

/// Do `what` to workflow run `number`. A run it can't be done to is a
/// [`StoreError::Conflict`] saying why.
pub async fn control(
    daemon: &Daemon,
    host: &FactoryHost,
    number: i64,
    what: Control,
) -> Result<WorkflowRun, StoreError> {
    let ids = Arc::clone(&daemon.ids);
    let (run, step_run) = host
        .write(daemon.now_ms(), move |tx| {
            let run = workflow_runs::by_number(tx.conn(), number)?.ok_or_else(|| {
                StoreError::NotFound(format!("there's no workflow run #{number}"))
            })?;
            let refused = |only: &str| {
                StoreError::Conflict(format!(
                    "workflow run #{number} is {}; only a {only}",
                    run.status
                ))
            };
            let mut step_run = None;
            match what {
                Control::Pause if run.status != WorkflowStatus::Running => {
                    return Err(refused("running one can be paused"));
                }
                Control::Resume if run.status != WorkflowStatus::Paused => {
                    return Err(refused("paused one can be resumed"));
                }
                Control::Cancel if run.status.is_over() => {
                    return Err(refused("running or paused one can be cancelled"));
                }
                Control::Pause => pause(tx, &*ids, &run, YOU_PAUSED)?,
                Control::Resume => {
                    workflow_runs::set_status(tx, &run.id, WorkflowStatus::Running, None)?;
                    let text = format!(
                        "workflow `{}` #{number} goes on: you resumed it.",
                        run.workflow
                    );
                    say(tx, &*ids, &run, &text)?;
                }
                Control::Cancel => {
                    step_run = stop_attempt(tx, &run)?;
                    // A gate's ask can't be answered once its run is over.
                    forge_store::approvals::expire_for_workflow_run(tx, &run.id)?;
                    let why = "you cancelled it";
                    workflow_runs::set_status(tx, &run.id, WorkflowStatus::Cancelled, Some(why))?;
                    let text =
                        format!("workflow `{}` #{number} is cancelled: {why}.", run.workflow);
                    say(tx, &*ids, &run, &text)?;
                }
            }
            let now = workflow_runs::get(tx.conn(), &run.id)?
                .ok_or_else(|| StoreError::NotFound(format!("workflow run #{number}")))?;
            Ok((now, step_run))
        })
        .await?;
    if what == Control::Cancel {
        super::check::stop(daemon, &run.id);
    }
    if let Some(step_run) = step_run {
        match crate::runs::cancel(daemon, host, &step_run).await {
            // It ended meanwhile, by itself: the workflow run is cancelled
            // all the same.
            Ok(_) | Err(StoreError::Conflict(_)) => {}
            Err(e) => return Err(e),
        }
    }
    if what == Control::Resume {
        daemon.workflows.notify_one();
    }
    Ok(run)
}

/// End the attempt under way in `run`, as you stopped it: its step's run,
/// if it has one that hasn't ended, to be stopped.
fn stop_attempt(
    tx: &mut forge_store::Tx<'_>,
    run: &WorkflowRun,
) -> Result<Option<runs::Run>, StoreError> {
    let attempts = workflow_runs::attempts(tx.conn(), &run.id)?;
    let Some(last) = attempts
        .last()
        .filter(|a| a.status == AttemptStatus::Running)
    else {
        return Ok(None);
    };
    let how = Ended::Stopped("you cancelled the workflow run");
    workflow_runs::end_attempt(tx, run, &last.step, last.attempt, how)?;
    let step_run = last.run_id.as_deref().map(|id| runs::get(tx.conn(), id));
    let step_run = step_run.transpose()?.flatten();
    Ok(step_run.filter(|r| !r.status.is_terminal()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::forged_with_factory;
    use forge_core::authz::Authorization;
    use forge_core::run::{RunMode, RunStatus, WorkspaceKind};
    use forge_store::runs::NewRun;
    use forge_store::workflow_runs::NewWorkflowRun;

    /// The step's run may end by itself between the write that cancels the
    /// workflow run and the stop of that run: here a trigger ends it the
    /// moment the workflow run is cancelled. The workflow run is cancelled
    /// all the same, and that's the answer.
    #[tokio::test]
    async fn a_cancel_whose_steps_run_ended_meanwhile_is_still_a_cancel() {
        let (_home, daemon, host) = forged_with_factory().await;
        let made = host.write(1, |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            forge_store::channels::ensure(tx, "all", "factory")?;
            let number = workflow_runs::number(tx)?;
            let new = NewWorkflowRun {
                id: "w",
                number,
                workflow: "two",
                version: 1,
                config_snapshot: "snap",
                inputs: &serde_json::Value::Null,
                channel: "all",
                project: None,
                card: None,
                worktree: None,
                authorization: Authorization::YouConfirmed,
                chain: None,
                budget_tokens: 1000,
                automation: None,
            };
            let workflow = workflow_runs::insert(tx, new)?;
            let step = NewRun {
                id: "step",
                bot: "developer",
                channel: "all",
                authorization: Authorization::Workflow,
                mode: RunMode::WorkflowStep,
                workspace: WorkspaceKind::None,
                parent: None,
                trigger_message: None,
                config_snapshot: "snap",
                budget_tokens: 1000,
                budget: None,
                project: None,
                workspace_path: None,
                card: None,
                automation: None,
                at_commit: None,
                workflow: Some(&workflow),
            };
            runs::insert(tx, step)?;
            workflow_runs::start_attempt(tx, &workflow, "plan", 1, Some("step"))?;
            tx.conn().execute_batch(
                "CREATE TRIGGER the_step_ends AFTER UPDATE OF status ON workflow_runs
                 WHEN NEW.status = 'cancelled'
                 BEGIN UPDATE runs SET status = 'completed' WHERE id = 'step'; END",
            )?;
            Ok(number)
        });
        let number = made.await.expect("a workflow run at its first step");

        let cancelled = control(&daemon, &host, number, Control::Cancel).await;

        let cancelled = cancelled.expect("it's cancelled");
        assert_eq!(cancelled.status, WorkflowStatus::Cancelled);
        let step = host.store.read(|c| runs::get(c, "step")).await;
        let step = step.expect("read").expect("the step's run");
        assert_eq!(step.status, RunStatus::Completed, "it ended by itself");
    }
}
