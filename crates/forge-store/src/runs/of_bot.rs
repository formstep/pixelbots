//! A bot's own runs, newest first: those that haven't ended, and those that
//! ended last. A roll call (spec §6.2) and a question (§5.5) only answer, so
//! neither says what the bot has been working on.

use super::{COLUMNS, Run, from_row};
use crate::Result;
use crate::projects::Scope;
use forge_core::run::{RunMode, RunStatus};
use rusqlite::{Connection, params};

/// The runs of `bot` in `scope` that haven't ended, but for those that only
/// answer.
pub fn going_of(conn: &Connection, bot: &str, scope: Scope<'_>) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs
         WHERE bot = ?1 AND mode NOT IN (SELECT value FROM json_each(?2))
             AND status NOT IN (SELECT value FROM json_each(?3))
             AND (?4 IS NULL OR project = ?4)
         ORDER BY number DESC"
    ))?;
    let of = params![bot, only_answering(), ended(), scope.project()];
    let rows = st.query_map(of, from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The last `limit` runs of `bot` in `scope` that ended, but for those that
/// only answer, the one that ended last first.
pub fn last_ended_of(
    conn: &Connection,
    bot: &str,
    scope: Scope<'_>,
    limit: u32,
) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs
         WHERE bot = ?1 AND mode NOT IN (SELECT value FROM json_each(?2))
             AND status IN (SELECT value FROM json_each(?3))
             AND (?4 IS NULL OR project = ?4)
         ORDER BY finished_at DESC, number DESC LIMIT ?5"
    ))?;
    let of = params![bot, only_answering(), ended(), scope.project(), limit];
    let rows = st.query_map(of, from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The modes of runs that only answer, as a JSON list.
pub(crate) fn only_answering() -> String {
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
            .read(|c| {
                let going = going_of(c, "qa", Scope::Every)?;
                Ok((going, last_ended_of(c, "qa", Scope::Every, 2)?))
            })
            .await
            .unwrap();
        assert_eq!(ids(going), ["queued", "going"]);
        assert_eq!(ids(last), ["third", "first"]);
    }

    fn ids(runs: Vec<Run>) -> Vec<String> {
        runs.into_iter().map(|run| run.id).collect()
    }

    #[tokio::test]
    async fn those_going_on_in_a_project_are_its_own() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                crate::testing::project(tx, "web")?;
                for (id, project) in [("here", "shop"), ("elsewhere", "web")] {
                    let new = new_run(id);
                    insert(
                        tx,
                        NewRun {
                            bot: "qa",
                            project,
                            ..new
                        },
                    )?;
                }
                Ok(())
            })
            .await
            .unwrap();
        for (scope, going) in [
            (Scope::Project("shop"), &["here"][..]),
            (Scope::Project("nowhere"), &[]),
            (Scope::Every, &["elsewhere", "here"]),
        ] {
            let read = store.read(move |c| going_of(c, "qa", scope)).await;
            assert_eq!(ids(read.unwrap()), going, "{scope:?}");
        }
    }

    /// The limit counts the project's own: newer runs elsewhere take no
    /// place from them.
    #[tokio::test]
    async fn the_last_that_ended_in_a_project_are_its_own() {
        let (_dir, store) = store().await;
        let web = store.write(1, |tx| crate::testing::project(tx, "web"));
        web.await.unwrap();
        for (at, id, project) in [
            (1, "older", "shop"),
            (2, "newer", "shop"),
            (3, "elsewhere", "web"),
            (4, "there too", "web"),
        ] {
            store
                .write(at, move |tx| {
                    let bot = "qa";
                    let new = new_run(id);
                    insert(
                        tx,
                        NewRun {
                            bot,
                            project,
                            ..new
                        },
                    )?;
                    set_status(tx, id, RunStatus::Cancelled, None, None)
                })
                .await
                .unwrap();
        }
        for (scope, last) in [
            (Scope::Project("shop"), &["newer", "older"][..]),
            (Scope::Project("nowhere"), &[]),
            (Scope::Every, &["there too", "elsewhere"]),
        ] {
            let read = store.read(move |c| last_ended_of(c, "qa", scope, 2)).await;
            assert_eq!(ids(read.unwrap()), last, "{scope:?}");
        }
    }
}
