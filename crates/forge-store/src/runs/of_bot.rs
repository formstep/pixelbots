//! A bot's own runs, newest first: those that haven't ended, and those that
//! ended last. A roll call (spec §6.2) and a question (§5.5) only answer, so
//! neither says what the bot has been working on.

use super::{COLUMNS, Run, from_row};
use crate::Result;
use forge_core::run::{RunMode, RunStatus};
use rusqlite::{Connection, params};

/// The runs of `bot` that haven't ended, but for those that only answer.
pub fn going_of(conn: &Connection, bot: &str) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs
         WHERE bot = ?1 AND mode NOT IN (SELECT value FROM json_each(?2))
             AND status NOT IN (SELECT value FROM json_each(?3))
         ORDER BY number DESC"
    ))?;
    let rows = st.query_map(params![bot, only_answering(), ended()], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The last `limit` runs of `bot` that ended, but for those that only
/// answer, the one that ended last first.
pub fn last_ended_of(conn: &Connection, bot: &str, limit: u32) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs
         WHERE bot = ?1 AND mode NOT IN (SELECT value FROM json_each(?2))
             AND status IN (SELECT value FROM json_each(?3))
         ORDER BY finished_at DESC, number DESC LIMIT ?4"
    ))?;
    let rows = st.query_map(params![bot, only_answering(), ended(), limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The modes of runs that only answer, as a JSON list.
pub(super) fn only_answering() -> String {
    let modes = RunMode::ALL.iter().filter(|mode| mode.only_answers());
    serde_json::json!(modes.map(|mode| mode.as_str()).collect::<Vec<_>>()).to_string()
}

/// The statuses of runs that ended, as a JSON list.
pub(super) fn ended() -> String {
    let ended = RunStatus::ALL.iter().filter(|status| status.is_terminal());
    serde_json::json!(ended.map(|status| status.as_str()).collect::<Vec<_>>()).to_string()
}

#[cfg(test)]
mod tests {
    use super::super::tests::new_run;
    use super::super::{NewRun, insert, set_status};
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn a_bots_work_is_its_runs_that_do_more_than_answer() {
        let (_dir, store) = store().await;
        let made = [
            ("first", "qa", RunMode::Interactive),
            ("second", "qa", RunMode::Automated),
            ("third", "qa", RunMode::WorkflowStep),
            ("answered", "qa", RunMode::Question),
            ("called", "qa", RunMode::RollCall),
            ("other", "lead", RunMode::Interactive),
            ("going", "qa", RunMode::Interactive),
            ("queued", "qa", RunMode::Interactive),
            ("answering", "qa", RunMode::RollCall),
        ];
        store
            .write(1, move |tx| {
                for (id, bot, mode) in made {
                    let new = new_run(id);
                    insert(tx, NewRun { bot, mode, ..new })?;
                    if id != "queued" {
                        set_status(tx, id, RunStatus::Running, None, None)?;
                    }
                }
                Ok(())
            })
            .await
            .unwrap();
        for (at, id, to) in [
            (2, "second", RunStatus::Failed),
            (3, "first", RunStatus::Completed),
            (4, "third", RunStatus::Cancelled),
            (5, "answered", RunStatus::Completed),
            (5, "called", RunStatus::Completed),
            (5, "other", RunStatus::Completed),
        ] {
            store
                .write(at, move |tx| set_status(tx, id, to, None, None))
                .await
                .unwrap();
        }
        let (going, last) = store
            .read(|c| Ok((going_of(c, "qa")?, last_ended_of(c, "qa", 2)?)))
            .await
            .unwrap();
        let ids = |runs: Vec<Run>| runs.into_iter().map(|run| run.id).collect::<Vec<_>>();
        assert_eq!(ids(going), ["queued", "going"]);
        assert_eq!(ids(last), ["third", "first"]);
    }
}
