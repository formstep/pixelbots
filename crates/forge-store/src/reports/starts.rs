//! Claiming and counting optional report runs, not running their models.
//!
//! Queued batches remain editable for overlap until their first start. A
//! started or skipped batch is consumed forever: no restart or model retry
//! may claim it again. Times come from the store's injected transaction clock.

use super::{Batch, get};
use crate::{Connection, Result, Tx};
use forge_core::config::ChatSection;
use rusqlite::{OptionalExtension, params};

/// UTC days, independent of this Mac's timezone and daylight-saving changes.
const DAY_MS: i64 = 86_400_000;

/// Queue this due, nonempty batch for `run`, once, in the run's transaction.
pub fn queue(tx: &mut Tx<'_>, batch: i64, run: &str) -> Result<bool> {
    Ok(tx.conn().execute(
        "UPDATE report_batches SET run_id = ?2 WHERE id = ?1 AND ready_at <= ?3
            AND run_id IS NULL AND closed_at IS NULL
            AND EXISTS (SELECT 1 FROM report_items WHERE batch = ?1)",
        params![batch, run, tx.now_ms()],
    )? == 1)
}

/// The batch for a report run, whether pending, started or skipped.
pub fn for_run(conn: &Connection, run: &str) -> Result<Option<Batch>> {
    id_for(conn, run)?.map(|id| get(conn, id)).transpose()
}

fn id_for(conn: &Connection, run: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM report_batches WHERE run_id = ?1",
            [run],
            |r| r.get(0),
        )
        .optional()?)
}

/// Whether a report already waits for a slot or runs. The daemon queues
/// one at a time so wrap-up precedence survives contention and restarts.
pub fn in_flight(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM report_batches b JOIN runs r ON r.id = b.run_id
            WHERE r.status IN ('queued', 'running'))",
        [],
        |r| r.get(0),
    )?)
}

