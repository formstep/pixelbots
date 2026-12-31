//! A workflow's gate (ADR 17): a step that waits for your OK. Reaching it
//! begins its attempt, asks you in Waiting and has the run wait
//! (`waiting_gate`), all in one transaction, so a forged that stops and
//! starts again finds the run waiting and the ask open. Only your answer
//! moves it: a pause, a resume or a look don't. A yes passes the step and
//! the run goes on; a no stops it, which is no failure, and the run pauses
//! for you, so resuming it asks again.

use super::{pause, say, work};
use forge_core::IdGen;
use forge_core::approval::{GateAsk, Resolution, Via, YesNo};
use forge_core::workflow::{AttemptStatus, WorkflowStatus};
use forge_store::approvals::{self, Approval};
use forge_store::workflow_runs::{self, Attempt, Ended, WorkflowRun};
use forge_store::{StoreError, Tx};
use serde_json::Value;

/// Ask for your OK at attempt `attempt` of the gate `step`; `attempts` are
/// the run's so far, which say where its branch is.
pub(super) fn ask(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    run: &WorkflowRun,
    step: &str,
    attempt: u32,
    attempts: &[Attempt],
) -> Result<(), StoreError> {
    workflow_runs::start_attempt(tx, run, step, attempt, None)?;
    let gate = GateAsk {
        workflow: run.workflow.clone(),
        run: run.number,
        step: step.into(),
        attempt,
        card: run.card,
        commit: work::tip(run, attempts),
    };
    approvals::ask_at_gate(tx, &gate, &run.id, &run.channel)?;
    workflow_runs::set_status(tx, &run.id, WorkflowStatus::WaitingGate, None)?;
    let text = format!(
        "workflow `{}` #{} waits for your OK at `{step}`: answer it in Waiting.",
        run.workflow, run.number
    );
    say(tx, ids, run, &text)
}

/// Your answer to `approval`, the gate `gate`'s ask, on the phone `via` says
/// or on this Mac: refused unless its run waits at that very attempt. The run
/// goes on or pauses by it.
pub fn answer(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    approval: &Approval,
    gate: &GateAsk,
    (yes, via): (YesNo, Option<&Via>),
) -> Result<Approval, StoreError> {
    let id = approval.workflow_run_id.as_deref().ok_or_else(|| {
        StoreError::Corrupt(format!("gate {} names no workflow run", approval.id))
    })?;
    let run = workflow_runs::get(tx.conn(), id)?
        .ok_or_else(|| StoreError::NotFound(format!("workflow run #{}", gate.run)))?;
    if run.status != WorkflowStatus::WaitingGate {
        return Err(StoreError::Conflict(format!(
            "workflow run #{} is {}; only one waiting at a gate takes an answer",
            run.number, run.status
        )));
    }
    let attempts = workflow_runs::attempts(tx.conn(), &run.id)?;
    let here = attempts.last().is_some_and(|a| {
        a.status == AttemptStatus::Running && a.step == gate.step && a.attempt == gate.attempt
    });
    if !here {
        return Err(StoreError::Conflict(format!(
            "workflow run #{} doesn't wait at `{}` (attempt {}) now",
            run.number, gate.step, gate.attempt
        )));
    }
    let answered = approvals::answer_from(tx, approval.id, &Resolution::yes_no(yes), via)?;
    let step = gate.step.as_str();
    match yes {
        YesNo::Yes => {
            workflow_runs::end_attempt(tx, &run, step, gate.attempt, Ended::Passed(&Value::Null))?;
            workflow_runs::set_status(tx, &run.id, WorkflowStatus::Running, None)?;
            let text = format!(
                "workflow `{}` #{} goes on: you passed `{step}`.",
                run.workflow, run.number
            );
            say(tx, ids, &run, &text)?;
        }
        YesNo::No => {
            let why = format!("you stopped it at `{step}`");
            workflow_runs::end_attempt(tx, &run, step, gate.attempt, Ended::Stopped(&why))?;
            pause(tx, ids, &run, &why)?;
        }
    }
    Ok(answered)
}
