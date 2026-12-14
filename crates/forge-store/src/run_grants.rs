//! Permissions given for one run (spec §8.4, §15.2): "allow for this run".
//! The grant itself is the caller's JSON; the store keeps it and its order.

use crate::{Result, Tx};
use rusqlite::{Connection, params};
use serde_json::json;

/// Add a grant to a run, announced as `run.granted`.
pub fn add(tx: &mut Tx<'_>, run_id: &str, run_subject: &str, rule_json: &str) -> Result<()> {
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

/// A run's grants, oldest first.
pub fn list(conn: &Connection, run_id: &str) -> Result<Vec<String>> {
    let mut st =
        conn.prepare_cached("SELECT rule_json FROM run_grants WHERE run_id = ?1 ORDER BY id")?;
    let rows = st.query_map([run_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};

    #[tokio::test]
    async fn grants_belong_to_their_run() {
        let (_dir, store) = store().await;
        let ((), events) = store
            .write(2, |tx| {
                insert_run(tx, "a")?;
                insert_run(tx, "b")?;
                add(tx, "a", "run:1", r#"{"kind":"command"}"#)?;
                add(tx, "a", "run:1", r#"{"kind":"files"}"#)
            })
            .await
            .unwrap();
        assert_eq!(events.last().unwrap().kind, "run.granted");
        assert_eq!(
            store.read(|c| list(c, "a")).await.unwrap(),
            [r#"{"kind":"command"}"#, r#"{"kind":"files"}"#]
        );
        assert!(store.read(|c| list(c, "b")).await.unwrap().is_empty());
    }
}