/// Claim a queued report's first start against the current settings and
/// UTC day's bound. A silent, failed or skipped report is never retried.
pub fn start(tx: &mut Tx<'_>, run: &str, chat: &ChatSection) -> Result<Option<Batch>> {
    let Some(id) = id_for(tx.conn(), run)? else {
        return Ok(None);
    };
    let closed: bool = tx.conn().query_row(
        "SELECT closed_at IS NOT NULL FROM report_batches WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?;
    if closed {
        return Ok(None);
    }
    super::current::prune(tx, id)?;
    let batch = get(tx.conn(), id)?;
    if !chat.reports
        || started_today(tx.conn(), tx.now_ms())? >= chat.reports_per_day
        || batch.items.is_empty()
    {
        skip(tx, id)?;
        return Ok(None);
    }
    if batch.place == "all"
        && super::ready(tx.conn(), tx.now_ms())?
            .iter()
            .any(|b| b.place != "all")
    {
        // Yield this run's slot, not its facts or daily allowance. The
        // scheduler can queue the now-due wrap-up first; unrelated factory
        // items keep their original deadline for a later permitted start.
        // Cancel with the detach: a crash must not recover the old queued
        // run as an unbound, user-requested roll call.
        if let Some(queued) = crate::runs::get(tx.conn(), run)? {
            crate::runs::set_status(
                tx,
                &queued.id,
                forge_core::run::RunStatus::Cancelled,
                None,
                None,
            )?;
        }
        tx.conn().execute(
            "UPDATE report_batches SET run_id = NULL WHERE id = ?1",
            [id],
        )?;
        return Ok(None);
    }
    super::consume(tx, id)?;
    tx.conn().execute(
        "UPDATE report_batches SET started_at = ?2, closed_at = ?2 WHERE id = ?1",
        params![id, tx.now_ms()],
    )?;
    // Consume excess with the final permitted start, not on a later tick:
    // that tick may fall after UTC midnight. Do not revoke this started run.
    if started_today(tx.conn(), tx.now_ms())? >= chat.reports_per_day {
        skip_pending(tx)?;
    }
    Ok(Some(batch))
}

/// Consume a pending batch without starting a model or saying anything.
pub fn skip(tx: &mut Tx<'_>, batch: i64) -> Result<()> {
    super::current::prune(tx, batch)?;
    super::consume(tx, batch)?;
    tx.conn().execute(
        "UPDATE report_batches SET closed_at = ?2 WHERE id = ?1 AND closed_at IS NULL",
        params![batch, tx.now_ms()],
    )?;
    Ok(())
}

/// Consume every unstarted batch, including those queued or not yet due.
/// Ineligible changes never wait for settings or the date to change.
pub fn skip_pending(tx: &mut Tx<'_>) -> Result<()> {
    let ids = {
        let mut stmt = tx
            .conn()
            .prepare_cached("SELECT id FROM report_batches WHERE closed_at IS NULL")?;
        stmt.query_map([], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for id in ids {
        skip(tx, id)?;
    }
    Ok(())
}

/// Silence pending and running prose when reporting becomes unavailable.
///
/// Keep card-round tombstones; removing an active
/// run's inputs revokes publication even if settings are re-enabled before
/// it finishes. Merely reaching the daily bound must not silence the last
/// permitted run, so the scheduler uses `skip_pending` for that instead.
pub fn silence(tx: &mut Tx<'_>) -> Result<()> {
    skip_pending(tx)?;
    tx.conn().execute(
        "DELETE FROM report_items WHERE batch IN (
            SELECT b.id FROM report_batches b JOIN runs r ON r.id = b.run_id
            WHERE r.status IN ('queued', 'running'))",
        [],
    )?;
    Ok(())
}

/// Report starts this UTC day, not queued batches or model calls.
pub fn started_today(conn: &Connection, now_ms: i64) -> Result<u32> {
    let from = now_ms.div_euclid(DAY_MS).saturating_mul(DAY_MS);
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM report_batches WHERE started_at >= ?1 AND started_at < ?2",
        params![from, from.saturating_add(DAY_MS)],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::reports::{self, Kind};
    use crate::testing::store;

    fn pending(tx: &mut Tx<'_>, source: &str) -> Result<i64> {
        reports::record(tx, Kind::Failed, source, None)?;
        Ok(reports::ready(tx.conn(), tx.now_ms() + reports::BATCH_MS)?[0].id)
    }

    #[tokio::test]
    async fn a_report_counts_only_its_first_start_and_cannot_start_twice() {
        let (_dir, store) = store().await;
        let (id, _) = store.write(100, |tx| pending(tx, "run-1")).await.unwrap();
        store
            .write(30_100, move |tx| {
                assert!(queue(tx, id, "report-1")?);
                assert_eq!(
                    started_today(tx.conn(), tx.now_ms())?,
                    0,
                    "queued isn't started"
                );
                let settings = ChatSection::default();
                assert!(start(tx, "report-1", &settings)?.is_some());
                assert_eq!(started_today(tx.conn(), tx.now_ms())?, 1);
                assert!(start(tx, "report-1", &settings)?.is_none());
                assert_eq!(
                    started_today(tx.conn(), tx.now_ms())?,
                    1,
                    "one count per run"
                );
                assert!(reports::ready(tx.conn(), i64::MAX)?.is_empty());
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn switched_off_and_zero_bound_consume_changes_without_a_start() {
        for settings in [
            ChatSection {
                reports: false,
                ..ChatSection::default()
            },
            ChatSection {
                reports_per_day: 0,
                ..ChatSection::default()
            },
        ] {
            let (_dir, store) = store().await;
            let (id, _) = store.write(100, |tx| pending(tx, "run-1")).await.unwrap();
            store
                .write(30_100, move |tx| {
                    assert!(queue(tx, id, "report-1")?);
                    assert!(start(tx, "report-1", &settings)?.is_none());
                    assert!(
                        start(tx, "report-1", &ChatSection::default())?.is_none(),
                        "not postponed"
                    );
                    assert_eq!(started_today(tx.conn(), tx.now_ms())?, 0);
                    assert!(reports::ready(tx.conn(), i64::MAX)?.is_empty());
                    Ok(())
                })
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn the_daily_bound_consumes_excess_and_resets_at_utc_midnight() {
        let (_dir, store) = store().await;
        // Make two distinct fixed batches due before UTC midnight.
        let (first, _) = store
            .write(86_300_000, |tx| pending(tx, "run-1"))
            .await
            .unwrap();
        let (second, _) = store
            .write(86_330_000, |tx| {
                reports::record(tx, Kind::Failed, "run-2", None)?;
                Ok(reports::ready(tx.conn(), 86_360_000)?[1].id)
            })
            .await
            .unwrap();
        store
            .write(86_399_999, move |tx| {
                let settings = ChatSection {
                    reports_per_day: 1,
                    ..ChatSection::default()
                };
                assert!(queue(tx, first, "report-1")?);
                assert!(queue(tx, second, "report-2")?);
                assert!(start(tx, "report-1", &settings)?.is_some());
                assert!(start(tx, "report-2", &settings)?.is_none(), "bound reached");
                Ok(())
            })
            .await
            .unwrap();
        store
            .write(86_400_000, |tx| {
                assert_eq!(started_today(tx.conn(), tx.now_ms())?, 0, "a new UTC day");
                assert!(
                    start(tx, "report-2", &ChatSection::default())?.is_none(),
                    "old changes were skipped"
                );
                Ok(())
            })
            .await
            .unwrap();
        let (third, _) = store
            .write(86_400_000, |tx| pending(tx, "run-3"))
            .await
            .unwrap();
        store
            .write(86_430_000, move |tx| {
                assert!(queue(tx, third, "report-3")?);
                assert!(start(tx, "report-3", &ChatSection::default())?.is_some());
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn the_last_permitted_start_consumes_excess_before_a_midnight_tick() {
        let (_dir, store) = store().await;
        let (first, _) = store
            .write(DAY_MS - 100_000, |tx| pending(tx, "first"))
            .await
            .unwrap();
        let (second, _) = store
            .write(DAY_MS - 70_000, |tx| {
                reports::record(tx, Kind::Failed, "excess", None)?;
                Ok(reports::ready(tx.conn(), DAY_MS - 40_000)?[1].id)
            })
            .await
            .unwrap();
        store
            .write(DAY_MS - 1, move |tx| {
                let settings = ChatSection {
                    reports_per_day: 1,
                    ..ChatSection::default()
                };
                assert!(queue(tx, first, "last-start")?);
                assert!(queue(tx, second, "excess")?);
                let last = start(tx, "last-start", &settings)?.unwrap();
                assert!(
                    reports::unchanged(tx.conn(), &last)?,
                    "last start stays valid"
                );
                // No scheduler tick and no claim of the excess on this UTC day.
                Ok(())
            })
            .await
            .unwrap();
        store
            .write(DAY_MS, |tx| {
                assert_eq!(started_today(tx.conn(), tx.now_ms())?, 0);
                assert!(
                    start(tx, "excess", &ChatSection::default())?.is_none(),
                    "yesterday's excess cannot escape into today's allowance"
                );
                assert!(reports::ready(tx.conn(), i64::MAX)?.is_empty());
                pending(tx, "new-day")?;
                Ok(())
            })
            .await
            .unwrap();
        store
            .write(DAY_MS + reports::BATCH_MS, |tx| {
                let fresh = reports::ready(tx.conn(), tx.now_ms())?[0].id;
                assert!(queue(tx, fresh, "fresh")?);
                assert!(start(tx, "fresh", &ChatSection::default())?.is_some());
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_batch_survives_reopening_the_database_before_its_run_starts() {
        let (dir, store) = store().await;
        let (id, _) = store.write(100, |tx| pending(tx, "run-1")).await.unwrap();
        drop(store);
        let store = Store::open(&dir.path().join("forge.db")).unwrap();
        store
            .write(30_100, move |tx| {
                assert_eq!(reports::ready(tx.conn(), tx.now_ms())?[0].id, id);
                assert!(queue(tx, id, "report-1")?);
                Ok(())
            })
            .await
            .unwrap();
        drop(store);
        let store = Store::open(&dir.path().join("forge.db")).unwrap();
        store
            .write(30_200, |tx| {
                let batch = start(tx, "report-1", &ChatSection::default())?.unwrap();
                assert_eq!(batch.items[0].source, "run-1");
                assert_eq!(started_today(tx.conn(), tx.now_ms())?, 1);
                Ok(())
            })
            .await
            .unwrap();
        drop(store);
        let store = Store::open(&dir.path().join("forge.db")).unwrap();
        store
            .write(30_300, |tx| {
                assert!(
                    start(tx, "report-1", &ChatSection::default())?.is_none(),
                    "started isn't retried"
                );
                assert_eq!(started_today(tx.conn(), tx.now_ms())?, 1);
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn an_early_empty_claimed_or_skipped_batch_cannot_be_queued() {
        let (_dir, store) = store().await;
        let (id, _) = store.write(100, |tx| pending(tx, "run-1")).await.unwrap();
        store
            .write(30_099, move |tx| {
                assert!(!queue(tx, id, "early")?);
                assert!(!queue(tx, id + 1, "missing")?);
                assert!(for_run(tx.conn(), "early")?.is_none());
                Ok(())
            })
            .await
            .unwrap();
        store
            .write(30_100, move |tx| {
                assert!(queue(tx, id, "report-1")?);
                assert!(!queue(tx, id, "again")?);
                assert_eq!(for_run(tx.conn(), "report-1")?.unwrap().id, id);
                skip(tx, id)?;
                assert!(!queue(tx, id, "skipped")?);
                assert!(start(tx, "report-1", &ChatSection::default())?.is_none());
                Ok(())
            })
            .await
            .unwrap();
    }
}
