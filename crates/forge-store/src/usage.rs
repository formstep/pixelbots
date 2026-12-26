//! What a factory's runs used since a moment: by bot, by the routine
//! that started the work, and by card. A run counts from when it was made,
//! with all it used, as the budgets in `routines` count it.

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

/// What the runs made in `from_ms..to_ms` used.
pub fn between(conn: &Connection, from_ms: i64, to_ms: i64) -> Result<Used> {
    let sql = format!("SELECT {USED} FROM runs r WHERE r.created_at >= ?1 AND r.created_at < ?2");
    Ok(conn.query_row(&sql, [from_ms, to_ms], |r| used(r, 0))?)
}

/// Each bot's since `since_ms`, the most first.
pub fn by_bot(conn: &Connection, since_ms: i64) -> Result<Vec<(String, Used)>> {
    let sql = format!(
        "SELECT r.bot, {USED} FROM runs r WHERE r.created_at >= ?1
         GROUP BY r.bot ORDER BY used DESC, r.bot"
    );
    let mut st = conn.prepare_cached(&sql)?;
    let rows = st.query_map([since_ms], |r| Ok((r.get(0)?, used(r, 1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// By the routine that started the work since `since_ms`, itself or as
/// a workflow run, the most first; none for what you started.
pub fn by_routine(conn: &Connection, since_ms: i64) -> Result<Vec<(Option<String>, Used)>> {
    let sql = format!(
        "SELECT COALESCE(r.routine, w.routine) AS started, {USED}
         FROM runs r LEFT JOIN workflow_runs w ON w.id = r.workflow_run
         WHERE r.created_at >= ?1 GROUP BY started ORDER BY used DESC, started"
    );
    let mut st = conn.prepare_cached(&sql)?;
    let rows = st.query_map([since_ms], |r| Ok((r.get(0)?, used(r, 1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// By the card worked on since `since_ms`, the most first.
pub fn by_card(conn: &Connection, since_ms: i64) -> Result<Vec<(OnCard, Used)>> {
    let sql = format!(
        "SELECT r.card, c.title, {USED} FROM runs r LEFT JOIN cards c ON c.number = r.card
         WHERE r.created_at >= ?1 GROUP BY r.card ORDER BY used DESC, r.card"
    );
    let mut st = conn.prepare_cached(&sql)?;
    let rows = st.query_map([since_ms], |r| Ok(((r.get(0)?, r.get(1)?), used(r, 2)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// How many of the runs made since `since_ms` failed.
pub fn failed(conn: &Connection, since_ms: i64) -> Result<u32> {
    let sql = "SELECT COUNT(*) FROM runs WHERE created_at >= ?1 AND status = ?2";
    let failed = params![since_ms, RunStatus::Failed.as_str()];
    Ok(conn.query_row(sql, failed, |r| r.get(0))?)
}

/// How many asks came since `since_ms`, but for those a newer one took the
/// place of, and how long those answered waited, on average.
pub fn asks(conn: &Connection, since_ms: i64) -> Result<(u32, Option<i64>)> {
    let sql = "SELECT COUNT(*),
                      CAST(AVG(CASE WHEN status IN (?3, ?4) THEN resolved_at - created_at END)
                           AS INTEGER)
               FROM approvals WHERE created_at >= ?1 AND status <> ?2";
    let these = params![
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
                    between(c, 0, DAY)?,
                    between(c, DAY, 2 * DAY)?,
                    by_bot(c, DAY)?,
                    by_routine(c, DAY)?,
                    by_card(c, DAY)?,
                    failed(c, DAY)?,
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
                Ok((asks(tx.conn(), DAY)?, asks(tx.conn(), 9 * DAY)?))
            })
            .await
            .unwrap();
        assert_eq!(read, ((4, Some(200)), (0, None)));
    }
}
