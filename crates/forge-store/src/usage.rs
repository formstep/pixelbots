//! What a factory's runs used in a stretch of time, how many of them failed
//! and how often bots asked for you.
//!
//! A run counts from when it was made, with all it used, as the budgets in
//! `routines` count it. Each takes a project to count that one's alone;
//! `None` counts them all.

use crate::Result;
use forge_core::approval::ApprovalStatus;
use forge_core::run::RunStatus;
use rusqlite::{Connection, Row, params};

/// Tokens, and the runs that used them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Used {
    pub tokens: i64,
    pub runs: u32,
}

/// The runs of the project that's a query's first param, or of all.
const OF: &str = "(?1 IS NULL OR r.project = ?1)";

/// What the runs made in `from_ms..to_ms` used.
pub fn between(conn: &Connection, project: Option<&str>, from_ms: i64, to_ms: i64) -> Result<Used> {
    let sql = format!(
        "SELECT COALESCE(SUM(r.tokens_in + r.tokens_out), 0), COUNT(*)
         FROM runs r WHERE {OF} AND r.created_at >= ?2 AND r.created_at < ?3"
    );
    let used = |r: &Row<'_>| {
        Ok(Used {
            tokens: r.get(0)?,
            runs: r.get(1)?,
        })
    };
    Ok(conn.query_row(&sql, params![project, from_ms, to_ms], used)?)
}

/// How many of the runs made since `since_ms` failed.
pub fn failed(conn: &Connection, project: Option<&str>, since_ms: i64) -> Result<u32> {
    let sql =
        format!("SELECT COUNT(*) FROM runs r WHERE {OF} AND r.created_at >= ?2 AND r.status = ?3");
    let failed = params![project, since_ms, RunStatus::Failed.as_str()];
    Ok(conn.query_row(&sql, failed, |r| r.get(0))?)
}

/// How many asks came since `since_ms`, but for those a newer one took the
/// place of, and how long those answered waited, on average.
///
/// An ask is the project's of its run or its workflow run, else of where it stands: its
/// card or its chat.
pub fn asks(conn: &Connection, project: Option<&str>, since_ms: i64) -> Result<(u32, Option<i64>)> {
    let sql = "SELECT COUNT(*),
                      CAST(AVG(CASE WHEN a.status IN (?4, ?5) THEN a.resolved_at - a.created_at END)
                           AS INTEGER)
               FROM approvals a
               LEFT JOIN runs r ON r.id = a.run_id
               LEFT JOIN workflow_runs w ON w.id = a.workflow_run_id
               LEFT JOIN cards c ON '#' || c.number = a.channel
               WHERE a.created_at >= ?2 AND a.status <> ?3
                   AND (?1 IS NULL OR COALESCE(r.project, w.project, c.project, a.channel) = ?1)";
    let these = params![
        project,
        since_ms,
        ApprovalStatus::Superseded.as_str(),
        ApprovalStatus::Approved.as_str(),
        ApprovalStatus::Rejected.as_str(),
    ];
    Ok(conn.query_row(sql, these, |r| Ok((r.get(0)?, r.get(1)?)))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs::StartedBy;
    use crate::testing::store;
    use forge_core::authz::Authorization;
    use forge_core::run::{RunMode, WorkspaceKind};

    const DAY: i64 = 86_400_000;

    fn run(id: &str) -> crate::runs::NewRun<'_> {
        crate::runs::NewRun {
            id,
            bot: "developer",
            channel: "all",
            authorization: Authorization::YouConfirmed,
            mode: RunMode::Interactive,
            workspace: WorkspaceKind::None,
            started_by: StartedBy::Message("asked"),
            config_snapshot: "snap",
            budget_tokens: 1000,
            project: "shop",
            workspace_path: None,
            budget: None,
        }
    }

    fn spent(tokens: i64, runs: u32) -> Used {
        Used { tokens, runs }
    }

    #[tokio::test]
    async fn a_day_has_the_runs_made_on_it_and_all_they_used() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| crate::runs::insert(tx, run("before")))
            .await
            .unwrap();
        store
            .write(DAY, |tx| {
                for id in ["a", "b", "c"] {
                    crate::runs::insert(tx, run(id))?;
                }
                tx.conn().execute_batch(
                    "UPDATE runs SET tokens_in = 10, tokens_out = 1;
                     UPDATE runs SET tokens_in = 100 WHERE id = 'a';
                     UPDATE runs SET status = 'failed' WHERE id IN ('c', 'before');",
                )?;
                Ok(())
            })
            .await
            .unwrap();
        let read = store
            .read(|c| {
                let days = [between(c, None, 0, DAY)?, between(c, None, DAY, 2 * DAY)?];
                Ok((days, failed(c, None, DAY)?))
            })
            .await
            .unwrap();
        assert_eq!(read, ([spent(11, 1), spent(123, 3)], 1));
    }

    #[tokio::test]
    async fn an_ask_that_waits_or_ran_out_isnt_in_how_long_you_took() {
        let (_dir, store) = store().await;
        let (read, _) = store
            .write(DAY, |tx| {
                for (status, asked, answered) in [
                    ("approved", DAY, Some(DAY + 100)),
                    ("rejected", DAY, Some(DAY + 300)),
                    ("expired", DAY, Some(DAY + 9000)),
                    ("pending", DAY, None),
                    ("superseded", DAY, Some(DAY + 9000)),
                    ("approved", 1, Some(DAY)),
                ] {
                    tx.conn().execute(
                        "INSERT INTO approvals (kind, status, requested_by, payload, created_at,
                                                resolved_at)
                         VALUES ('permission', ?1, 'qa', '{}', ?2, ?3)",
                        params![status, asked, answered],
                    )?;
                }
                Ok((asks(tx.conn(), None, DAY)?, asks(tx.conn(), None, 9 * DAY)?))
            })
            .await
            .unwrap();
        assert_eq!(read, ((4, Some(200)), (0, None)));
    }

    #[tokio::test]
    async fn a_projects_use_is_its_own_runs_and_asks() {
        let (_dir, store) = store().await;
        let (read, _) = store
            .write(DAY, |tx| {
                crate::testing::project(tx, "site")?;
                crate::runs::insert(tx, run("a"))?;
                let site = crate::runs::NewRun {
                    project: "site",
                    ..run("b")
                };
                crate::runs::insert(tx, site)?;
                tx.conn().execute_batch(
                    "UPDATE runs SET tokens_in = 10, status = 'failed';
                     UPDATE runs SET tokens_in = 7 WHERE id = 'b';
                     INSERT INTO approvals (kind, status, run_id, requested_by, channel, payload,
                                            created_at)
                     VALUES ('permission', 'pending', 'a', 'qa', 'all', '{}', 86400000),
                            ('permission', 'pending', 'b', 'qa', 'all', '{}', 86400000),
                            ('mention', 'pending', NULL, 'qa', 'site', '{}', 86400000);",
                )?;
                let c = tx.conn();
                let of = |project: &str| {
                    let project = Some(project);
                    Ok::<_, crate::StoreError>((
                        between(c, project, DAY, 2 * DAY)?,
                        failed(c, project, DAY)?,
                        asks(c, project, DAY)?.0,
                    ))
                };
                Ok((of("site")?, of("nowhere")?, asks(c, None, DAY)?.0))
            })
            .await
            .unwrap();
        let (site, nowhere, all_asks) = read;
        assert_eq!((site, all_asks), ((spent(7, 1), 1, 2), 3));
        assert_eq!(nowhere, (spent(0, 0), 0, 0));
    }
}
