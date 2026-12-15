//! Permissions given for one run (spec §8.4, §15.2): "allow for this run",
//! kept in the order given.

use crate::{Result, StoreError, Tx};
use forge_core::permissions::Grant;
use rusqlite::{Connection, params};
use serde_json::json;

/// Add a grant to a run, announced as `run.granted`.
pub fn add(tx: &mut Tx<'_>, run_id: &str, run_subject: &str, grant: &Grant) -> Result<()> {
    // Fields in their declared order, as people read them in the log.
    let rule_json = serde_json::to_string(grant)
        .map_err(|e| StoreError::Corrupt(format!("a grant can't be written: {e}")))?;
    tx.conn().execute(
        "INSERT INTO run_grants (run_id, rule_json, created_at) VALUES (?1, ?2, ?3)",
        params![run_id, rule_json, tx.now_ms()],
    )?;
    tx.event(
        "run.granted",
        run_subject,
        json!({ "run_id": run_id, "grant": rule_json }),
    )?;
    Ok(())
}

/// A run's grants, oldest first. A grant that doesn't read is an error:
/// leaving it out could drop a `never`.
pub fn list(conn: &Connection, run_id: &str) -> Result<Vec<Grant>> {
    let mut st =
        conn.prepare_cached("SELECT rule_json FROM run_grants WHERE run_id = ?1 ORDER BY id")?;
    let rows = st.query_map([run_id], |r| {
        let json: String = r.get(0)?;
        serde_json::from_str(&json).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};
    use forge_core::permissions::Mode;
    use forge_core::run::FileOp;

    #[tokio::test]
    async fn grants_belong_to_their_run() {
        let (_dir, store) = store().await;
        let ((), events) = store
            .write(2, |tx| {
                insert_run(tx, "a")?;
                insert_run(tx, "b")?;
                add(tx, "a", "run:1", &command())?;
                add(tx, "a", "run:1", &files())
            })
            .await
            .unwrap();
        assert_eq!(events.last().unwrap().kind, "run.granted");
        assert_eq!(
            events.last().unwrap().data["grant"],
            r#"{"kind":"files","op":"write","mode":"always"}"#
        );
        assert_eq!(
            store.read(|c| list(c, "a")).await.unwrap(),
            [command(), files()]
        );
        assert!(store.read(|c| list(c, "b")).await.unwrap().is_empty());
    }

    fn command() -> Grant {
        Grant::Command {
            rule: "cargo test".into(),
            mode: Mode::Always,
        }
    }

    fn files() -> Grant {
        Grant::Files {
            op: FileOp::Write,
            mode: Mode::Always,
        }
    }

    #[tokio::test]
    async fn a_grant_that_cant_be_read_is_an_error_not_left_out() {
        let (_dir, store) = store().await;
        for bad in [
            "{not json",
            r#"{"kind":"command"}"#,
            r#"{"kind":"sudo","rule":"x","mode":"always"}"#,
            r#"{"kind":"command","rule":"x","mode":"always","scope":"all"}"#,
        ] {
            store
                .write(1, move |tx| {
                    tx.conn().execute("DELETE FROM run_grants", [])?;
                    if crate::runs::get(tx.conn(), "a")?.is_none() {
                        insert_run(tx, "a")?;
                    }
                    tx.conn().execute(
                        "INSERT INTO run_grants (run_id, rule_json, created_at) VALUES ('a', ?1, 0)",
                        [bad],
                    )?;
                    Ok(())
                })
                .await
                .unwrap();
            store
                .read(|c| list(c, "a"))
                .await
                .expect_err(&format!("a run grant that can't be read: {bad}"));
        }
    }
}
