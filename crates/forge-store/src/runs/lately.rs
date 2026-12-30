//! What ended lately, in the whole factory: the runs that ended since a
//! moment, those that failed and weren't tried again, and when a bot last
//! worked.

use super::of_bot::{ended, only_answering};
use super::{COLUMNS, Run, from_row, unasked};
use crate::Result;
use forge_core::run::{RunMode, RunStatus};
use rusqlite::{Connection, params};

/// The runs that ended after `since_ms`, but for those that only answer, the
/// one that ended last first.
pub fn ended_since(conn: &Connection, since_ms: i64) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs
         WHERE status IN (SELECT value FROM json_each(?1))
             AND mode NOT IN (SELECT value FROM json_each(?2)) AND finished_at > ?3
         ORDER BY finished_at DESC, number DESC"
    ))?;
    let rows = st.query_map(params![ended(), only_answering(), since_ms], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The runs that failed after `since_ms` and whose work their bot hasn't
/// taken up again, the one that failed last first.
///
/// The same work is a card's, a routine's, or what's asked for in one
/// chat (ADR 41). The lead's unasked runs are nobody's work: none is told
/// of here, nor is one another try. The TUI's factory page has the same
/// rule: both are tested against `forge_testkit::overview::TRIES`.
pub fn failed_since(conn: &Connection, since_ms: i64) -> Result<Vec<Run>> {
    let (failed_unasked, newer_unasked) = (unasked("failed"), unasked("newer"));
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs AS failed
         WHERE status = ?1 AND updated_at > ?2 AND NOT {failed_unasked} AND NOT EXISTS (
             SELECT 1 FROM runs AS newer
             WHERE newer.number > failed.number AND newer.bot = failed.bot
                 AND NOT {newer_unasked}
                 AND CASE
                     WHEN failed.card IS NOT NULL THEN newer.card IS failed.card
                     WHEN failed.routine IS NOT NULL
                         THEN newer.card IS NULL AND newer.routine IS failed.routine
                     ELSE newer.card IS NULL AND newer.routine IS NULL
                         AND newer.channel = failed.channel
                 END)
         ORDER BY updated_at DESC, number DESC"
    ))?;
    let rows = st.query_map(params![RunStatus::Failed.as_str(), since_ms], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// When the last run of `bot` that did any work ended, but for its answers to
/// other bots' questions and the lead's unasked runs, neither of which opens
/// with how the factory is; `None` if none did.
pub fn last_end_of(conn: &Connection, bot: &str) -> Result<Option<i64>> {
    let unasked = unasked("runs");
    let mut st = conn.prepare_cached(&format!(
        "SELECT MAX(finished_at) FROM runs
         WHERE bot = ?1 AND mode <> ?2 AND NOT {unasked}
             AND EXISTS (SELECT 1 FROM run_steps WHERE run_id = runs.id)"
    ))?;
    let question = RunMode::Question.as_str();
    Ok(st.query_row(params![bot, question], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{model_turn, new_run};
    use super::super::{NewRun, StartedBy, insert, set_status};
    use super::*;
    use crate::testing::store;
    use crate::{Store, Tx, steps};
    use forge_testkit::overview::{Kind, TRIES, Try};

    fn ids(runs: Vec<Run>) -> Vec<String> {
        runs.into_iter().map(|run| run.id).collect()
    }

    /// Run the run `id` and end it `to` at `at`.
    async fn end(store: &Store, id: &'static str, at: i64, to: RunStatus) {
        let run = move |tx: &mut Tx<'_>| {
            set_status(tx, id, RunStatus::Running, None, None)?;
            steps::start(tx, model_turn(id))?;
            set_status(tx, id, to, None, None)
        };
        store.write(at, run).await.unwrap();
    }

    #[tokio::test]
    async fn what_ended_since_is_told_the_last_first_and_no_run_that_only_answers() {
        let (_dir, store) = store().await;
        let made = [
            ("early", "qa", RunMode::Interactive),
            ("first", "qa", RunMode::Interactive),
            ("second", "lead", RunMode::Automated),
            ("answered", "lead", RunMode::Question),
            ("called", "lead", RunMode::RollCall),
            ("going", "qa", RunMode::Interactive),
        ];
        store
            .write(1, move |tx| {
                for (id, bot, mode) in made {
                    let new = new_run(id);
                    insert(tx, NewRun { bot, mode, ..new })?;
                }
                Ok(())
            })
            .await
            .unwrap();
        end(&store, "early", 2, RunStatus::Completed).await;
        end(&store, "second", 3, RunStatus::Completed).await;
        end(&store, "first", 4, RunStatus::Failed).await;
        end(&store, "called", 5, RunStatus::Completed).await;
        end(&store, "answered", 6, RunStatus::Completed).await;
        let since = store.read(|c| ended_since(c, 2)).await.unwrap();
        assert_eq!(ids(since), ["first", "second"]);
        let last = async |bot| store.read(move |c| last_end_of(c, bot)).await.unwrap();
        assert_eq!(last("lead").await, Some(5), "not its answer to a bot");
        assert_eq!(last("qa").await, Some(4));
        assert_eq!(last("nobody").await, None);
    }

    /// One you cancelled before it began was told nothing.
    #[tokio::test]
    async fn a_run_that_never_began_isnt_when_a_bot_last_worked() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                insert(tx, new_run("never"))?;
                set_status(tx, "never", RunStatus::Cancelled, None, None)
            })
            .await
            .unwrap();
        let bot = new_run("never").bot;
        let last = store.read(move |c| last_end_of(c, bot)).await.unwrap();
        assert_eq!(last, None);
    }

    /// The run `id` that `of` tells of.
    fn tried(tx: &mut Tx<'_>, id: &str, of: &Try) -> Result<()> {
        let work = match (of.card, of.routine) {
            (Some(number), _) => StartedBy::Card {
                number,
                message: None,
                by: None,
            },
            (None, Some(name)) => StartedBy::Routine {
                name,
                commit: None,
                by: None,
            },
            (None, None) => StartedBy::Message("asked"),
        };
        // One that passes findings on has its routine from the run they're of.
        let source_id = format!("source of {id}");
        let source = NewRun {
            bot: "source",
            started_by: work,
            ..new_run(&source_id)
        };
        let source = insert(tx, source)?;
        let (mode, started_by) = match of.kind {
            Kind::Work => (RunMode::Interactive, work),
            Kind::YourRollCall => (RunMode::RollCall, work),
            Kind::Report => (RunMode::RollCall, StartedBy::Report),
            Kind::PassesOn => (RunMode::RollCall, StartedBy::Findings(&source)),
        };
        let new = NewRun {
            bot: of.bot,
            channel: of.channel,
            mode,
            started_by,
            ..new_run(id)
        };
        insert(tx, new).map(drop)
    }

    #[tokio::test]
    async fn a_failed_run_is_one_until_its_bot_takes_the_same_work_up_again() {
        for (failed, newer, looked_at) in TRIES {
            let (_dir, store) = store().await;
            store
                .write(1, move |tx| {
                    for (id, of) in [("failed", failed), ("newer", newer)] {
                        crate::channels::ensure(tx, of.channel, "bot")?;
                        tried(tx, id, of)?;
                    }
                    Ok(())
                })
                .await
                .unwrap();
            end(&store, "failed", 5, RunStatus::Failed).await;
            let found = store.read(|c| failed_since(c, 4)).await.unwrap();
            assert_eq!(!found.is_empty(), *looked_at, "{newer:?} after {failed:?}");
            let old = store.read(|c| failed_since(c, 5)).await.unwrap();
            assert!(old.is_empty(), "it was too long ago");
        }
    }
}
