//! Snapshots saved before destructive git commands (spec §8.6): where the
//! ref is, what it saved and whether you restored it. Each one is announced
//! as `git.snapshot`, each restore as `git.restored`.

use crate::{Result, StoreError, Tx, unknown};
use forge_core::git::{Saved, SnapshotKind};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

/// A snapshot as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitSnapshot {
    pub id: i64,
    pub git_ref: String,
    pub repo: String,
    pub commit: String,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub kind: SnapshotKind,
    pub command: String,
    /// The refs and stash entries it saved.
    pub saved: Vec<Saved>,
    /// It holds the worktree, which a restore puts back.
    pub files: bool,
    pub run_id: Option<String>,
    pub project: Option<String>,
    pub restored_at: Option<i64>,
    pub created_at: i64,
}

/// A snapshot to record.
#[derive(Debug, Clone, Copy)]
pub struct NewGitSnapshot<'a> {
    pub git_ref: &'a str,
    pub repo: &'a str,
    pub commit: &'a str,
    pub head: Option<&'a str>,
    pub branch: Option<&'a str>,
    pub kind: SnapshotKind,
    pub command: &'a str,
    pub saved: &'a [Saved],
    pub files: bool,
    pub run_id: Option<&'a str>,
    pub project: Option<&'a str>,
}

pub fn record(tx: &mut Tx<'_>, s: &NewGitSnapshot<'_>) -> Result<i64> {
    let saved = json!(s.saved).to_string();
    tx.conn().execute(
        "INSERT INTO git_snapshots
             (git_ref, repo, commit_sha, head_sha, branch, kind, command, saved_refs,
              run_id, project, created_at, files)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            s.git_ref,
            s.repo,
            s.commit,
            s.head,
            s.branch,
            s.kind.as_str(),
            s.command,
            saved,
            s.run_id,
            s.project,
            tx.now_ms(),
            s.files
        ],
    )?;
    let id = tx.conn().last_insert_rowid();
    tx.event(
        "git.snapshot",
        &format!("git_snapshot:{id}"),
        json!({
            "id": id,
            "kind": s.kind.as_str(),
            "command": s.command,
            "git_ref": s.git_ref,
            "run_id": s.run_id,
            "project": s.project,
        }),
    )?;
    Ok(id)
}

const COLUMNS: &str = "id, git_ref, repo, commit_sha, head_sha, branch, kind, command, saved_refs,
                       run_id, project, restored_at, created_at, files";

