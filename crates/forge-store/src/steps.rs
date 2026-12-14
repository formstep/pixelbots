//! The run journal (spec §7.4).
//!
//! A step is written as `started` before it happens and `finished` after. A
//! step still `started` after an unclean stop becomes `unknown` and is never
//! retried automatically if it had effects.

use crate::{Result, StoreError, Tx};
use forge_core::run::StepStatus;
use rusqlite::{Connection, Row, params};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub run_id: String,
    pub n: i64,
    /// e.g. `model_turn`, `tool_call`.
    pub kind: String,
    pub status: StepStatus,
    pub side_effect: bool,
    pub idempotency_key: Option<String>,
    pub summary: Option<String>,
    pub output: Option<String>,
    pub started_at_ms: i64,
    pub finished_at_ms: Option<i64>,
}

/// What a step is, recorded before it runs.
#[derive(Debug, Clone, Copy)]
pub struct NewStep<'a> {
    pub run_id: &'a str,
    pub kind: &'a str,
    pub side_effect: bool,
    pub idempotency_key: Option<&'a str>,
    pub summary: Option<&'a str>,
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Step> {
    let status: String = r.get(3)?;
    Ok(Step {
        run_id: r.get(0)?,
        n: r.get(1)?,
        kind: r.get(2)?,
        status: StepStatus::parse(&status).ok_or_else(|| crate::unknown("step status", &status))?,
        side_effect: r.get(4)?,
        idempotency_key: r.get(5)?,
        summary: r.get(6)?,
        output: r.get(7)?,
        started_at_ms: r.get(8)?,
        finished_at_ms: r.get(9)?,
    })
}

/// Journal a step as started; returns its number within the run.
pub fn start(tx: &mut Tx<'_>, step: NewStep<'_>) -> Result<i64> {
    let n: i64 = tx.conn().query_row(
        "SELECT COALESCE(MAX(n), 0) + 1 FROM run_steps WHERE run_id = ?1",
        [step.run_id],
        |r| r.get(0),
    )?;
    tx.conn().execute(
        "INSERT INTO run_steps (run_id, n, kind, status, side_effect, idempotency_key, summary, started_at)
         VALUES (?1, ?2, ?3, 'started', ?4, ?5, ?6, ?7)",
        params![
            step.run_id,
            n,
            step.kind,
            step.side_effect,
            step.idempotency_key,
            step.summary,
            tx.now_ms()
        ],
    )?;
    Ok(n)
}

/// Record how a started step ended.
pub fn finish(
    tx: &mut Tx<'_>,
    run_id: &str,
    n: i64,
    status: StepStatus,
    output: Option<&str>,
) -> Result<()> {
    let changed = tx.conn().execute(
        "UPDATE run_steps SET status = ?3, output = ?4, finished_at = ?5
         WHERE run_id = ?1 AND n = ?2 AND status = 'started'",
        params![run_id, n, status.as_str(), output, tx.now_ms()],
    )?;
    if changed == 0 {
        return Err(StoreError::Conflict(format!(
            "step {n} of run {run_id} isn't in progress"
        )));
    }
    Ok(())
}

/// Mark every unfinished step of a run `unknown`; returns their numbers.
pub(crate) fn mark_unknown(tx: &Tx<'_>, run_id: &str) -> Result<Vec<i64>> {
    let mut st = tx.conn().prepare(
        "UPDATE run_steps SET status = 'unknown'
         WHERE run_id = ?1 AND status = 'started' RETURNING n",
    )?;
    let rows = st.query_map([run_id], |r| r.get(0))?;
    let mut numbers: Vec<i64> = rows.collect::<rusqlite::Result<_>>()?;
    numbers.sort_unstable();
    Ok(numbers)
}

pub fn list(conn: &Connection, run_id: &str) -> Result<Vec<Step>> {
    let mut st = conn.prepare_cached(
        "SELECT run_id, n, kind, status, side_effect, idempotency_key, summary, output, started_at, finished_at
         FROM run_steps WHERE run_id = ?1 ORDER BY n",
    )?;
    let rows = st.query_map([run_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
