//! The runs of a roll call (spec §6.2): those your `@all` started, found by
//! the message it's in, and how a query tells them from the lead's unasked
//! ones.

use super::{COLUMNS, Run, from_row};
use crate::Result;
use forge_core::run::RunMode;
use rusqlite::{Connection, params};

/// The roll call the message `message` started, oldest run first. A bot the
/// message names by itself isn't among them.
pub fn roll_call(conn: &Connection, message: &str) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs WHERE trigger_message = ?1 AND mode = ?2 ORDER BY number"
    ))?;
    let rows = st.query_map(params![message, RunMode::RollCall.as_str()], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// [`Run::unasked`] in SQL, of the row that `run` names.
pub(crate) fn unasked(run: &str) -> String {
    let roll_call = RunMode::RollCall.as_str();
    format!("({run}.mode = '{roll_call}' AND {run}.trigger_message IS NULL)")
}

#[cfg(test)]
mod tests {
    use super::super::tests::new_run;
    use super::super::{NewRun, StartedBy, insert};
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn a_roll_call_is_the_runs_of_its_message_that_only_read() {
        let (_dir, store) = store().await;
        let (found, _) = store
            .write(5, |tx| {
                for (id, message, mode) in [
                    ("named", "m1", RunMode::Interactive),
                    ("lead", "m1", RunMode::RollCall),
                    ("qa", "m1", RunMode::RollCall),
                    ("before", "m0", RunMode::RollCall),
                ] {
                    let new = NewRun {
                        mode,
                        started_by: StartedBy::Message(message),
                        ..new_run(id)
                    };
                    insert(tx, new)?;
                }
                roll_call(tx.conn(), "m1")
            })
            .await
            .unwrap();
        let ids: Vec<&str> = found.iter().map(|run| run.id.as_str()).collect();
        assert_eq!(ids, ["lead", "qa"]);
    }
}
