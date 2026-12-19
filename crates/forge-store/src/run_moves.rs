//! Which run left each ref where (`run_moves`), and the runs whose moves
//! couldn't be known (`unsettled_runs`): ADR 13.
//!
//! forged lists a repository's refs around each command line of a run and
//! keeps each one the line left at another commit. A commit or
//! pull-request event is caused by the run that moved its ref there.

use crate::runs::{self, Run};
use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, params};

/// A ref a command line left at another commit than it found it at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// Its full name (`refs/heads/main`), or `HEAD` for the worktree's.
    pub name: String,
    pub sha: String,
}

/// Keep `moves` as the run `run_id`'s.
pub fn put(tx: &mut Tx<'_>, run_id: &str, moves: &[Move]) -> Result<()> {
    let now = tx.now_ms();
    let mut st = tx
        .conn()
        .prepare_cached("INSERT INTO run_moves (ref, sha, run_id, at) VALUES (?1, ?2, ?3, ?4)")?;
    for m in moves {
        st.execute(params![m.name, m.sha, run_id, now])?;
    }
    Ok(())
}

/// The run that last left the ref `name` at `sha`, if one did.
pub fn left(conn: &Connection, name: &str, sha: &str) -> Result<Option<Run>> {
    let sql = "SELECT run_id FROM run_moves WHERE ref = ?1 AND sha = ?2
               ORDER BY at DESC, rowid DESC LIMIT 1";
    let id: Option<String> = conn
        .query_row(sql, params![name, sha], |r| r.get(0))
        .optional()?;
    id.map_or(Ok(None), |id| runs::get(conn, &id))
}

/// The run that last left any ref at `sha`, if one did: what a pull
/// request's head is, whatever ref a push took it from.
pub fn left_anywhere(conn: &Connection, sha: &str) -> Result<Option<Run>> {
    let sql = "SELECT run_id FROM run_moves WHERE sha = ?1
               ORDER BY at DESC, rowid DESC LIMIT 1";
    let id: Option<String> = conn.query_row(sql, [sha], |r| r.get(0)).optional()?;
    id.map_or(Ok(None), |id| runs::get(conn, &id))
}

/// Mark the run `run_id` as one whose moves can't be known: the next look
/// at its repository's branches, and the next at its pull requests, take
/// what moved as its.
pub fn unsettle(tx: &mut Tx<'_>, run_id: &str) -> Result<()> {
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO unsettled_runs (run_id, at) VALUES (?1, ?2)
         ON CONFLICT (run_id) DO UPDATE SET at = ?2, branches_settled = 0, pulls_settled = 0",
        params![run_id, now],
    )?;
    Ok(())
}

/// What a look looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looked {
    Branches,
    PullRequests,
}

/// A run whose moves can't be known.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub run: Run,
    /// When it was marked.
    pub at_ms: i64,
    branches_settled: bool,
    pulls_settled: bool,
}

impl Mark {
    /// Whether a look of this kind is still to take what it moved.
    pub fn open_for(&self, looked: Looked) -> bool {
        match looked {
            Looked::Branches => !self.branches_settled,
            Looked::PullRequests => !self.pulls_settled,
        }
    }
}

/// Every unsettled run.
pub fn marks(conn: &Connection) -> Result<Vec<Mark>> {
    let mut st = conn.prepare_cached(
        "SELECT run_id, at, branches_settled, pulls_settled FROM unsettled_runs ORDER BY at",
    )?;
    let rows: Vec<(String, i64, bool, bool)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut all = Vec::with_capacity(rows.len());
    for (id, at_ms, branches_settled, pulls_settled) in rows {
        if let Some(run) = runs::get(conn, &id)? {
            all.push(Mark {
                run,
                at_ms,
                branches_settled,
                pulls_settled,
            });
        }
    }
    Ok(all)
}

