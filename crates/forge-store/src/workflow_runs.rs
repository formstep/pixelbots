//! Workflow runs and the attempts at their steps (spec §9.2).
//!
//! Each change appends a `workflow.*` event. A step's run is in its
//! workflow run's chain, at its depth ([`crate::runs::NewRun::workflow`]);
//! a workflow run in no chain is the root of its own, so a chain's root
//! may name a workflow run rather than a run.

use crate::{Result, StoreError, Tx, counters};
use forge_core::authz::Authorization;
use forge_core::workflow::{AttemptStatus, Tried, WorkflowStatus};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkflowRun {
    pub id: String,
    pub number: i64,
    pub workflow: String,
    pub version: u32,
    pub config_snapshot: String,
    pub inputs: Value,
    pub status: WorkflowStatus,
    pub channel: String,
    pub project: Option<String>,
    pub card: Option<i64>,
    pub worktree_path: Option<String>,
    pub branch: Option<String>,
    pub base_sha: Option<String>,
    pub authorization: Authorization,
    pub root_id: String,
    pub depth: i64,
    pub budget_tokens: i64,
    pub error: Option<String>,
    pub started_at_ms: i64,
    pub updated_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    /// Each time you resume it, its steps get their attempts again.
    pub round: u32,
    /// The automation that started it, if one did.
    pub automation: Option<String>,
}

/// A workflow run to start.
#[derive(Debug, Clone, Copy)]
pub struct NewWorkflowRun<'a> {
    pub id: &'a str,
    /// From [`number`], taken before its worktree is made, whose branch
    /// it names.
    pub number: i64,
    pub workflow: &'a str,
    pub version: u32,
    pub config_snapshot: &'a str,
    pub inputs: &'a Value,
    pub channel: &'a str,
    pub project: Option<&'a str>,
    pub card: Option<i64>,
    /// Its worktree, on its own branch, from the commit it was made at.
    pub worktree: Option<Worktree<'a>>,
    pub authorization: Authorization,
    /// The chain it's in, as its root's id and its depth; its own, at 0,
    /// if none.
    pub chain: Option<(&'a str, i64)>,
    pub budget_tokens: i64,
    /// The automation that starts it, if one does.
    pub automation: Option<&'a str>,
}

/// Where a workflow run works: its worktree, made before its first step,
/// when the commit its branch starts from is known ([`set_base`]).
#[derive(Debug, Clone, Copy)]
pub struct Worktree<'a> {
    pub path: &'a str,
    pub branch: &'a str,
}

/// One attempt at one step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Attempt {
    pub workflow_run_id: String,
    pub step: String,
    pub attempt: u32,
    pub status: AttemptStatus,
    /// The bot's run, for a bot step.
    pub run_id: Option<String>,
    pub outputs: Option<Value>,
    pub error: Option<String>,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub round: u32,
}

impl Attempt {
    /// What comes next goes by.
    pub fn tried(&self) -> Tried<'_> {
        Tried {
            step: &self.step,
            round: self.round,
            status: self.status,
        }
    }
}

