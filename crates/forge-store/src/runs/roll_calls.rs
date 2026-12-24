//! The runs of a roll call (spec §6.2): those your `@all` started, found by
//! the message it's in.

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

#[cfg(test)]
mod tests {
    use super::super::tests::new_run;
    use super::super::{NewRun, insert};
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
                    let trigger_message = Some(message);
                    let new = new_run(id);
                    insert(
                        tx,
                        NewRun {
                            mode,
                            trigger_message,
                            ..new
                        },
                    )?;
                }
                roll_call(tx.conn(), "m1")
            })
            .await
            .unwrap();
        let ids: Vec<&str> = found.iter().map(|run| run.id.as_str()).collect();
        assert_eq!(ids, ["lead", "qa"]);
    }
}