fn row(r: &Row<'_>) -> rusqlite::Result<GitSnapshot> {
    let kind: String = r.get(6)?;
    let saved: String = r.get(8)?;
    Ok(GitSnapshot {
        id: r.get(0)?,
        git_ref: r.get(1)?,
        repo: r.get(2)?,
        commit: r.get(3)?,
        head: r.get(4)?,
        branch: r.get(5)?,
        kind: SnapshotKind::parse(&kind).ok_or_else(|| unknown("snapshot kind", &kind))?,
        command: r.get(7)?,
        saved: serde_json::from_str(&saved).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(8, rusqlite::types::Type::Text, e.into())
        })?,
        run_id: r.get(9)?,
        project: r.get(10)?,
        restored_at: r.get(11)?,
        created_at: r.get(12)?,
        files: r.get(13)?,
    })
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<GitSnapshot>> {
    let sql = format!("SELECT {COLUMNS} FROM git_snapshots WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], row).optional()?)
}

/// The newest snapshots first.
pub fn recent(conn: &Connection, limit: u32) -> Result<Vec<GitSnapshot>> {
    let sql = format!("SELECT {COLUMNS} FROM git_snapshots ORDER BY id DESC LIMIT ?1");
    let mut st = conn.prepare(&sql)?;
    let rows = st.query_map([limit], row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Mark a snapshot restored; `before` is the snapshot of what was there.
pub fn restored(tx: &mut Tx<'_>, id: i64, before: i64) -> Result<()> {
    let now = tx.now_ms();
    let changed = tx.conn().execute(
        "UPDATE git_snapshots SET restored_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    if changed == 0 {
        return Err(StoreError::NotFound(format!("snapshot {id}")));
    }
    tx.event(
        "git.restored",
        &format!("git_snapshot:{id}"),
        json!({ "id": id, "before": before }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn snapshots_are_kept_announced_and_marked_restored() {
        let (_dir, store) = store().await;
        let saved = vec![Saved::Ref {
            name: "refs/heads/topic".into(),
            commit: "abc".into(),
        }];
        let kept = saved.clone();
        let (id, events) = store
            .write(5, move |tx| {
                record(
                    tx,
                    &NewGitSnapshot {
                        git_ref: "refs/forge/snapshots/r-3-1",
                        repo: "/code/shop",
                        commit: "c0ffee",
                        head: Some("abc"),
                        branch: Some("main"),
                        kind: SnapshotKind::Before(forge_core::git::Destructive::ResetHard),
                        command: "git reset --hard HEAD~1",
                        saved: &saved,
                        files: false,
                        run_id: None,
                        project: Some("shop"),
                    },
                )
            })
            .await
            .unwrap();
        assert_eq!(events.last().unwrap().kind, "git.snapshot");
        let snap = store.read(move |c| get(c, id)).await.unwrap().unwrap();
        assert_eq!(snap.saved, kept);
        assert!(!snap.files);
        assert_eq!(snap.restored_at, None);
        let ((), events) = store
            .write(9, move |tx| restored(tx, id, id))
            .await
            .unwrap();
        assert_eq!(events.last().unwrap().kind, "git.restored");
        let snap = store.read(|c| recent(c, 10)).await.unwrap();
        assert_eq!(snap[0].restored_at, Some(9));
        store
            .write(9, |tx| restored(tx, 99, 1))
            .await
            .expect_err("no such snapshot");
    }

    /// Before saved entries were typed, each was a pair, a stash entry told
    /// by its name.
    #[tokio::test]
    async fn a_row_written_before_saved_entries_were_typed_reads() {
        let (_dir, store) = store().await;
        let old = r#"[["refs/tags/v1","a1"],["stash@{0}","b2"],["refs/stash@{1}","c3"]]"#;
        store
            .write(1, move |tx| {
                tx.conn().execute(
                    "INSERT INTO git_snapshots
                         (git_ref, repo, commit_sha, kind, command, saved_refs, created_at)
                     VALUES ('refs/forge/snapshots/x', '/r', 'c', 'drop_stash', 'git x', ?1, 0)",
                    [old],
                )?;
                Ok(())
            })
            .await
            .unwrap();
        let snap = store.read(|c| recent(c, 10)).await.unwrap();
        assert!(snap[0].files, "every snapshot then held the worktree");
        let stash = |stash, commit: &str| Saved::Stash {
            stash,
            commit: commit.into(),
        };
        assert_eq!(
            snap[0].saved,
            [
                Saved::Ref {
                    name: "refs/tags/v1".into(),
                    commit: "a1".into()
                },
                stash(0, "b2"),
                stash(1, "c3"),
            ]
        );
    }

    #[tokio::test]
    async fn a_row_that_doesnt_read_is_corrupt_not_empty() {
        let (_dir, store) = store().await;
        for (kind, saved) in [("reset-hard", "[]"), ("restore", "{not json")] {
            store
                .write(1, move |tx| {
                    tx.conn().execute(
                        "INSERT INTO git_snapshots
                             (git_ref, repo, commit_sha, kind, command, saved_refs, created_at)
                         VALUES ('refs/forge/snapshots/x', '/r', 'c', ?1, 'git x', ?2, 0)",
                        params![kind, saved],
                    )?;
                    Ok(())
                })
                .await
                .unwrap();
            store
                .read(|c| recent(c, 10))
                .await
                .expect_err(&format!("kind {kind}, saved {saved}"));
            store
                .write(2, |tx| {
                    tx.conn().execute("DELETE FROM git_snapshots", [])?;
                    Ok(())
                })
                .await
                .unwrap();
        }
    }
}
