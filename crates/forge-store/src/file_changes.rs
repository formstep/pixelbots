//! Files a run read, wrote or deleted (spec §7.1, §15.2): the audit trail,
//! and what the stale-write check compares against after a resume.

use crate::{Result, Tx, named};
use forge_core::approval::EditedFile;
use forge_core::diff::LineCount;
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
    /// The path from the run's folder, as it's shown.
    pub shown: &'a str,
    /// What a write or a delete puts in and takes out, if it's text.
    pub lines: Option<LineCount>,
}

/// Record a file the run touched. Writes and deletes are announced as
/// `file.written` and `file.deleted`; reads are only recorded.
pub fn record(tx: &mut Tx<'_>, change: NewFileChange<'_>) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO file_changes
             (run_id, project, path, op, before_hash, after_hash, at, shown, added, removed)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            change.run_id,
            change.project,
            change.path,
            change.op.as_str(),
            change.before_hash,
            change.after_hash,
            tx.now_ms(),
            change.shown,
            change.lines.map(|l| l.added),
            change.lines.map(|l| l.removed)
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

/// The files that `runs` edited with their edit tools.
///
/// Each is there once with all its lines in and out, in the order they were
/// first edited. An edit that left a file as it was is none, and a file with
/// one edit whose lines aren't known has none that are.
pub fn edited(conn: &Connection, runs: &[&str]) -> Result<Vec<EditedFile>> {
    let mut st = conn.prepare_cached(
        "SELECT COALESCE(shown, path), op, added, removed FROM file_changes
         WHERE run_id IN (SELECT value FROM json_each(?1)) AND op IN ('write', 'delete')
             AND before_hash IS NOT after_hash
         ORDER BY id",
    )?;
    let rows = st.query_map([json!(runs).to_string()], |r| {
        let op = named(r, 1, "file op", FileOp::parse)?;
        let lines = r.get::<_, Option<u32>>(2)?.zip(r.get(3)?);
        Ok(EditedFile {
            path: r.get(0)?,
            lines: lines.map(|(added, removed)| LineCount { added, removed }),
            deleted: op == FileOp::Delete,
        })
    })?;
    let mut files: Vec<EditedFile> = Vec::new();
    for edit in rows {
        let edit = edit?;
        match files.iter_mut().find(|file| file.path == edit.path) {
            None => files.push(edit),
            Some(file) => {
                file.lines = file.lines.zip(edit.lines).map(|(all, more)| all.plus(more));
                file.deleted = edit.deleted;
            }
        }
    }
    Ok(files)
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
            shown: path.trim_start_matches("/p/"),
            lines: None,
        }
    }

    #[tokio::test]
    async fn the_files_runs_edited_are_each_there_once_with_all_their_lines() {
        let edit = |path, op, lines: Option<(u32, u32)>| NewFileChange {
            lines: lines.map(|(added, removed)| LineCount { added, removed }),
            ..change(path, op, (op != FileOp::Delete).then_some("h"))
        };
        let (_dir, store) = store().await;
        store
            .write(2, move |tx| {
                insert_run(tx, "r")?;
                insert_run(tx, "next")?;
                insert_run(tx, "other")?;
                record(tx, edit("/p/b", FileOp::Write, Some((3, 1))))?;
                record(tx, edit("/p/read", FileOp::Read, None))?;
                record(tx, edit("/p/a", FileOp::Write, Some((5, 0))))?;
                record(tx, edit("/p/b", FileOp::Write, Some((2, 2))))?;
                record(tx, edit("/p/shot.png", FileOp::Write, None))?;
                record(tx, edit("/p/shot.png", FileOp::Write, Some((1, 1))))?;
                let same = NewFileChange {
                    before_hash: Some("h"),
                    ..edit("/p/same", FileOp::Write, Some((0, 0)))
                };
                record(tx, same)?;
                let gone = NewFileChange {
                    run_id: "next",
                    before_hash: Some("h"),
                    ..edit("/p/a", FileOp::Delete, Some((0, 5)))
                };
                record(tx, gone)?;
                let others = NewFileChange {
                    run_id: "other",
                    ..edit("/p/theirs", FileOp::Write, Some((1, 0)))
                };
                record(tx, others)
            })
            .await
            .unwrap();
        let files = store.read(|c| edited(c, &["r", "next"])).await.unwrap();
        let files: Vec<_> = files
            .iter()
            .map(|f| {
                let lines = f.lines.map(|l| (l.added, l.removed));
                (f.path.as_str(), lines, f.deleted)
            })
            .collect();
        assert_eq!(
            files,
            [
                ("b", Some((5, 3)), false),
                ("a", Some((5, 5)), true),
                ("shot.png", None, false),
            ]
        );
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
