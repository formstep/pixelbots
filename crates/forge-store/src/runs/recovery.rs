//! What becomes of the runs an unclean stop cut off (spec §7.4).

use super::{Run, at_limit, event_data, must_get, set_status, subject, with_status};
use crate::{Result, Tx, steps};
use forge_core::run::{RunMode, RunStatus, StepKind, WaitReason, WorkspaceKind};
use rusqlite::{Connection, params};
use serde_json::json;

/// Why a roll call that forged's stop cut off failed.
pub const CUT_OFF: &str = "forged stopped before it answered";

/// After an unclean stop: runs that were going become `interrupted`.
///
/// That is every run that was running, or waiting on something only a live
/// run can wait for (its session's start); their unfinished steps become
/// `unknown`. Nothing is retried. A run waiting for your answer keeps
/// waiting: the answer starts it again. So does one waiting for your limit
/// to reset, once its time is kept ([`at_limit`]). An automated run that
/// [`goes_on`] is `queued` again at once. A roll call has `failed`: its
/// answer would come too late to be one, and it never waits for you (spec
/// §6.2).
pub fn recover_after_crash(tx: &mut Tx<'_>) -> Result<Vec<Run>> {
    let at_limit = at_limit::waiting_for_reset(tx.conn())?;
    let keeps_waiting = |run: &Run| {
        run.wait_reason.is_some_and(WaitReason::outlives_forged)
            || at_limit.iter().any(|(id, _)| *id == run.id)
    };
    let stuck: Vec<Run> = with_status(tx.conn(), &[RunStatus::Running, RunStatus::Waiting])?
        .into_iter()
        .filter(|run| run.status == RunStatus::Running || !keeps_waiting(run))
        .collect();
    let mut recovered = Vec::with_capacity(stuck.len());
    for run in stuck {
        let unknown_steps = steps::mark_unknown(tx, &run.id)?;
        // What a command it was running moved can't be known (ADR 13).
        if run.workspace != WorkspaceKind::None
            && cut_short_a_command(tx.conn(), &run.id, &unknown_steps)?
        {
            crate::run_moves::unsettle(tx, &run.id)?;
        }
        if run.mode == RunMode::RollCall {
            let failed = RunStatus::Failed;
            recovered.push(set_status(tx, &run.id, failed, None, Some(CUT_OFF))?);
            continue;
        }
        tx.conn().execute(
            "UPDATE runs SET status = 'interrupted', wait_reason = NULL, updated_at = ?2 WHERE id = ?1",
            params![run.id, tx.now_ms()],
        )?;
        let run = must_get(tx.conn(), &run.id)?;
        let mut data = event_data(&run);
        data["unknown_steps"] = json!(unknown_steps);
        tx.event("run.interrupted", &subject(&run), data)?;
        recovered.push(if goes_on(tx.conn(), &run, &unknown_steps)? {
            let gone_on = "UPDATE runs SET went_on = 1 WHERE id = ?1";
            tx.conn().execute(gone_on, [&run.id])?;
            set_status(tx, &run.id, RunStatus::Queued, None, None)?
        } else {
            run
        });
    }
    Ok(recovered)
}

