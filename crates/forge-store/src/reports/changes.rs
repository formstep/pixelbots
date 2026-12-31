//! Which committed changes are worth the lead considering for a report.
//!
//! These hooks run with the change, never from a later snapshot. They keep
//! source identities, not prose, and answer-only runs never feed reports.

use super::{Kind, Of, came_out, record_of};
use crate::approvals::Approval;
use crate::runs::Run;
use crate::workflow_runs::{self, WorkflowRun};
use crate::{Result, Tx, cards, runs};
use forge_core::approval::Ask;
use forge_core::board::Column;
use forge_core::chat::Place;
use forge_core::run::{RunMode, RunStatus};
use forge_core::workflow::WorkflowStatus;

/// A workflow step's run is an attempt, which the workflow may retry: how
/// the work stands is the workflow run's to say, once it ends or pauses.
pub(crate) fn run(tx: &mut Tx<'_>, run: &Run) -> Result<()> {
    if run.mode.only_answers() || run.mode == RunMode::WorkflowStep {
        return Ok(());
    }
    let kind = match run.status {
        RunStatus::Failed => Kind::Failed,
        RunStatus::Completed if run.card.is_some() => Kind::Finished,
        _ => return Ok(()),
    };
    let of = run.card.map_or(Of::Nothing, Of::Card);
    known(tx, kind, &format!("run:{}", run.id), of)
}

pub(crate) fn workflow(tx: &mut Tx<'_>, run: &WorkflowRun) -> Result<()> {
    let kind = if workflow_runs::failed(tx.conn(), run)? {
        Kind::Failed
    } else if run.status == WorkflowStatus::Completed && run.card.is_some() {
        Kind::Finished
    } else {
        return Ok(());
    };
    let of = run.card.map_or(Of::Round(run.round), Of::Card);
    known(tx, kind, &format!("workflow:{}", run.id), of)
}

pub(crate) fn asked(tx: &mut Tx<'_>, ask: &Approval) -> Result<()> {
    match ask.ask {
        // Finished work is recorded at its run/workflow's completion, not
        // again when Forge asks whether it is good or asks anew after a move.
        // And whether a new factory's lead may read your code is answered
        // before anything runs, a report too.
        Ask::Done(_) | Ask::ReadCode(_) => return Ok(()),
        _ => {}
    }
    let run = ask
        .run_id
        .as_deref()
        .map(|id| runs::get(tx.conn(), id))
        .transpose()?
        .flatten();
    if run.as_ref().is_some_and(|r| r.mode.only_answers()) {
        return Ok(());
    }
    let card = run
        .and_then(|r| r.card)
        .or_else(|| ask.channel.as_deref().and_then(Place::card_of));
    let of = card.map_or(Of::Nothing, Of::Card);
    known(tx, Kind::NeedsYou, &format!("approval:{}", ask.id), of)
}