/// How an attempt ended.
#[derive(Debug, Clone, Copy)]
pub enum Ended<'a> {
    Passed(&'a Value),
    Failed(&'a str),
    /// You stopped its run.
    Stopped(&'a str),
}

const COLUMNS: &str = "id, number, workflow, version, config_snapshot, inputs, status, channel, \
    project, card, worktree_path, branch, base_sha, authorization, root_id, depth, budget_tokens, \
    error, started_at, updated_at, ended_at, round, automation";

fn json_at(r: &Row<'_>, at: usize) -> rusqlite::Result<Value> {
    let text: String = r.get(at)?;
    serde_json::from_str(&text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(at, rusqlite::types::Type::Text, e.into())
    })
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<WorkflowRun> {
    let status: String = r.get(6)?;
    let authorization: String = r.get(13)?;
    Ok(WorkflowRun {
        id: r.get(0)?,
        number: r.get(1)?,
        workflow: r.get(2)?,
        version: r.get(3)?,
        config_snapshot: r.get(4)?,
        inputs: json_at(r, 5)?,
        status: WorkflowStatus::parse(&status)
            .ok_or_else(|| crate::unknown("workflow status", &status))?,
        channel: r.get(7)?,
        project: r.get(8)?,
        card: r.get(9)?,
        worktree_path: r.get(10)?,
        branch: r.get(11)?,
        base_sha: r.get(12)?,
        authorization: Authorization::parse(&authorization)
            .ok_or_else(|| crate::unknown("authorization", &authorization))?,
        root_id: r.get(14)?,
        depth: r.get(15)?,
        budget_tokens: r.get(16)?,
        error: r.get(17)?,
        started_at_ms: r.get(18)?,
        updated_at_ms: r.get(19)?,
        ended_at_ms: r.get(20)?,
        round: r.get(21)?,
        automation: r.get(22)?,
    })
}

/// The next workflow run's number. Each is taken once, whether or not a
/// run comes of it.
pub fn number(tx: &mut Tx<'_>) -> Result<i64> {
    counters::next(tx, "workflow_run")
}

/// Start a workflow run: `workflow.started`.
pub fn insert(tx: &mut Tx<'_>, new: NewWorkflowRun<'_>) -> Result<WorkflowRun> {
    let number = new.number;
    let (root_id, depth) = new.chain.unwrap_or((new.id, 0));
    let tree = new.worktree;
    let now = tx.now_ms();
    tx.conn().execute(
        &format!(
            "INSERT INTO workflow_runs ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, \
             ?10, ?16, ?17, ?18, ?11, ?12, ?13, ?14, NULL, ?15, ?15, NULL, 1, ?19)"
        ),
        params![
            new.id,
            number,
            new.workflow,
            new.version,
            new.config_snapshot,
            new.inputs.to_string(),
            WorkflowStatus::Running.as_str(),
            new.channel,
            new.project,
            new.card,
            new.authorization.as_str(),
            root_id,
            depth,
            new.budget_tokens,
            now,
            tree.map(|t| t.path),
            tree.map(|t| t.branch),
            None::<&str>,
            new.automation,
        ],
    )?;
    let subject = format!("workflow:{number}");
    let data = json!({ "workflow": new.workflow, "run": number, "card": new.card });
    tx.event("workflow.started", &subject, data)?;
    get(tx.conn(), new.id)?.ok_or_else(|| StoreError::NotFound(new.id.into()))
}

/// The worktree of `id` was made, its branch from the commit `sha`.
pub fn set_base(tx: &mut Tx<'_>, id: &str, sha: &str) -> Result<WorkflowRun> {
    let now = tx.now_ms();
    tx.conn().execute(
        "UPDATE workflow_runs SET base_sha = ?2, updated_at = ?3 WHERE id = ?1 AND base_sha IS NULL",
        params![id, sha, now],
    )?;
    get(tx.conn(), id)?.ok_or_else(|| StoreError::NotFound(id.into()))
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<WorkflowRun>> {
    let sql = format!("SELECT {COLUMNS} FROM workflow_runs WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], from_row).optional()?)
}

pub fn by_number(conn: &Connection, number: i64) -> Result<Option<WorkflowRun>> {
    let sql = format!("SELECT {COLUMNS} FROM workflow_runs WHERE number = ?1");
    Ok(conn.query_row(&sql, [number], from_row).optional()?)
}

/// The workflow runs in `status`, oldest first.
/// The workflow runs `card` started, oldest first.
pub fn of_card(conn: &Connection, card: i64) -> Result<Vec<WorkflowRun>> {
    let sql = format!("SELECT {COLUMNS} FROM workflow_runs WHERE card = ?1 ORDER BY number");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([card], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The newest workflow run each card started, by card.
pub fn newest_by_card(conn: &Connection) -> Result<std::collections::HashMap<i64, WorkflowRun>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM workflow_runs WHERE number IN
             (SELECT MAX(number) FROM workflow_runs WHERE card IS NOT NULL GROUP BY card)"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([], from_row)?;
    let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(all.into_iter().filter_map(|w| Some((w.card?, w))).collect())
}

pub fn with_status(conn: &Connection, status: WorkflowStatus) -> Result<Vec<WorkflowRun>> {
    let sql = format!("SELECT {COLUMNS} FROM workflow_runs WHERE status = ?1 ORDER BY number");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([status.as_str()], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The newest workflow runs, newest first.
pub fn list(conn: &Connection, limit: u32) -> Result<Vec<WorkflowRun>> {
    let sql = format!("SELECT {COLUMNS} FROM workflow_runs ORDER BY number DESC LIMIT ?1");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The tokens its steps' runs, and the runs they led to, have used.
pub fn tokens_used(conn: &Connection, id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(tokens_in + tokens_out), 0) FROM runs WHERE workflow_run = ?1",
        [id],
        |r| r.get(0),
    )?)
}

/// Move it to `status`, saying why if it failed or paused:
/// `workflow.<status>`. One that has ended doesn't move again; one you
/// resume from paused starts a new round.
pub fn set_status(
    tx: &mut Tx<'_>,
    id: &str,
    status: WorkflowStatus,
    error: Option<&str>,
) -> Result<WorkflowRun> {
    let run = get(tx.conn(), id)?.ok_or_else(|| StoreError::NotFound(id.into()))?;
    if run.status.is_over() {
        return Err(StoreError::Conflict(format!(
            "workflow run #{} has already {}",
            run.number, run.status
        )));
    }
    let now = tx.now_ms();
    let ended = status.is_over().then_some(now);
    let resumed = run.status == WorkflowStatus::Paused && status == WorkflowStatus::Running;
    let round = run.round + u32::from(resumed);
    tx.conn().execute(
        "UPDATE workflow_runs SET status = ?2, error = ?3, updated_at = ?4, ended_at = ?5, \
         round = ?6 WHERE id = ?1",
        params![id, status.as_str(), error, now, ended, round],
    )?;
    let subject = format!("workflow:{}", run.number);
    let data = json!({ "workflow": run.workflow, "run": run.number, "error": error });
    tx.event(&format!("workflow.{status}"), &subject, data)?;
    get(tx.conn(), id)?.ok_or_else(|| StoreError::NotFound(id.into()))
}

const ATTEMPT_COLUMNS: &str =
    "workflow_run_id, step, attempt, status, run_id, outputs, error, started_at, ended_at, round";

fn attempt_from_row(r: &Row<'_>) -> rusqlite::Result<Attempt> {
    let status: String = r.get(3)?;
    let outputs: Option<String> = r.get(5)?;
    Ok(Attempt {
        workflow_run_id: r.get(0)?,
        step: r.get(1)?,
        attempt: r.get(2)?,
        status: AttemptStatus::parse(&status)
            .ok_or_else(|| crate::unknown("attempt status", &status))?,
        run_id: r.get(4)?,
        outputs: outputs
            .map(|text| {
                serde_json::from_str(&text).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        5,
                        rusqlite::types::Type::Text,
                        e.into(),
                    )
                })
            })
            .transpose()?,
        error: r.get(6)?,
        started_at_ms: r.get(7)?,
        ended_at_ms: r.get(8)?,
        round: r.get(9)?,
    })
}

/// Begin attempt `attempt` at `step` of `workflow`, in its round, by the
/// bot's run `run_id` if it's a bot step: `workflow.step.started`.
pub fn start_attempt(
    tx: &mut Tx<'_>,
    workflow: &WorkflowRun,
    step: &str,
    attempt: u32,
    run_id: Option<&str>,
) -> Result<()> {
    let now = tx.now_ms();
    tx.conn().execute(
        &format!(
            "INSERT INTO workflow_steps ({ATTEMPT_COLUMNS}) \
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, ?6, NULL, ?7)"
        ),
        params![
            workflow.id,
            step,
            attempt,
            AttemptStatus::Running.as_str(),
            run_id,
            now,
            workflow.round
        ],
    )?;
    let subject = format!("workflow:{}", workflow.number);
    let data = json!({ "run": workflow.number, "step": step, "attempt": attempt });
    tx.event("workflow.step.started", &subject, data)?;
    Ok(())
}

/// End an attempt: `workflow.step.<how>`.
pub fn end_attempt(
    tx: &mut Tx<'_>,
    workflow: &WorkflowRun,
    step: &str,
    attempt: u32,
    ended: Ended<'_>,
) -> Result<()> {
    let now = tx.now_ms();
    let (status, outputs, error) = match ended {
        Ended::Passed(outputs) => (AttemptStatus::Passed, Some(outputs.to_string()), None),
        Ended::Failed(why) => (AttemptStatus::Failed, None, Some(why)),
        Ended::Stopped(why) => (AttemptStatus::Stopped, None, Some(why)),
    };
    let changed = tx.conn().execute(
        "UPDATE workflow_steps SET status = ?4, outputs = ?5, error = ?6, ended_at = ?7 \
         WHERE workflow_run_id = ?1 AND step = ?2 AND attempt = ?3 AND status = 'running'",
        params![
            workflow.id,
            step,
            attempt,
            status.as_str(),
            outputs,
            error,
            now
        ],
    )?;
    if changed == 0 {
        return Err(StoreError::Conflict(format!(
            "step `{step}` of workflow run #{} has no attempt {attempt} under way",
            workflow.number
        )));
    }
    let subject = format!("workflow:{}", workflow.number);
    let data = json!({ "run": workflow.number, "step": step, "attempt": attempt, "error": error });
    tx.event(&format!("workflow.step.{status}"), &subject, data)?;
    Ok(())
}

/// Every attempt at every step of a workflow run, in the order they began.
pub fn attempts(conn: &Connection, workflow_run_id: &str) -> Result<Vec<Attempt>> {
    let sql = format!(
        "SELECT {ATTEMPT_COLUMNS} FROM workflow_steps WHERE workflow_run_id = ?1 \
         ORDER BY started_at, rowid"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([workflow_run_id], attempt_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The attempt a bot's run is, if it's a workflow step's.
pub fn attempt_of_run(conn: &Connection, run_id: &str) -> Result<Option<Attempt>> {
    let sql = format!("SELECT {ATTEMPT_COLUMNS} FROM workflow_steps WHERE run_id = ?1");
    Ok(conn
        .query_row(&sql, [run_id], attempt_from_row)
        .optional()?)
}

#[cfg(test)]
mod tests;
