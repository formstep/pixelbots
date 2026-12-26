//! What a factory's runs used since a moment: by bot, by the routine
//! that started the work, and by card.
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

/// The card runs worked on, by its number and its title now.
pub type OnCard = (Option<i64>, Option<String>);

const USED: &str = "COALESCE(SUM(r.tokens_in + r.tokens_out), 0) AS used, COUNT(*)";

fn used(r: &Row<'_>, at: usize) -> rusqlite::Result<Used> {
    Ok(Used {
        tokens: r.get(at)?,
        runs: r.get(at + 1)?,
    })
}

/// The runs of the project that's a query's first param, or of all.
const OF: &str = "(?1 IS NULL OR r.project = ?1)";

/// What the runs made in `from_ms..to_ms` used.
pub fn between(conn: &Connection, project: Option<&str>, from_ms: i64, to_ms: i64) -> Result<Used> {
    let sql = format!(
        "SELECT {USED} FROM runs r WHERE {OF} AND r.created_at >= ?2 AND r.created_at < ?3"
    );
    Ok(conn.query_row(&sql, params![project, from_ms, to_ms], |r| used(r, 0))?)
}

/// Each bot's since `since_ms`, the most first.
pub fn by_bot(
    conn: &Connection,
    project: Option<&str>,
    since_ms: i64,
) -> Result<Vec<(String, Used)>> {
    let sql = format!(
        "SELECT r.bot, {USED} FROM runs r WHERE {OF} AND r.created_at >= ?2
         GROUP BY r.bot ORDER BY used DESC, r.bot"
    );
    let mut st = conn.prepare_cached(&sql)?;
    let rows = st.query_map(params![project, since_ms], |r| Ok((r.get(0)?, used(r, 1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// By the routine that started the work since `since_ms`, itself or as
/// a workflow run, the most first; none for what you started.
pub fn by_routine(
    conn: &Connection,
    project: Option<&str>,
    since_ms: i64,
) -> Result<Vec<(Option<String>, Used)>> {
    let sql = format!(
        "SELECT COALESCE(r.routine, w.routine) AS started, {USED}
         FROM runs r LEFT JOIN workflow_runs w ON w.id = r.workflow_run
         WHERE {OF} AND r.created_at >= ?2 GROUP BY started ORDER BY used DESC, started"
    );
    let mut st = conn.prepare_cached(&sql)?;
    let rows = st.query_map(params![project, since_ms], |r| Ok((r.get(0)?, used(r, 1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// By the card worked on since `since_ms`, the most first.
pub fn by_card(
    conn: &Connection,
    project: Option<&str>,
    since_ms: i64,
) -> Result<Vec<(OnCard, Used)>> {
    let sql = format!(
        "SELECT r.card, c.title, {USED} FROM runs r LEFT JOIN cards c ON c.number = r.card
         WHERE {OF} AND r.created_at >= ?2 GROUP BY r.card ORDER BY used DESC, r.card"
    );
    let mut st = conn.prepare_cached(&sql)?;
    let rows = st.query_map(params![project, since_ms], |r| {
        Ok(((r.get(0)?, r.get(1)?), used(r, 2)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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
    use serde_json::json;

    const DAY: i64 = 86_400_000;

    fn run<'a>(id: &'a str, bot: &'a str, routine: Option<&'a str>) -> crate::runs::NewRun<'a> {
        crate::runs::NewRun {
            id,
            bot,
            channel: "all",
            authorization: Authorization::YouConfirmed,
            mode: RunMode::Interactive,
            workspace: WorkspaceKind::None,
            started_by: routine.map_or(StartedBy::Setup, |name| StartedBy::Routine {
                name,
                commit: None,
                by: None,
            }),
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
    async fn a_days_tokens_are_told_by_bot_by_what_started_them_and_by_card() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| crate::runs::insert(tx, run("before", "qa", None)))
            .await
            .unwrap();
        store
            .write(DAY, |tx| {
                let inputs = json!({});
                let workflow = crate::workflow_runs::NewWorkflowRun {
                    id: "w",
                    number: 1,
                    workflow: "heal",
                    version: 1,
                    config_snapshot: "snap",
                    inputs: &inputs,
                    channel: "all",
                    project: "shop",
                    card: None,
                    worktree: None,
                    authorization: Authorization::StandingPolicy,
                    chain: None,
                    budget_tokens: 1000,
                    routine: Some("heal-errors"),
                };
                crate::workflow_runs::insert(tx, workflow)?;
                for new in [
                    run("a", "developer", None),
                    run("b", "developer", None),
                    run("c", "reviewer", Some("review")),
                    run("d", "ops", None),
                ] {
                    crate::runs::insert(tx, new)?;
                }
                tx.conn().execute_batch(
                    "UPDATE runs SET tokens_in = 10, tokens_out = 1;
                     UPDATE runs SET tokens_in = 100 WHERE id = 'a';
                     UPDATE runs SET card = 7 WHERE id = 'a';
                     UPDATE runs SET workflow_run = 'w' WHERE id = 'd';
                     UPDATE runs SET status = 'failed' WHERE id IN ('c', 'before');",
                )?;
                Ok(())
            })
            .await
            .unwrap();
        let read = store
            .read(|c| {
                Ok((
                    between(c, None, 0, DAY)?,
                    between(c, None, DAY, 2 * DAY)?,
                    by_bot(c, None, DAY)?,
                    by_routine(c, None, DAY)?,
                    by_card(c, None, DAY)?,
                    failed(c, None, DAY)?,
                ))
            })
            .await
            .unwrap();
        let named = |name: &str, used| (name.to_string(), used);
        assert_eq!((read.0, read.1), (spent(11, 1), spent(134, 4)));
        assert_eq!(
            read.2,
            [
                named("developer", spent(112, 2)),
                named("ops", spent(11, 1)),
                named("reviewer", spent(11, 1)),
            ]
        );
        assert_eq!(
            read.3,
            [
                (None, spent(112, 2)),
                (Some("heal-errors".into()), spent(11, 1)),
                (Some("review".into()), spent(11, 1)),
            ],
            "a workflow's steps are its routine's"
        );
        let gone = (Some(7), None);
        assert_eq!(
            read.4,
            [(gone, spent(101, 1)), ((None, None), spent(33, 3))]
        );
        assert_eq!(read.5, 1);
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
                crate::runs::insert(tx, run("a", "developer", None))?;
                let site = crate::runs::NewRun {
                    project: "site",
                    ..run("b", "qa", Some("review"))
                };
                crate::runs::insert(tx, site)?;
                tx.conn().execute_batch(
                    "UPDATE runs SET tokens_in = 10, status = 'failed';
                     UPDATE runs SET tokens_in = 7, card = 3 WHERE id = 'b';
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
                        by_bot(c, project, DAY)?,
                        by_routine(c, project, DAY)?,
                        by_card(c, project, DAY)?,
                        (failed(c, project, DAY)?, asks(c, project, DAY)?.0),
                    ))
                };
                Ok((of("site")?, of("nowhere")?, asks(c, None, DAY)?.0))
            })
            .await
            .unwrap();
        let used = spent(7, 1);
        let (site, nowhere, all_asks) = read;
        assert_eq!(site.0, used);
        assert_eq!(site.1, [("qa".to_string(), used)]);
        assert_eq!(site.2, [(Some("review".to_string()), used)]);
        assert_eq!(site.3, [((Some(3), None), used)]);
        assert_eq!((site.4, all_asks), ((1, 2), 3));
        assert_eq!((nowhere.0, nowhere.4), (spent(0, 0), (0, 0)));
    }
}
