//! Freshness of optional prose, not the factual notices and asks themselves.
//!
//! Reopened work and asks that ended while a report waited must not be
//! announced as if still current. Keep unrelated items in the same batch.

use super::{Batch, Item, Kind};
use crate::{Connection, Result, Tx, approvals, cards, runs, workflow_runs};
use forge_core::approval::ApprovalStatus;
use forge_core::board::Column;
use forge_core::run::RunStatus;
use forge_core::workflow::WorkflowStatus;
use rusqlite::{OptionalExtension, params};

/// Whether all of a started report's facts still hold before it is posted.
pub fn unchanged(conn: &Connection, batch: &Batch) -> Result<bool> {
    for item in &batch.items {
        if !holds(conn, item)? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn prune(tx: &mut Tx<'_>, id: i64) -> Result<()> {
    for item in super::get(tx.conn(), id)?.items {
        if !holds(tx.conn(), &item)? {
            // An ended pending fact consumes no card update: later work
            // may still complete. Started/skipped updates stay consumed.
            tx.conn().execute(
                "DELETE FROM report_items WHERE batch = ?1 AND source = ?2
                    AND kind = ?3 AND card IS ?4 AND round IS ?5",
                params![id, item.source, item.kind.as_str(), item.card, item.round],
            )?;
        }
    }
    Ok(())
}

fn holds(conn: &Connection, item: &Item) -> Result<bool> {
    if let Some(number) = item.card {
        let round: Option<i64> = conn
            .query_row(
                "SELECT round FROM report_cards WHERE card = ?1",
                [number],
                |r| r.get(0),
            )
            .optional()?;
        if round != item.round || cards::get(conn, number)?.is_none() {
            return Ok(false);
        }
    }
    if item.kind == Kind::ProjectDone {
        return Ok(!conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM cards WHERE project = ?1
                AND column_key IN ('ready', 'in_progress', 'review'))",
            [&item.source],
            |r| r.get::<_, bool>(0),
        )? && item
            .card
            .map(|n| cards::get(conn, n))
            .transpose()?
            .flatten()
            .is_some_and(|c| c.column == Column::Done));
    }
    if let Some(id) = item.source.strip_prefix("approval:") {
        let Some(id) = id.parse::<i64>().ok() else {
            return Ok(false);
        };
        return Ok(item.kind == Kind::NeedsYou
            && approvals::get(conn, id)?.is_some_and(|a| a.status == ApprovalStatus::Pending));
    }
    if let Some(id) = item.source.strip_prefix("run:") {
        return Ok(runs::get(conn, id)?.is_some_and(|run| match item.kind {
            Kind::Finished => run.status == RunStatus::Completed,
            Kind::Failed => run.status == RunStatus::Failed,
            _ => false,
        }));
    }
    if let Some(id) = item.source.strip_prefix("workflow:") {
        let Some(run) = workflow_runs::get(conn, id)? else {
            return Ok(false);
        };
        // On a card, resuming it advanced the card's round, checked above.
        if item.card.is_none() && item.round != Some(i64::from(run.round)) {
            return Ok(false);
        }
        return match item.kind {
            Kind::Finished => Ok(run.status == WorkflowStatus::Completed),
            Kind::Failed => workflow_runs::failed(conn, &run),
            _ => Ok(false),
        };
    }
    // record also accepts source identities supplied by in-process callers;
    // the daemon gives prose only the sources it can resolve itself.
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::make;
    use crate::cards::{self, By};
    use crate::reports::{self, get, queue, record, start};
    use crate::testing::{insert_run, store};
    use forge_core::approval::{Ask, Closed, QuestionAsk};
    use forge_core::config::ChatSection;

    #[tokio::test]
    async fn reopening_work_drops_its_old_fact_but_keeps_unrelated_cards() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                let card = make(tx, "Export", Column::Review)?;
                record(tx, Kind::Finished, "old", Some(card))?;
                insert_run(tx, "other")?;
                runs::set_status(tx, "other", RunStatus::Failed, None, Some("failed"))?;
                let c = cards::get(tx.conn(), card)?.unwrap();
                let c = cards::move_to(tx, card, c.version, Column::Done, By::You)?;
                cards::move_to(tx, card, c.version, Column::Ready, By::You)?;
                Ok(())
            })
            .await
            .unwrap();
        store
            .write(30_100, |tx| {
                let id = reports::ready(tx.conn(), tx.now_ms())?[0].id;
                queue(tx, id, "report")?;
                let batch = start(tx, "report", &ChatSection::default())?.unwrap();
                assert_eq!(
                    batch.items.len(),
                    1,
                    "old round is stale, unrelated failure stays"
                );
                assert_eq!(batch.items[0].source, "run:other");
                assert_eq!(get(tx.conn(), id)?.items, batch.items);
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn resolved_or_expired_asks_cannot_spend_a_report_start() {
        for closed in [None, Some(Closed::Superseded), Some(Closed::Expired)] {
            let (_dir, store) = store().await;
            let (ask, _) = store
                .write(100, |tx| {
                    let run = insert_run(tx, "asking")?;
                    approvals::ask(
                        tx,
                        approvals::NewApproval {
                            ask: &Ask::Question(QuestionAsk {
                                about: "export".into(),
                                question: "which format?".into(),
                                choices: Vec::new(),
                                tainted: false,
                            }),
                            run_id: Some(&run.id),
                            call_key: Some("ask/1"),
                            requested_by: "developer",
                            channel: Some("all"),
                        },
                    )
                })
                .await
                .unwrap();
            store
                .write(30_100, move |tx| {
                    let id = reports::ready(tx.conn(), tx.now_ms())?[0].id;
                    if let Some(closed) = closed {
                        approvals::close(tx, ask.id, closed, "forge")?;
                    } else {
                        let answer = forge_core::approval::Resolution::said(
                            forge_core::approval::Said::Text("CSV".into()),
                        );
                        approvals::answer(tx, ask.id, &answer, "you")?;
                    }
                    assert_ne!(
                        approvals::get(tx.conn(), ask.id)?.unwrap().status,
                        ApprovalStatus::Pending
                    );
                    queue(tx, id, "report")?;
                    assert!(start(tx, "report", &ChatSection::default())?.is_none());
                    assert_eq!(reports::started_today(tx.conn(), tx.now_ms())?, 0);
                    Ok(())
                })
                .await
                .unwrap();
        }
    }
}