/// A look of this kind took what the run `run_id` moved; once both kinds
/// have, it's settled.
pub fn settle(tx: &mut Tx<'_>, run_id: &str, looked: Looked) -> Result<()> {
    let column = match looked {
        Looked::Branches => "branches_settled",
        Looked::PullRequests => "pulls_settled",
    };
    let conn = tx.conn();
    conn.execute(
        &format!("UPDATE unsettled_runs SET {column} = 1 WHERE run_id = ?1"),
        [run_id],
    )?;
    conn.execute(
        "DELETE FROM unsettled_runs
         WHERE run_id = ?1 AND branches_settled = 1 AND pulls_settled = 1",
        [run_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs::{NewRun, insert};
    use crate::testing::store;
    use forge_core::authz::Authorization;
    use forge_core::run::{RunMode, WorkspaceKind};

    fn run<'a>(id: &'a str, project: Option<&'a str>) -> NewRun<'a> {
        NewRun {
            id,
            bot: "developer",
            channel: "all",
            authorization: Authorization::YouConfirmed,
            mode: RunMode::Interactive,
            workspace: WorkspaceKind::None,
            parent: None,
            trigger_message: None,
            config_snapshot: "snap",
            budget_tokens: 1000,
            project,
            workspace_path: None,
            budget: None,
            card: None,
            automation: None,
            at_commit: None,
            workflow: None,
        }
    }

    fn moved(name: &str, sha: &str) -> Move {
        Move {
            name: name.into(),
            sha: sha.into(),
        }
    }

    fn id(r: Option<Run>) -> Option<String> {
        r.map(|r| r.id)
    }

    /// A ref at a commit is the run's that left it there last; at another,
    /// or another ref at it, no run's, but its head is still found.
    #[tokio::test]
    async fn a_ref_is_known_by_the_run_that_left_it() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                insert(tx, run("r1", None))?;
                insert(tx, run("r2", None))?;
                put(
                    tx,
                    "r1",
                    &[moved("refs/heads/main", "a"), moved("HEAD", "b")],
                )?;
                put(tx, "r2", &[moved("refs/heads/main", "a")])
            })
            .await
            .unwrap();
        let left_at = |name: &'static str, sha: &'static str| {
            move |c: &Connection| left(c, name, sha).map(id)
        };
        let r2 = Some("r2".to_string());
        assert_eq!(
            store.read(left_at("refs/heads/main", "a")).await.unwrap(),
            r2
        );
        assert_eq!(
            store.read(left_at("refs/heads/main", "b")).await.unwrap(),
            None
        );
        assert_eq!(
            store.read(left_at("refs/heads/x", "a")).await.unwrap(),
            None
        );
        let head = store.read(|c| left_anywhere(c, "b").map(id)).await.unwrap();
        assert_eq!(head.as_deref(), Some("r1"));
    }

    /// A mark is open for each kind of look until one of that kind settles
    /// it, and gone once both have; marked again, it's open again.
    #[tokio::test]
    async fn a_mark_is_open_until_both_looks_settle_it() {
        let (_dir, store) = store().await;
        let open = |looked: Looked| {
            move |c: &Connection| {
                let all = marks(c)?;
                Ok(all
                    .iter()
                    .filter(|m| m.open_for(looked))
                    .map(|m| m.run.id.clone())
                    .collect())
            }
        };
        store
            .write(1, |tx| {
                insert(tx, run("r1", Some("shop")))?;
                insert(tx, run("r2", Some("blog")))?;
                unsettle(tx, "r1")?;
                unsettle(tx, "r2")
            })
            .await
            .unwrap();
        store
            .write(2, |tx| settle(tx, "r1", Looked::Branches))
            .await
            .unwrap();
        let branches: Vec<String> = store.read(open(Looked::Branches)).await.unwrap();
        assert_eq!(branches, ["r2"]);
        let pulls: Vec<String> = store.read(open(Looked::PullRequests)).await.unwrap();
        assert_eq!(pulls, ["r1", "r2"]);
        store
            .write(3, |tx| settle(tx, "r1", Looked::PullRequests))
            .await
            .unwrap();
        let all = store.read(marks).await.unwrap();
        assert_eq!(all.len(), 1, "r1 is settled");
        store.write(4, |tx| unsettle(tx, "r2")).await.unwrap();
        store
            .write(5, |tx| settle(tx, "r2", Looked::Branches))
            .await
            .unwrap();
        store.write(6, |tx| unsettle(tx, "r2")).await.unwrap();
        let branches: Vec<String> = store.read(open(Looked::Branches)).await.unwrap();
        assert_eq!(branches, ["r2"], "marked again");
    }
}
