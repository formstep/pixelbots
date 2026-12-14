//! Files a run read, wrote or deleted (spec §7.1, §15.2): the audit trail,
//! and what the stale-write check compares against after a resume.

use crate::{Result, Tx};
use forge_core::run::FileOp;
use rusqlite::{Connection, params};
use serde_json::json;
use std::collections::HashMap;

/// One file a run touched, recorded with the step that touched it.
#[derive(Debug, Clone, Copy)]
pub struct NewFileChange<'a> {
    pub run_id: &'a str,
    /// Shown in events, e.g. `run:7`.
    pub run_subject: &'a str,
    pub project: Option<&'a str>,
    /// The real path.
    pub path: &'a str,
    pub op: FileOp,
    pub before_hash: Option<&'a str>,
    pub after_hash: Option<&'a str>,
}

/// Record a file the run touched. Writes and deletes are announced as
/// `file.written` and `file.deleted`; reads are only recorded.
pub fn record(tx: &mut Tx<'_>, change: NewFileChange<'_>) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO file_changes (run_id, project, path, op, before_hash, after_hash, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            change.run_id,
            change.project,
            change.path,
            change.op.as_str(),
            change.before_hash,
            change.after_hash,
            tx.now_ms()
        ],
    )?;
    let kind = match change.op {
        FileOp::Read => return Ok(()),
        FileOp::Write => "file.written",
        FileOp::Delete => "file.deleted",
    };
    tx.event(
        kind,
        change.run_subject,
        json!({ "run_id": change.run_id, "project": change.project, "path": change.path }),
    )?;
    Ok(())
}

/// What the run last saw of each path it touched: the content hash it read
/// or wrote, or `None` if it deleted the file.
pub fn last_seen(conn: &Connection, run_id: &str) -> Result<HashMap<String, Option<String>>> {
    let mut st = conn.prepare_cached(
        "SELECT path, after_hash FROM file_changes
         WHERE id IN (SELECT MAX(id) FROM file_changes WHERE run_id = ?1 GROUP BY path)",
    )?;
    let rows = st.query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};

    fn change<'a>(path: &'a str, op: FileOp, after: Option<&'a str>) -> NewFileChange<'a> {
        NewFileChange {
            run_id: "r",
            run_subject: "run:1",
            project: Some("shop"),
            path,
            op,
            before_hash: None,
            after_hash: after,
        }
    }

    #[tokio::test]
    async fn the_last_thing_seen_of_each_path_wins() {
        let (_dir, store) = store().await;
        store.write(2, |tx| insert_run(tx, "r")).await.unwrap();
        let ((), events) = store
            .write(3, |tx| {
                record(tx, change("/p/a", FileOp::Read, Some("h1")))?;
                record(tx, change("/p/a", FileOp::Write, Some("h2")))?;
                record(tx, change("/p/b", FileOp::Read, Some("h3")))?;
                record(tx, change("/p/b", FileOp::Delete, None))
            })
            .await
            .unwrap();
        let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["file.written", "file.deleted"]);

        let seen = store.read(|c| last_seen(c, "r")).await.unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen["/p/a"].as_deref(), Some("h2"));
        assert_eq!(seen["/p/b"], None);
        assert!(
            store
                .read(|c| last_seen(c, "other"))
                .await
                .unwrap()
                .is_empty()
        );
    }
}