/// Whether any of the steps `unknown` of a run ran a command line: what it
/// moved wasn't recorded. No other tool moves refs.
fn cut_short_a_command(conn: &Connection, run_id: &str, unknown: &[i64]) -> Result<bool> {
    for &n in unknown {
        let step = steps::get(conn, run_id, n)?;
        if step.is_some_and(|s| {
            s.kind == StepKind::ToolCall && s.tool.as_deref() == Some("run_command")
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether an interrupted run goes on without you: an automated one, once,
/// if nothing it was at could have changed anything (spec §7.4): its last
/// step, and each whose outcome is `unknown`, was a model call or a read.
fn goes_on(conn: &Connection, run: &Run, unknown: &[i64]) -> Result<bool> {
    if !matches!(run.mode, RunMode::Automated | RunMode::WorkflowStep) {
        return Ok(false);
    }
    let went_on = "SELECT went_on FROM runs WHERE id = ?1";
    if conn.query_row(went_on, [&run.id], |r| r.get(0))? {
        return Ok(false);
    }
    let steps = steps::list(conn, &run.id)?;
    let last = steps.last().map(|s| s.n);
    Ok(steps
        .iter()
        .filter(|s| last == Some(s.n) || unknown.contains(&s.n))
        .all(|s| !s.side_effect))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{model_turn, new_run};
    use super::super::{NewRun, get, insert};
    use super::*;
    use crate::steps::NewStep;
    use crate::testing::store;
    use forge_core::run::StepStatus;

    /// Each is a run a crash cut off: how it was started, and its steps, by
    /// whether each had a side effect and finished.
    #[tokio::test]
    async fn an_automated_run_cut_off_at_a_read_goes_on_once() {
        let (_dir, store) = store().await;
        let call = |run_id, side_effect| NewStep {
            kind: StepKind::ToolCall,
            side_effect,
            ..model_turn(run_id)
        };
        for (id, mode, cut_off, goes_on) in [
            ("model", RunMode::Automated, &[(false, false)][..], true),
            ("none", RunMode::Automated, &[], true),
            (
                "read",
                RunMode::Automated,
                &[(true, true), (false, true)],
                true,
            ),
            (
                "wrote",
                RunMode::Automated,
                &[(false, true), (true, true)],
                false,
            ),
            (
                "writing",
                RunMode::Automated,
                &[(true, false), (false, true)],
                false,
            ),
            ("yours", RunMode::Interactive, &[(false, false)], false),
            ("step", RunMode::WorkflowStep, &[(false, false)], true),
            ("step-wrote", RunMode::WorkflowStep, &[(true, true)], false),
        ] {
            let crash = move |tx: &mut Tx<'_>| {
                insert(
                    tx,
                    NewRun {
                        mode,
                        ..new_run(id)
                    },
                )?;
                set_status(tx, id, RunStatus::Running, None, None)?;
                for (side_effect, finished) in cut_off {
                    let n = steps::start(tx, call(id, *side_effect))?;
                    if *finished {
                        steps::finish(tx, id, n, StepStatus::Finished, None)?;
                    }
                }
                let runs = recover_after_crash(tx)?;
                // The next time is for you to look at.
                if runs[0].status == RunStatus::Queued {
                    set_status(tx, id, RunStatus::Running, None, None)?;
                    let again = recover_after_crash(tx)?;
                    assert_eq!(again[0].status, RunStatus::Interrupted, "{id}");
                }
                Ok(runs)
            };
            let (runs, _) = store.write(5, crash).await.unwrap();
            let went_on = runs[0].status == RunStatus::Queued;
            assert_eq!((runs.len(), went_on), (1, goes_on), "{id}");
        }
    }

    /// A roll call a crash cut off is over, whatever it was at; one that
    /// hadn't started goes on.
    #[tokio::test]
    async fn a_roll_call_that_was_cut_off_has_failed_and_waits_for_nobody() {
        let (_dir, store) = store().await;
        let (recovered, _) = store
            .write(5, |tx| {
                for id in ["reading", "at-the-limit", "queued"] {
                    let mode = RunMode::RollCall;
                    insert(
                        tx,
                        NewRun {
                            mode,
                            ..new_run(id)
                        },
                    )?;
                }
                for id in ["reading", "at-the-limit"] {
                    set_status(tx, id, RunStatus::Running, None, None)?;
                    steps::start(tx, model_turn(id))?;
                }
                let limit = Some(WaitReason::Provider);
                set_status(tx, "at-the-limit", RunStatus::Waiting, limit, None)?;
                recover_after_crash(tx)
            })
            .await
            .unwrap();
        assert_eq!(recovered.len(), 2, "{recovered:?}");
        for run in recovered {
            let is = (run.status, run.wait_reason, run.error.as_deref());
            assert_eq!(is, (RunStatus::Failed, None, Some(CUT_OFF)), "{}", run.id);
            assert_eq!(run.finished_at_ms, Some(5));
            let id = run.id.clone();
            let steps = store.read(move |c| steps::list(c, &id)).await.unwrap();
            assert_eq!(steps[0].status, StepStatus::Unknown);
        }
        let queued = store.read(|c| get(c, "queued")).await.unwrap().unwrap();
        assert_eq!(queued.status, RunStatus::Queued);
    }

    #[tokio::test]
    async fn crash_recovery_interrupts_runs_and_marks_steps_unknown() {
        let (_dir, store) = store().await;
        store
            .write(5, |tx| {
                insert(tx, new_run("a"))?;
                set_status(tx, "a", RunStatus::Running, None, None)?;
                let n = steps::start(tx, model_turn("a"))?;
                steps::finish(tx, "a", n, StepStatus::Finished, Some("ok"))?;
                steps::start(tx, model_turn("a"))?;
                insert(tx, new_run("b"))?;
                Ok(())
            })
            .await
            .unwrap();

        let (runs, events) = store.write(10, recover_after_crash).await.unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, RunStatus::Interrupted);
        assert_eq!(events[0].data["unknown_steps"], json!([2]));

        let statuses: Vec<_> = store
            .read(|c| steps::list(c, "a"))
            .await
            .unwrap()
            .into_iter()
            .map(|s| s.status)
            .collect();
        assert_eq!(statuses, [StepStatus::Finished, StepStatus::Unknown]);
        let b = store.read(|c| get(c, "b")).await.unwrap().unwrap();
        assert_eq!(b.status, RunStatus::Queued, "queued runs aren't touched");

        let (resumed, _) = store
            .write(11, |tx| set_status(tx, "a", RunStatus::Queued, None, None))
            .await
            .unwrap();
        assert_eq!(resumed.status, RunStatus::Queued);
    }

    /// A run cut short in a tool, in a folder, is unsettled: what its
    /// command moved can't be known (ADR 13). One cut short thinking, or
    /// with no folder, isn't.
    #[tokio::test]
    async fn a_run_cut_short_in_a_command_is_unsettled() {
        let (_dir, store) = store().await;
        let tool = |run_id, tool| NewStep {
            kind: StepKind::ToolCall,
            tool: Some(tool),
            ..model_turn(run_id)
        };
        store
            .write(5, move |tx| {
                let (checkout, none) = (WorkspaceKind::Checkout, WorkspaceKind::None);
                for (id, workspace, step) in [
                    ("command", checkout, tool("command", "run_command")),
                    ("writing", checkout, tool("writing", "write_file")),
                    ("thinking", checkout, model_turn("thinking")),
                    ("nowhere", none, tool("nowhere", "run_command")),
                ] {
                    insert(
                        tx,
                        NewRun {
                            workspace,
                            ..new_run(id)
                        },
                    )?;
                    set_status(tx, id, RunStatus::Running, None, None)?;
                    steps::start(tx, step)?;
                }
                recover_after_crash(tx).map(drop)
            })
            .await
            .unwrap();
        let marks = store.read(crate::run_moves::marks).await.unwrap();
        let ids: Vec<&str> = marks.iter().map(|m| m.run.id.as_str()).collect();
        assert_eq!(
            ids,
            ["command"],
            "not writing, thinking, nor with no folder"
        );
    }

    #[tokio::test]
    async fn runs_waiting_for_you_survive_a_crash() {
        let (_dir, store) = store().await;
        store
            .write(5, |tx| {
                for (id, reason) in [
                    ("asks", WaitReason::Permission),
                    ("rate", WaitReason::Provider),
                    ("starts", WaitReason::Start),
                ] {
                    insert(tx, new_run(id))?;
                    set_status(tx, id, RunStatus::Running, None, None)?;
                    set_status(tx, id, RunStatus::Waiting, Some(reason), None)?;
                }
                Ok(())
            })
            .await
            .unwrap();
        let (runs, _) = store.write(10, recover_after_crash).await.unwrap();
        let ids: Vec<&str> = runs.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["rate", "starts"], "only a live wait is cut off");
        let asks = store.read(|c| get(c, "asks")).await.unwrap().unwrap();
        assert_eq!(
            (asks.status, asks.wait_reason),
            (RunStatus::Waiting, Some(WaitReason::Permission))
        );
    }
}
