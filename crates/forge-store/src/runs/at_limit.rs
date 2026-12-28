//! Runs that stopped at your Claude limit (spec §7.2).
//!
//! Each waits for the reset, whose time is kept with it, and then goes on or
//! waits for your word. Either is one write that takes only a run that still
//! waits, so none goes on twice, whichever of the clock, your word and a
//! restart comes first.

use super::{Run, event_data, must_get, set_status, subject, with_status};
use crate::{Result, StoreError, Tx};
use forge_core::run::{RunStatus, WaitReason};
use rusqlite::{Connection, OptionalExtension, params};

/// What becomes of a run once your limit has reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterReset {
    /// It goes on by itself.
    GoesOn,
    /// It waits for your word.
    AsksYou,
}

/// The run stopped at your limit, and waits until `over_at_ms`.
pub fn waits_for_reset(tx: &mut Tx<'_>, id: &str, over_at_ms: i64) -> Result<Run> {
    let why = Some(WaitReason::Provider);
    let run = set_status(tx, id, RunStatus::Waiting, why, None)?;
    tx.conn().execute(
        "UPDATE runs SET limit_over_at = ?2 WHERE id = ?1",
        params![id, over_at_ms],
    )?;
    Ok(run)
}

/// The runs that wait for your limit to reset, each with when that's over,
/// oldest first.
pub fn waiting_for_reset(conn: &Connection) -> Result<Vec<(String, i64)>> {
    let mut st = conn.prepare_cached(
        "SELECT id, limit_over_at FROM runs
         WHERE status = 'waiting' AND wait_reason = ?1 AND limit_over_at IS NOT NULL
         ORDER BY number",
    )?;
    let rows = st.query_map([WaitReason::Provider.as_str()], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The limit that run `id` waited for until `over_at_ms` has reset, and
/// `then` says what becomes of it. The run as it is now, queued or waiting
/// for you; none if it doesn't wait for that reset anymore.
pub fn has_reset(
    tx: &mut Tx<'_>,
    id: &str,
    over_at_ms: i64,
    then: AfterReset,
) -> Result<Option<Run>> {
    let waits = "SELECT 1 FROM runs WHERE id = ?1 AND limit_over_at = ?2
                     AND status = 'waiting' AND wait_reason = ?3";
    let provider = WaitReason::Provider.as_str();
    let still: Option<i64> = tx
        .conn()
        .query_row(waits, params![id, over_at_ms, provider], |r| r.get(0))
        .optional()?;
    if still.is_none() {
        return Ok(None);
    }
    tx.conn()
        .execute("UPDATE runs SET limit_over_at = NULL WHERE id = ?1", [id])?;
    match then {
        AfterReset::GoesOn => set_status(tx, id, RunStatus::Queued, None, None),
        AfterReset::AsksYou => asks_you(tx, id),
    }
    .map(Some)
}

/// It waited for the reset, and waits for you from now on.
fn asks_you(tx: &mut Tx<'_>, id: &str) -> Result<Run> {
    tx.conn().execute(
        "UPDATE runs SET wait_reason = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, WaitReason::GoOn.as_str(), tx.now_ms()],
    )?;
    let run = must_get(tx.conn(), id)?;
    tx.event("run.waiting", &subject(&run), event_data(&run))?;
    Ok(run)
}

/// Queue an interrupted, suspended or limit-stopped run by your word.
///
/// It needn't wait for the reset, as when Claude Code has another account now.
pub fn resume(tx: &mut Tx<'_>, id: &str) -> Result<Run> {
    let run = must_get(tx.conn(), id)?;
    let resumes = match run.status {
        RunStatus::Interrupted | RunStatus::Suspended => true,
        RunStatus::Waiting => matches!(
            run.wait_reason,
            Some(WaitReason::GoOn | WaitReason::Provider)
        ),
        _ => false,
    };
    if !resumes {
        return Err(StoreError::Conflict(format!(
            "run #{} is {}; only interrupted or suspended runs can be resumed, and those that \
             your Claude limit stopped",
            run.number, run.status
        )));
    }
    set_status(tx, id, RunStatus::Queued, None, None)
}

/// The runs that wait for your word since your limit has reset.
pub fn that_ask(conn: &Connection) -> Result<Vec<Run>> {
    let waiting = with_status(conn, &[RunStatus::Waiting])?.into_iter();
    let ask = waiting.filter(|run| run.wait_reason == Some(WaitReason::GoOn));
    Ok(ask.collect())
}

/// Queue every one of [`that_ask`].
pub fn resume_all_that_ask(tx: &mut Tx<'_>) -> Result<Vec<Run>> {
    that_ask(tx.conn())?
        .iter()
        .map(|run| set_status(tx, &run.id, RunStatus::Queued, None, None))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::new_run;
    use super::super::{insert, recover_after_crash};
    use super::*;
    use crate::testing::store;

    /// Run `id`, which waits for the reset at `over_at_ms`.
    fn at_limit(tx: &mut Tx<'_>, id: &str, over_at_ms: i64) -> Result<Run> {
        insert(tx, new_run(id))?;
        set_status(tx, id, RunStatus::Running, None, None)?;
        waits_for_reset(tx, id, over_at_ms)
    }

    fn stands(run: &Run) -> (RunStatus, Option<WaitReason>) {
        (run.status, run.wait_reason)
    }

    const ASKS: (RunStatus, Option<WaitReason>) = (RunStatus::Waiting, Some(WaitReason::GoOn));
    const QUEUED: (RunStatus, Option<WaitReason>) = (RunStatus::Queued, None);

    #[tokio::test]
    async fn a_run_goes_on_at_the_reset_or_asks_you_once() {
        let (_dir, store) = store().await;
        for (id, then, stood) in [
            ("on", AfterReset::GoesOn, QUEUED),
            ("off", AfterReset::AsksYou, ASKS),
        ] {
            let reset = store.write(5, move |tx| {
                at_limit(tx, id, 100)?;
                let first = has_reset(tx, id, 100, then)?;
                let again = has_reset(tx, id, 100, AfterReset::GoesOn)?;
                assert_eq!(again, None, "{id}");
                Ok(first.expect("it waited"))
            });
            let (run, events) = reset.await.unwrap();
            assert_eq!(stands(&run), stood);
            let last = events.last().expect("said in the log");
            assert_eq!(last.data["wait_reason"], serde_json::json!(stood.1));
        }
        assert_eq!(store.read(waiting_for_reset).await.unwrap(), []);
    }

    #[tokio::test]
    async fn changing_provider_consumes_only_the_named_quota_wait_once() {
        let (_dir, store) = store().await;
        store
            .write(5, |tx| {
                at_limit(tx, "a", 100)?;
                at_limit(tx, "b", 100)?;
                assert_eq!(stands(&resume(tx, "a")?), QUEUED);
                resume(tx, "a").unwrap_err();
                assert_eq!(has_reset(tx, "a", 100, AfterReset::GoesOn)?, None);
                assert_eq!(waiting_for_reset(tx.conn())?, [("b".into(), 100)]);
                Ok(())
            })
            .await
            .unwrap();
    }

    /// The reset it waited for before isn't the one it waits for now.
    #[tokio::test]
    async fn a_run_that_reached_the_limit_again_waits_for_the_new_reset() {
        let (_dir, store) = store().await;
        let again = store.write(5, |tx| {
            at_limit(tx, "a", 100)?;
            has_reset(tx, "a", 100, AfterReset::GoesOn)?;
            set_status(tx, "a", RunStatus::Running, None, None)?;
            waits_for_reset(tx, "a", 900)?;
            has_reset(tx, "a", 100, AfterReset::GoesOn)
        });
        assert_eq!(again.await.unwrap().0, None);
        let waiting = store.read(waiting_for_reset).await.unwrap();
        assert_eq!(waiting, [("a".to_string(), 900)]);
    }

    #[tokio::test]
    async fn a_run_you_cancelled_as_it_waited_stays_cancelled() {
        let (_dir, store) = store().await;
        let cancelled = store.write(5, |tx| {
            at_limit(tx, "a", 100)?;
            set_status(tx, "a", RunStatus::Cancelled, None, None)?;
            let reset = has_reset(tx, "a", 100, AfterReset::GoesOn)?;
            at_limit(tx, "b", 100)?;
            has_reset(tx, "b", 100, AfterReset::AsksYou)?;
            set_status(tx, "b", RunStatus::Cancelled, None, None)?;
            Ok((reset, resume_all_that_ask(tx)?))
        });
        assert_eq!(cancelled.await.unwrap().0, (None, Vec::new()));
        let resumed = store.write(6, |tx| resume(tx, "b")).await;
        resumed.expect_err("it's over");
    }

    /// Your word for one and the switch for all: whichever is second finds
    /// it queued.
    #[tokio::test]
    async fn a_run_that_asks_goes_on_by_your_word_once() {
        let (_dir, store) = store().await;
        let (all, _) = store
            .write(5, |tx| {
                for id in ["a", "b", "still"] {
                    at_limit(tx, id, 100)?;
                }
                for id in ["a", "b"] {
                    has_reset(tx, id, 100, AfterReset::AsksYou)?;
                }
                assert_eq!(stands(&resume(tx, "a")?), QUEUED);
                resume_all_that_ask(tx)
            })
            .await
            .unwrap();
        let ids: Vec<&str> = all.iter().map(|run| run.id.as_str()).collect();
        assert_eq!(ids, ["b"]);
        let refused = store.write(6, |tx| resume(tx, "a")).await;
        let why = refused.expect_err("it goes on already").to_string();
        assert!(why.contains("is queued"), "{why}");
        let still = store.read(|c| must_get(c, "still")).await.unwrap();
        assert_eq!(still.wait_reason, Some(WaitReason::Provider));
    }

    /// The reset it no longer waits for changes nothing, also once it waits
    /// for another.
    #[tokio::test]
    async fn a_run_goes_on_before_the_reset_by_your_word_once() {
        let (_dir, store) = store().await;
        let early = store.write(5, |tx| {
            at_limit(tx, "a", 100)?;
            assert_eq!(stands(&resume(tx, "a")?), QUEUED);
            let queued = has_reset(tx, "a", 100, AfterReset::GoesOn)?;
            set_status(tx, "a", RunStatus::Running, None, None)?;
            let running = has_reset(tx, "a", 100, AfterReset::AsksYou)?;
            waits_for_reset(tx, "a", 900)?;
            let waiting = has_reset(tx, "a", 100, AfterReset::GoesOn)?;
            Ok([queued, running, waiting])
        });
        assert_eq!(early.await.unwrap().0, [None, None, None]);
        let waiting = store.read(waiting_for_reset).await.unwrap();
        assert_eq!(waiting, [("a".to_string(), 900)]);
    }

    /// Your word is for what your limit stopped, not for an ask.
    #[tokio::test]
    async fn a_run_that_waits_for_an_answer_isnt_resumed() {
        let (_dir, store) = store().await;
        let refused = store.write(5, |tx| {
            insert(tx, new_run("a"))?;
            set_status(tx, "a", RunStatus::Running, None, None)?;
            let why = Some(WaitReason::Permission);
            set_status(tx, "a", RunStatus::Waiting, why, None)?;
            resume(tx, "a")
        });
        let why = refused.await.expect_err("it asks").to_string();
        assert!(why.contains("is waiting"), "{why}");
    }

    /// The time is kept with the run, so forged stopping changes nothing.
    #[tokio::test]
    async fn runs_at_your_limit_and_those_that_ask_survive_a_crash() {
        let (_dir, store) = store().await;
        let (recovered, _) = store
            .write(5, |tx| {
                at_limit(tx, "waits", 100)?;
                at_limit(tx, "asks", 100)?;
                has_reset(tx, "asks", 100, AfterReset::AsksYou)?;
                recover_after_crash(tx)
            })
            .await
            .unwrap();
        assert_eq!(recovered, []);
        let waiting = store.read(waiting_for_reset).await.unwrap();
        assert_eq!(waiting, [("waits".to_string(), 100)]);
        let asks = store.read(|c| must_get(c, "asks")).await.unwrap();
        assert_eq!(stands(&asks), ASKS);
    }
}