/// A stale card reference isn't current work to report. A card already
/// in Done has no new finished work to announce.
fn known(tx: &mut Tx<'_>, kind: Kind, source: &str, of: Of) -> Result<()> {
    if let Of::Card(number) = of {
        let Some(found) = cards::get(tx.conn(), number)? else {
            return Ok(());
        };
        if matches!(kind, Kind::Finished | Kind::Failed) {
            came_out(tx, number, source)?;
        }
        if kind == Kind::Finished && found.column == Column::Done {
            return Ok(());
        }
    }
    record_of(tx, kind, source, of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::make;
    use crate::reports::{self, Batch};
    use crate::runs::{self, NewRun, StartedBy};
    use crate::testing::{insert_run, store};
    use crate::{Connection, approvals};
    use forge_core::approval::{GateAsk, QuestionAsk};
    use forge_core::authz::Authorization;
    use forge_core::run::WorkspaceKind;
    use serde_json::json;

    fn due(conn: &Connection) -> Result<Vec<Batch>> {
        reports::ready(conn, i64::MAX)
    }

    fn working(tx: &mut Tx<'_>, id: &str) -> Result<Run> {
        insert_run(tx, id)?;
        runs::set_status(tx, id, RunStatus::Running, None, None)
    }

    fn on_card(tx: &mut Tx<'_>, id: &str, card: i64) -> Result<Run> {
        runs::insert(
            tx,
            NewRun {
                id,
                bot: "developer",
                channel: &format!("#{card}"),
                authorization: Authorization::System,
                mode: RunMode::Interactive,
                workspace: WorkspaceKind::None,
                started_by: StartedBy::Card {
                    number: card,
                    message: None,
                    by: None,
                },
                config_snapshot: "snap",
                budget_tokens: 1000,
                project: "shop",
                workspace_path: None,
                budget: None,
            },
        )?;
        runs::set_status(tx, id, RunStatus::Running, None, None)
    }

    fn question(tx: &mut Tx<'_>, run: &Run, key: &str) -> Result<Approval> {
        approvals::ask(
            tx,
            approvals::NewApproval {
                ask: &Ask::Question(QuestionAsk {
                    about: "which export".into(),
                    question: "CSV or JSON?".into(),
                    choices: Vec::new(),
                    tainted: false,
                }),
                run_id: Some(&run.id),
                call_key: Some(key),
                requested_by: &run.bot,
                channel: Some(&run.channel),
            },
        )
    }

    #[tokio::test]
    async fn only_a_cards_own_completed_run_reports_finished_work() {
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                let card = make(tx, "Export", Column::InProgress)?;
                let own = on_card(tx, "own", card)?;
                runs::set_status(tx, &own.id, RunStatus::Completed, None, None)?;
                working(tx, "chat")?;
                runs::set_status(tx, "chat", RunStatus::Completed, None, None)?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].items.len(), 1);
        assert_eq!(batches[0].items[0].kind, Kind::Finished);
        assert_eq!(batches[0].items[0].source, "run:own");
        assert_eq!(batches[0].items[0].card, Some(1));
    }

    #[tokio::test]
    async fn a_failure_without_a_card_is_still_a_factory_change() {
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                insert_run(tx, "login")?;
                runs::set_status(tx, "login", RunStatus::Failed, None, Some("sign in"))?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].place, "all");
        assert_eq!(batches[0].items[0].kind, Kind::Failed);
        assert_eq!(batches[0].items[0].source, "run:login");
    }

    #[tokio::test]
    async fn failed_roll_calls_and_questions_never_create_report_loops() {
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                let ordinary = insert_run(tx, "seed")?;
                for (id, mode) in [("report", RunMode::RollCall), ("answer", RunMode::Question)] {
                    let started_by = StartedBy::Question(&ordinary);
                    let run = NewRun {
                        id,
                        bot: "developer",
                        channel: "all",
                        authorization: Authorization::System,
                        mode,
                        workspace: ordinary.workspace,
                        started_by,
                        config_snapshot: "snap",
                        budget_tokens: 1000,
                        project: "shop",
                        workspace_path: None,
                        budget: None,
                    };
                    runs::insert(tx, run)?;
                    runs::set_status(tx, id, RunStatus::Failed, None, Some("cut off"))?;
                }
                due(tx.conn())
            })
            .await
            .unwrap();
        assert!(batches.is_empty(), "{batches:?}");
    }

    #[tokio::test]
    async fn an_ask_from_an_answer_only_run_is_not_a_report_trigger() {
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                let seed = insert_run(tx, "seed")?;
                let answer = runs::insert(
                    tx,
                    NewRun {
                        id: "answer",
                        bot: "developer",
                        channel: "all",
                        authorization: Authorization::System,
                        mode: RunMode::RollCall,
                        workspace: WorkspaceKind::None,
                        started_by: StartedBy::Question(&seed),
                        config_snapshot: "snap",
                        budget_tokens: 1000,
                        project: "shop",
                        workspace_path: None,
                        budget: None,
                    },
                )?;
                // The tool gate refuses this before the store in a live run.
                // The persistence hook must not create report-on-report loops either.
                question(tx, &answer, "bad-call")?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert!(batches.is_empty(), "{batches:?}");
    }

    #[tokio::test]
    async fn cancelled_work_and_a_completion_on_a_done_card_are_not_new_finished_work() {
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                let cancelled = make(tx, "Stopped", Column::InProgress)?;
                on_card(tx, "stopped", cancelled)?;
                runs::set_status(tx, "stopped", RunStatus::Cancelled, None, None)?;
                let done = make(tx, "Already done", Column::Done)?;
                on_card(tx, "old", done)?;
                runs::set_status(tx, "old", RunStatus::Completed, None, None)?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert!(batches.is_empty(), "{batches:?}");
    }

    #[tokio::test]
    async fn asking_done_doesnt_replace_the_finished_fact_with_an_answer_needed_fact() {
        use forge_core::approval::{AfterDone, DoneAsk};
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                let card = make(tx, "Export", Column::InProgress)?;
                on_card(tx, "own", card)?;
                let run = runs::set_status(tx, "own", RunStatus::Completed, None, None)?;
                let ask = DoneAsk {
                    card,
                    version: 1,
                    title: "Export".into(),
                    workflow: None,
                    said: None,
                    tainted: false,
                    edited: Vec::new(),
                    branch: None,
                    after: AfterDone::default(),
                    changed: None,
                    agreed: None,
                    missed: None,
                };
                approvals::ask_done(tx, ask, Some(&run))?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(batches[0].items[0].kind, Kind::Finished);
        assert_eq!(batches[0].items[0].source, "run:own");
    }

    /// A report would start the lead before you've said whether it may read.
    #[tokio::test]
    async fn asking_whether_the_lead_may_read_your_code_is_nothing_to_report() {
        use crate::approvals::NewApproval;
        use forge_core::Slug;
        use forge_core::approval::ReadCodeAsk;
        let (_dir, store) = store().await;
        let ask = Ask::ReadCode(ReadCodeAsk {
            bot: Slug::new("lead").unwrap(),
            folder: "~/git/shop".into(),
        });
        let (batches, _) = store
            .write(100, move |tx| {
                let new = NewApproval {
                    ask: &ask,
                    run_id: None,
                    call_key: None,
                    requested_by: "forge",
                    channel: Some("all"),
                };
                approvals::ask(tx, new)?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert!(batches.is_empty(), "{batches:?}");
    }

    #[tokio::test]
    async fn answered_or_expired_card_asks_do_not_consume_a_later_completion() {
        use forge_core::approval::{Closed, Resolution, Said};
        for closed in [None, Some(Closed::Expired)] {
            let (_dir, store) = store().await;
            let (number, _) = store
                .write(100, |tx| {
                    let number = make(tx, "Export", Column::InProgress)?;
                    let own = on_card(tx, "own", number)?;
                    question(tx, &own, "call-1")?;
                    Ok(number)
                })
                .await
                .unwrap();
            store
                .write(30_100, move |tx| {
                    if let Some(closed) = closed {
                        approvals::close(tx, 1, closed, "forge")?;
                    } else {
                        approvals::answer(
                            tx,
                            1,
                            &Resolution::said(Said::Text("CSV".into())),
                            "you",
                        )?;
                    }
                    let id = due(tx.conn())?[0].id;
                    assert!(reports::queue(tx, id, "empty-report")?);
                    assert!(
                        reports::start(
                            tx,
                            "empty-report",
                            &forge_core::config::ChatSection::default()
                        )?
                        .is_none()
                    );
                    assert_eq!(reports::started_today(tx.conn(), tx.now_ms())?, 0);
                    runs::set_status(tx, "own", RunStatus::Completed, None, None)?;
                    let batch = due(tx.conn())?;
                    assert_eq!(
                        batch.len(),
                        1,
                        "pruning an ended ask must not swallow completion"
                    );
                    assert_eq!(batch[0].items[0].kind, Kind::Finished);
                    assert_eq!(batch[0].items[0].card, Some(number));
                    Ok(())
                })
                .await
                .unwrap();
        }
    }

    /// Each wrap-up tells the outcome of its own round: none for a card
    /// closed by hand, and one that came as the card was done already.
    #[tokio::test]
    async fn a_wrap_up_tells_only_what_came_out_since_the_card_was_reopened() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                let mut new = crate::cards::testing::new("Export", Column::InProgress, None);
                crate::projects::make(
                    tx,
                    &crate::projects::NewProject {
                        name: forge_core::Slug::new("export").unwrap(),
                        about: String::new(),
                        folder: None,
                        columns: None,
                        bots: Vec::new(),
                    },
                )?;
                new.project = "export";
                let card = cards::create(tx, &new, &forge_core::board::Who::You)?.number;
                let move_to = |tx: &mut Tx<'_>, column| {
                    let version = cards::get(tx.conn(), card)?.unwrap().version;
                    cards::move_to(tx, card, version, column, cards::By::You)
                };
                let told = |conn: &Connection| -> Result<Option<String>> {
                    let wrap_up = due(conn)?.remove(0).items.pop().unwrap();
                    assert_eq!(wrap_up.kind, Kind::ProjectDone);
                    reports::outcome(conn, &wrap_up)
                };
                on_card(tx, "first", card)?;
                runs::set_status(tx, "first", RunStatus::Completed, None, None)?;
                move_to(tx, Column::Done)?;
                assert_eq!(told(tx.conn())?.as_deref(), Some("run:first"));

                move_to(tx, Column::Review)?;
                move_to(tx, Column::Done)?;
                assert_eq!(told(tx.conn())?, None, "closed by hand");

                move_to(tx, Column::InProgress)?;
                on_card(tx, "second", card)?;
                move_to(tx, Column::Done)?;
                assert_eq!(told(tx.conn())?, None, "it hasn't ended");
                runs::set_status(tx, "second", RunStatus::Completed, None, None)?;
                assert_eq!(told(tx.conn())?.as_deref(), Some("run:second"));
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn starting_more_card_work_invalidates_outcomes_before_and_during_a_report() {
        for claimed in [false, true] {
            let (_dir, store) = store().await;
            let (number, _) = store
                .write(100, |tx| {
                    let number = make(tx, "Export", Column::InProgress)?;
                    on_card(tx, "first", number)?;
                    runs::set_status(tx, "first", RunStatus::Completed, None, None)?;
                    Ok(number)
                })
                .await
                .unwrap();
            store
                .write(30_100, move |tx| {
                    let id = due(tx.conn())?[0].id;
                    assert!(reports::queue(tx, id, "report")?);
                    let old = if claimed {
                        reports::start(tx, "report", &forge_core::config::ChatSection::default())?
                    } else {
                        None
                    };
                    on_card(tx, "successor", number)?;
                    if let Some(old) = old {
                        assert!(
                            !reports::unchanged(tx.conn(), &old)?,
                            "running prose is stale"
                        );
                    } else {
                        assert!(
                            reports::start(
                                tx,
                                "report",
                                &forge_core::config::ChatSection::default()
                            )?
                            .is_none(),
                            "queued outcome is stale"
                        );
                    }
                    runs::set_status(tx, "successor", RunStatus::Completed, None, None)?;
                    let due = due(tx.conn())?;
                    assert_eq!(due.len(), 1, "new work is a distinct update");
                    assert_eq!(due[0].items[0].source, "run:successor");
                    Ok(())
                })
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn a_new_ask_reports_once_and_keeps_no_copy_of_the_asking_text() {
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                let card = make(tx, "Export", Column::InProgress)?;
                let own = on_card(tx, "own", card)?;
                let ask = question(tx, &own, "call-1")?;
                assert_eq!(ask.ask.kind(), forge_core::approval::ApprovalKind::Question);
                question(tx, &own, "call-2")?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].items.len(), 1);
        assert_eq!(batches[0].items[0].kind, Kind::NeedsYou);
        assert_eq!(batches[0].items[0].source, "approval:2");
    }

    fn flow(tx: &mut Tx<'_>) -> Result<WorkflowRun> {
        let card = make(tx, "Export", Column::InProgress)?;
        flow_of(tx, Some(card))
    }

    #[tokio::test]
    async fn resumed_workflow_work_can_report_after_its_failure_was_consumed() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                flow(tx)?;
                workflow_runs::set_status(
                    tx,
                    "flow",
                    WorkflowStatus::Paused,
                    Some("checks failed"),
                )?;
                Ok(())
            })
            .await
            .unwrap();
        store
            .write(30_100, |tx| {
                let id = due(tx.conn())?[0].id;
                reports::queue(tx, id, "failure-report")?;
                let old = reports::start(
                    tx,
                    "failure-report",
                    &forge_core::config::ChatSection::default(),
                )?
                .unwrap();
                workflow_runs::set_status(tx, "flow", WorkflowStatus::Running, None)?;
                assert!(!reports::unchanged(tx.conn(), &old)?);
                workflow_runs::set_status(tx, "flow", WorkflowStatus::Completed, None)?;
                let next = due(tx.conn())?;
                assert_eq!(next.len(), 1, "resumed work can finish distinctly");
                assert_eq!(next[0].items[0].kind, Kind::Finished);
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn workflow_steps_are_not_finished_cards_but_the_completed_workflow_is() {
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                let workflow = flow(tx)?;
                let seed = insert_run(tx, "seed")?;
                runs::insert(
                    tx,
                    NewRun {
                        id: "step",
                        bot: "developer",
                        channel: "#1",
                        authorization: Authorization::System,
                        mode: RunMode::WorkflowStep,
                        workspace: seed.workspace,
                        started_by: StartedBy::Step(&workflow),
                        config_snapshot: "snap",
                        budget_tokens: 1000,
                        project: "shop",
                        workspace_path: None,
                        budget: None,
                    },
                )?;
                runs::set_status(tx, "step", RunStatus::Running, None, None)?;
                runs::set_status(tx, "step", RunStatus::Completed, None, None)?;
                assert!(due(tx.conn())?.is_empty(), "a step isn't the whole card");
                workflow_runs::set_status(tx, "flow", WorkflowStatus::Completed, None)?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].items[0].kind, Kind::Finished);
        assert_eq!(batches[0].items[0].source, "workflow:flow");
    }

    #[tokio::test]
    async fn workflow_failures_and_gate_asks_are_factory_changes_too() {
        let (_dir, store) = store().await;
        let (batches, _) = store
            .write(100, |tx| {
                let workflow = flow(tx)?;
                workflow_runs::set_status(
                    tx,
                    "flow",
                    WorkflowStatus::Failed,
                    Some("check failed"),
                )?;
                let failed = due(tx.conn())?;
                assert_eq!(failed[0].items[0].kind, Kind::Failed);
                assert_eq!(failed[0].items[0].source, "workflow:flow");
                let gate = GateAsk {
                    run: workflow.number,
                    workflow: "ship".into(),
                    step: "merge".into(),
                    attempt: 1,
                    card: workflow.card,
                    commit: None,
                };
                approvals::ask_at_gate(tx, &gate, "flow", "#1")?;
                due(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].items.len(), 1, "one update for that card");
        assert_eq!(batches[0].items[0].kind, Kind::NeedsYou);
    }

    #[tokio::test]
    async fn a_workflow_pause_reports_a_failure_only_when_something_failed() {
        for (error, reports) in [(None, 0), (Some("checks failed"), 1)] {
            let (_dir, store) = store().await;
            let (batches, _) = store
                .write(100, move |tx| {
                    flow(tx)?;
                    workflow_runs::set_status(tx, "flow", WorkflowStatus::Paused, error)?;
                    due(tx.conn())
                })
                .await
                .unwrap();
            assert_eq!(batches.len(), reports, "{error:?}: {batches:?}");
        }
    }

    /// A workflow run on `card`, or on none, with no step begun yet.
    fn flow_of(tx: &mut Tx<'_>, card: Option<i64>) -> Result<WorkflowRun> {
        let number = workflow_runs::number(tx)?;
        workflow_runs::insert(
            tx,
            workflow_runs::NewWorkflowRun {
                id: "flow",
                number,
                workflow: "ship",
                version: 1,
                config_snapshot: "snap",
                inputs: &json!({}),
                channel: &card.map_or_else(|| "shop".into(), |n| format!("#{n}")),
                project: "shop",
                card,
                worktree: None,
                authorization: Authorization::System,
                chain: None,
                budget_tokens: 1000,
                routine: None,
            },
        )
    }

    /// Attempt `attempt` at its one step, by a bot's run that ends so.
    fn try_step(
        tx: &mut Tx<'_>,
        workflow: &WorkflowRun,
        attempt: u32,
        ends: RunStatus,
    ) -> Result<()> {
        use crate::workflow_runs::Ended;
        let id = format!("step-{attempt}");
        runs::insert(
            tx,
            NewRun {
                id: &id,
                bot: "developer",
                channel: &workflow.channel,
                authorization: Authorization::Workflow,
                mode: RunMode::WorkflowStep,
                workspace: WorkspaceKind::None,
                started_by: StartedBy::Step(workflow),
                config_snapshot: "snap",
                budget_tokens: 1000,
                project: "shop",
                workspace_path: None,
                budget: None,
            },
        )?;
        workflow_runs::start_attempt(tx, workflow, "build", attempt, Some(&id))?;
        runs::set_status(tx, &id, RunStatus::Running, None, None)?;
        runs::set_status(tx, &id, ends, None, None)?;
        let ended = match ends {
            RunStatus::Completed => Ended::Passed(&serde_json::Value::Null),
            RunStatus::Cancelled => Ended::Stopped("you stopped it"),
            _ => Ended::Failed("it broke"),
        };
        workflow_runs::end_attempt(tx, workflow, "build", attempt, ended)
    }

    #[tokio::test]
    async fn a_step_that_failed_and_passed_when_retried_is_no_failure() {
        for on_card in [true, false] {
            let (_dir, store) = store().await;
            store
                .write(100, move |tx| {
                    let card = if on_card {
                        Some(make(tx, "Export", Column::InProgress)?)
                    } else {
                        None
                    };
                    let workflow = flow_of(tx, card)?;
                    try_step(tx, &workflow, 1, RunStatus::Failed)?;
                    assert!(due(tx.conn())?.is_empty(), "the workflow goes on");
                    try_step(tx, &workflow, 2, RunStatus::Completed)?;
                    workflow_runs::set_status(tx, "flow", WorkflowStatus::Completed, None)?;
                    let kinds: Vec<_> = due(tx.conn())?
                        .iter()
                        .flat_map(|b| b.items.iter().map(|i| i.kind))
                        .collect();
                    let finished: &[Kind] = if on_card { &[Kind::Finished] } else { &[] };
                    assert_eq!(kinds, finished, "on a card: {on_card}");
                    Ok(())
                })
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn a_workflow_on_no_card_reports_each_rounds_failure_once() {
        for reported in [true, false] {
            let (_dir, store) = store().await;
            store
                .write(100, |tx| {
                    flow_of(tx, None)?;
                    let failed = Some("checks failed");
                    workflow_runs::set_status(tx, "flow", WorkflowStatus::Paused, failed)?;
                    Ok(())
                })
                .await
                .unwrap();
            store
                .write(30_100, move |tx| {
                    let settings = forge_core::config::ChatSection::default();
                    let id = due(tx.conn())?[0].id;
                    reports::queue(tx, id, "first-report")?;
                    let old = if reported {
                        reports::start(tx, "first-report", &settings)?
                    } else {
                        None
                    };
                    workflow_runs::set_status(tx, "flow", WorkflowStatus::Running, None)?;
                    let failed = Some("checks failed again");
                    workflow_runs::set_status(tx, "flow", WorkflowStatus::Paused, failed)?;
                    if let Some(old) = old {
                        assert!(
                            !reports::unchanged(tx.conn(), &old)?,
                            "the first failure isn't the one that holds it up now"
                        );
                    } else {
                        assert!(
                            reports::start(tx, "first-report", &settings)?.is_none(),
                            "only the second failure is left to report"
                        );
                    }
                    let left = due(tx.conn())?;
                    assert_eq!(left.len(), 1, "a distinct failure");
                    assert_eq!(left[0].items.len(), 1);
                    assert_eq!(left[0].items[0].source, "workflow:flow");
                    Ok(())
                })
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn your_pause_or_your_stop_of_a_step_is_no_failure() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                let workflow = flow_of(tx, None)?;
                let paused = WorkflowStatus::Paused;
                workflow_runs::set_status(tx, "flow", paused, Some("you paused it"))?;
                assert!(due(tx.conn())?.is_empty(), "you paused it");
                workflow_runs::set_status(tx, "flow", WorkflowStatus::Running, None)?;
                let workflow = workflow_runs::get(tx.conn(), &workflow.id)?.unwrap();
                try_step(tx, &workflow, 1, RunStatus::Cancelled)?;
                workflow_runs::set_status(tx, "flow", paused, Some("you stopped step `build`"))?;
                assert!(due(tx.conn())?.is_empty(), "you stopped its step");
                // A step stopped in an earlier round excuses no later failure.
                workflow_runs::set_status(tx, "flow", WorkflowStatus::Running, None)?;
                workflow_runs::set_status(tx, "flow", paused, Some("its tokens are used up"))?;
                assert_eq!(due(tx.conn())?[0].items[0].kind, Kind::Failed);
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_change_rolled_back_has_no_pending_report() {
        let (_dir, store) = store().await;
        let refused = store
            .write(100, |tx| {
                let own = working(tx, "own")?;
                question(tx, &own, "call-1")?;
                assert_eq!(due(tx.conn())?.len(), 1, "it was recorded with the ask");
                Err::<(), _>(crate::StoreError::Conflict("refused".into()))
            })
            .await;
        assert!(matches!(
            refused.unwrap_err(),
            crate::StoreError::Conflict(_)
        ));
        assert!(store.read(due).await.unwrap().is_empty());
    }
}
