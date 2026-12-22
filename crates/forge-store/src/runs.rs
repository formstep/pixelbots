//! Runs and their life cycle (spec §7.2). Every status change is checked
//! against [`RunStatus::can_transition_to`] and appends `run.<status>`.

use crate::workflow_runs::WorkflowRun;
use crate::{Result, StoreError, Tx, counters, json_if_any, named, steps, unknown};
use forge_core::authz::Authorization;
use forge_core::budget::RunBudget;
use forge_core::run::{RunMode, RunStatus, StepKind, WaitReason, WorkspaceKind};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Run {
    pub id: String,
    pub number: i64,
    pub bot: String,
    pub channel: String,
    pub status: RunStatus,
    pub wait_reason: Option<WaitReason>,
    pub authorization: Authorization,
    pub mode: RunMode,
    pub workspace: WorkspaceKind,
    pub root_id: String,
    pub parent_id: Option<String>,
    pub depth: i64,
    pub tainted: bool,
    /// What it read that tainted it, each said once, the first few kept.
    pub taint_sources: Vec<String>,
    pub trigger_message: Option<String>,
    pub config_snapshot: String,
    pub budget_tokens: i64,
    /// Input the model read afresh. Runs from before the two were told
    /// apart have what it read back from its cache in it too.
    pub tokens_in: i64,
    pub tokens_out: i64,
    /// Input it read back from its cache.
    pub tokens_cached: i64,
    pub error: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    pub project: Option<String>,
    /// The folder the run works in, fixed when it is created.
    pub workspace_path: Option<String>,
    /// The budgets in force (spec §7.3); `None` for runs from before
    /// budgets were kept.
    pub budget: Option<RunBudget>,
    /// Time spent running so far; waiting for you doesn't count.
    pub running_ms: i64,
    /// The card it works on: the one whose Ready started it (spec §10.1).
    pub card: Option<i64>,
    /// The automation that started it, or the run that led to it.
    pub automation: Option<String>,
    /// The commit its snapshot is of; none for the project's newest when
    /// it starts (spec §7.1).
    pub at_commit: Option<String>,
    /// The workflow run it's a step of, or the run that led to it is.
    pub workflow_run: Option<String>,
}

impl Run {
    /// Whether nobody at the keyboard started it, or the run it answers:
    /// an automation did, or a workflow run. Such a run is held to what
    /// the team's files let automated runs do, not to what you let yours
    /// do on this Mac (spec §9.1).
    pub fn unattended(&self) -> bool {
        self.automation.is_some() || self.workflow_run.is_some()
    }
}

/// Everything needed to create a run; it starts `queued`.
#[derive(Debug, Clone, Copy)]
pub struct NewRun<'a> {
    pub id: &'a str,
    pub bot: &'a str,
    pub channel: &'a str,
    pub authorization: Authorization,
    pub mode: RunMode,
    pub workspace: WorkspaceKind,
    pub parent: Option<&'a Run>,
    pub trigger_message: Option<&'a str>,
    pub config_snapshot: &'a str,
    pub budget_tokens: i64,
    pub project: Option<&'a str>,
    pub workspace_path: Option<&'a str>,
    /// The budgets it starts with.
    pub budget: Option<&'a RunBudget>,
    /// The card it works on, when a card in Ready starts it.
    pub card: Option<i64>,
    /// The automation that starts it; a run another run leads to has its
    /// parent's.
    pub automation: Option<&'a str>,
    /// The commit its snapshot is of: see [`Run::at_commit`].
    pub at_commit: Option<&'a str>,
    /// The workflow run it's a step of, whose chain it's in, at its depth:
    /// workflow steps aren't subject to the depth cap (spec §9.2). A run
    /// another run leads to has its parent's.
    pub workflow: Option<&'a WorkflowRun>,
}

impl<'a> NewRun<'a> {
    /// A run with what every run says. What only some have is left out,
    /// for the caller to set (`NewRun { card, ..NewRun::new(…) }`): no
    /// parent, message, project, folder, budgets, card, automation, commit
    /// or workflow.
    pub fn new(
        id: &'a str,
        bot: &'a str,
        channel: &'a str,
        authorization: Authorization,
        mode: RunMode,
        workspace: WorkspaceKind,
        config_snapshot: &'a str,
    ) -> Self {
        Self {
            id,
            bot,
            channel,
            authorization,
            mode,
            workspace,
            parent: None,
            trigger_message: None,
            config_snapshot,
            budget_tokens: 0,
            project: None,
            workspace_path: None,
            budget: None,
            card: None,
            automation: None,
            at_commit: None,
            workflow: None,
        }
    }
}

const COLUMNS: &str = "id, number, bot, channel, status, wait_reason, authorization, mode, \
    workspace, root_id, parent_id, depth, tainted, trigger_message, config_snapshot, \
    budget_tokens, tokens_in, tokens_out, error, created_at, updated_at, finished_at, \
    project, workspace_path, tokens_cached, budget, running_ms, card, taint_sources, \
    automation, at_commit, workflow_run";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Run> {
    let wait: Option<String> = r.get(5)?;
    Ok(Run {
        id: r.get(0)?,
        number: r.get(1)?,
        bot: r.get(2)?,
        channel: r.get(3)?,
        status: named(r, 4, "run status", RunStatus::parse)?,
        wait_reason: wait
            .map(|w| WaitReason::parse(&w).ok_or_else(|| unknown("wait reason", &w)))
            .transpose()?,
        authorization: named(r, 6, "authorization", Authorization::parse)?,
        mode: named(r, 7, "run mode", RunMode::parse)?,
        workspace: named(r, 8, "workspace", WorkspaceKind::parse)?,
        root_id: r.get(9)?,
        parent_id: r.get(10)?,
        depth: r.get(11)?,
        tainted: r.get(12)?,
        trigger_message: r.get(13)?,
        config_snapshot: r.get(14)?,
        budget_tokens: r.get(15)?,
        tokens_in: r.get(16)?,
        tokens_out: r.get(17)?,
        error: r.get(18)?,
        created_at_ms: r.get(19)?,
        updated_at_ms: r.get(20)?,
        finished_at_ms: r.get(21)?,
        project: r.get(22)?,
        workspace_path: r.get(23)?,
        tokens_cached: r.get(24)?,
        budget: json_if_any(r, 25)?,
        running_ms: r.get(26)?,
        card: r.get(27)?,
        taint_sources: crate::json(r, 28)?,
        automation: r.get(29)?,
        at_commit: r.get(30)?,
        workflow_run: r.get(31)?,
    })
}

/// The data every `run.*` event carries.
fn event_data(run: &Run) -> Value {
    json!({
        "run": run.number,
        "id": run.id,
        "bot": run.bot,
        "channel": run.channel,
        "status": run.status.as_str(),
        "wait_reason": run.wait_reason.map(WaitReason::as_str),
        "authorization": run.authorization.as_str(),
        "error": run.error,
        "card": run.card,
        "automation": run.automation,
    })
}

fn subject(run: &Run) -> String {
    format!("run:{}", run.number)
}

fn must_get(conn: &Connection, id: &str) -> Result<Run> {
    get(conn, id)?.ok_or_else(|| StoreError::NotFound(format!("there's no run {id}")))
}

/// Create a run in `queued` with the next run number.
pub fn insert(tx: &mut Tx<'_>, new: NewRun<'_>) -> Result<Run> {
    let number = counters::next(tx, "run")?;
    let (root_id, parent_id, depth) = match (new.parent, new.workflow) {
        (Some(p), _) => (p.root_id.clone(), Some(p.id.clone()), p.depth + 1),
        (None, Some(w)) => (w.root_id.clone(), None, w.depth),
        (None, None) => (new.id.to_string(), None, 0),
    };
    let workflow_run = new
        .workflow
        .map(|w| w.id.as_str())
        .or(new.parent.and_then(|p| p.workflow_run.as_deref()));
    tx.conn().execute(
        &format!(
            "INSERT INTO runs ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7, ?8, ?9, ?10, \
             ?11, 0, ?12, ?13, ?14, 0, 0, NULL, ?15, ?15, NULL, ?16, ?17, 0, ?18, 0, ?19, '[]', ?20, ?21, ?22)"
        ),
        params![
            new.id,
            number,
            new.bot,
            new.channel,
            RunStatus::Queued.as_str(),
            new.authorization.as_str(),
            new.mode.as_str(),
            new.workspace.as_str(),
            root_id,
            parent_id,
            depth,
            new.trigger_message,
            new.config_snapshot,
            new.budget_tokens,
            tx.now_ms(),
            new.project,
            new.workspace_path,
            new.budget.map(budget_json).transpose()?,
            new.card,
            new.automation
                .or(new.parent.and_then(|p| p.automation.as_deref())),
            new.at_commit,
            workflow_run,
        ],
    )?;
    let run = must_get(tx.conn(), new.id)?;
    tx.event("run.queued", &subject(&run), event_data(&run))?;
    Ok(run)
}

/// Whether what a run writes is marked as written after reading untrusted
/// content (spec §16.1): the run had read some by now, or can't be found,
/// so nothing it writes passes for clean by mistake.
pub fn tainted(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .query_row("SELECT tainted FROM runs WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .unwrap_or(true))
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<Run>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM runs WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

pub fn by_number(conn: &Connection, number: i64) -> Result<Option<Run>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM runs WHERE number = ?1"),
            [number],
            from_row,
        )
        .optional()?)
}

/// The newest `limit` runs, newest first.
pub fn list(conn: &Connection, limit: u32) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs ORDER BY number DESC LIMIT ?1"
    ))?;
    let rows = st.query_map([limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The runs a card started, oldest first.
pub fn of_card(conn: &Connection, card: i64) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs WHERE card = ?1 ORDER BY number"
    ))?;
    let rows = st.query_map([card], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The newest run each card started, by card.
pub fn newest_by_card(conn: &Connection) -> Result<HashMap<i64, Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs WHERE number IN
             (SELECT MAX(number) FROM runs WHERE card IS NOT NULL GROUP BY card)"
    ))?;
    let rows = st.query_map([], from_row)?;
    rows.map(|r| r.map(|run| (run.card.unwrap_or_default(), run)))
        .collect::<rusqlite::Result<_>>()
        .map_err(Into::into)
}

/// Runs in any of `statuses`, oldest first.
pub fn with_status(conn: &Connection, statuses: &[RunStatus]) -> Result<Vec<Run>> {
    let wanted: Vec<&str> = statuses.iter().map(|s| s.as_str()).collect();
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs WHERE status IN (SELECT value FROM json_each(?1)) ORDER BY number"
    ))?;
    let rows = st.query_map(
        [serde_json::to_string(&wanted).unwrap_or_default()],
        from_row,
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Move a run to `to` if its current status allows it.
pub fn set_status(
    tx: &mut Tx<'_>,
    id: &str,
    to: RunStatus,
    wait_reason: Option<WaitReason>,
    error: Option<&str>,
) -> Result<Run> {
    let run = must_get(tx.conn(), id)?;
    if !run.status.can_transition_to(to) {
        return Err(StoreError::Conflict(format!(
            "run #{} is {} and can't become {to}",
            run.number, run.status
        )));
    }
    let now = tx.now_ms();
    tx.conn().execute(
        "UPDATE runs SET status = ?2, wait_reason = ?3, error = ?4, updated_at = ?5,
             finished_at = COALESCE(?6, finished_at)
         WHERE id = ?1",
        params![
            id,
            to.as_str(),
            wait_reason.map(WaitReason::as_str),
            error,
            now,
            to.is_terminal().then_some(now)
        ],
    )?;
    let run = must_get(tx.conn(), id)?;
    tx.event(&format!("run.{to}"), &subject(&run), event_data(&run))?;
    if to.is_terminal() {
        crate::approvals::expire_for_run(tx, id)?;
        crate::notes::run_ended(tx, id, run.number, to == RunStatus::Completed)?;
    }
    Ok(run)
}

/// The most sources of a run's taint that are kept: enough to say why.
pub const MAX_TAINT_SOURCES: usize = 10;

/// Mark a run tainted: it has read `source`, untrusted (spec §16.1).
///
/// A mark is never taken back; each source, said in a few words, is kept
/// once (the first [`MAX_TAINT_SOURCES`]), and `run.tainted` announces the
/// first.
pub fn taint(tx: &mut Tx<'_>, id: &str, source: &str) -> Result<()> {
    let run = must_get(tx.conn(), id)?;
    let known = run.taint_sources.iter().any(|s| s == source);
    if run.tainted && (known || run.taint_sources.len() >= MAX_TAINT_SOURCES) {
        return Ok(());
    }
    // A clean run has no sources yet; a tainted one is here only with a new
    // source and room for it.
    let mut sources = run.taint_sources.clone();
    sources.push(source.to_string());
    let json = serde_json::to_string(&sources).map_err(|e| StoreError::Corrupt(e.to_string()))?;
    tx.conn().execute(
        "UPDATE runs SET tainted = 1, taint_sources = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, json, tx.now_ms()],
    )?;
    if !run.tainted {
        let run = must_get(tx.conn(), id)?;
        let mut data = event_data(&run);
        data["source"] = json!(source);
        tx.event("run.tainted", &subject(&run), data)?;
    }
    Ok(())
}

/// The run, if it still waits: an answer is taken only then. Checked
/// inside the transaction that stores the answer, since the run may have
/// been cancelled since it asked.
pub fn waiting(tx: &mut Tx<'_>, id: &str) -> Result<Run> {
    get(tx.conn(), id)?
        .filter(|r| r.status == RunStatus::Waiting)
        .ok_or_else(|| StoreError::Conflict("the run that asked isn't waiting anymore".into()))
}

/// Tokens a model call used, added to the run's totals.
#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    pub tokens_in: i64,
    pub tokens_cached: i64,
    pub tokens_out: i64,
}

pub fn add_usage(tx: &mut Tx<'_>, id: &str, usage: Usage) -> Result<()> {
    tx.conn().execute(
        "UPDATE runs SET tokens_in = tokens_in + ?2, tokens_cached = tokens_cached + ?3,
             tokens_out = tokens_out + ?4
         WHERE id = ?1",
        params![id, usage.tokens_in, usage.tokens_cached, usage.tokens_out],
    )?;
    Ok(())
}

/// The budgets in force from now on; the run's token budget is theirs.
pub fn set_budget(tx: &mut Tx<'_>, id: &str, budget: &RunBudget) -> Result<()> {
    let tokens = i64::try_from(budget.limits.tokens).unwrap_or(i64::MAX);
    tx.conn().execute(
        "UPDATE runs SET budget = ?2, budget_tokens = ?3 WHERE id = ?1",
        params![id, budget_json(budget)?, tokens],
    )?;
    Ok(())
}

fn budget_json(budget: &RunBudget) -> Result<String> {
    serde_json::to_string(budget).map_err(|e| StoreError::Corrupt(format!("a run's budget: {e}")))
}

/// Count time a run spent running.
pub fn add_running_ms(tx: &mut Tx<'_>, id: &str, ms: i64) -> Result<()> {
    tx.conn().execute(
        "UPDATE runs SET running_ms = running_ms + ?2 WHERE id = ?1",
        params![id, ms],
    )?;
    Ok(())
}

/// The Claude Code session the run goes on with; `None` while none got
/// going: the run has none yet, or Forge heard nothing from those it
/// started.
pub fn session(conn: &Connection, id: &str) -> Result<Option<String>> {
    let session = "SELECT session FROM runs WHERE id = ?1";
    Ok(conn.query_row(session, [id], |r| r.get(0))?)
}

/// The run's session `session` got going: the run goes on with it.
pub fn session_got_going(tx: &mut Tx<'_>, id: &str, session: &str) -> Result<()> {
    tx.conn().execute(
        "UPDATE runs SET session = ?2 WHERE id = ?1",
        params![id, session],
    )?;
    Ok(())
}

/// After an unclean stop: runs that were going become `interrupted`.
///
/// That is every run that was running, or waiting on something only a live
/// run can wait for (a provider); their unfinished steps become `unknown`.
/// Nothing is retried. A run waiting for your answer keeps waiting: the
/// answer starts it again. An automated run that [`goes_on`] is `queued`
/// again at once.
pub fn recover_after_crash(tx: &mut Tx<'_>) -> Result<Vec<Run>> {
    let stuck: Vec<Run> = with_status(tx.conn(), &[RunStatus::Running, RunStatus::Waiting])?
        .into_iter()
        .filter(|r| {
            r.status == RunStatus::Running
                || !r.wait_reason.is_some_and(WaitReason::outlives_forged)
        })
        .collect();
    let mut recovered = Vec::with_capacity(stuck.len());
    for run in stuck {
        let unknown_steps = steps::mark_unknown(tx, &run.id)?;
        // What a command it was running moved can't be known (ADR 13).
        if run.project.is_some() && cut_short_a_command(tx.conn(), &run.id, &unknown_steps)? {
            crate::run_moves::unsettle(tx, &run.id)?;
        }
        tx.conn().execute(
            "UPDATE runs SET status = 'interrupted', wait_reason = NULL, updated_at = ?2 WHERE id = ?1",
            params![run.id, tx.now_ms()],
        )?;
        let run = must_get(tx.conn(), &run.id)?;
        let mut data = event_data(&run);
        data["unknown_steps"] = json!(unknown_steps);
        tx.event("run.interrupted", &subject(&run), data)?;
        recovered.push(if goes_on(tx.conn(), &run, &unknown_steps)? {
            let gone_on = "UPDATE runs SET went_on = 1 WHERE id = ?1";
            tx.conn().execute(gone_on, [&run.id])?;
            set_status(tx, &run.id, RunStatus::Queued, None, None)?
        } else {
            run
        });
    }
    Ok(recovered)
}

/// Whether any of the steps `unknown` of a run ran a command line: what it
/// moved wasn't recorded. No other tool moves refs.
fn cut_short_a_command(conn: &Connection, run_id: &str, unknown: &[i64]) -> Result<bool> {
    for &n in unknown {
        let step = steps::get(conn, run_id, n)?;
        if step.is_some_and(|s| {
            s.kind == StepKind::ToolCall && s.tool.as_deref() == Some("run_command")
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether an interrupted run goes on without you: an automated one, once,
/// if nothing it was at could have changed anything (spec §7.4): its last
/// step, and each whose outcome is `unknown`, was a model call or a read.
fn goes_on(conn: &Connection, run: &Run, unknown: &[i64]) -> Result<bool> {
    if !matches!(run.mode, RunMode::Automated | RunMode::WorkflowStep) {
        return Ok(false);
    }
    let went_on = "SELECT went_on FROM runs WHERE id = ?1";
    if conn.query_row(went_on, [&run.id], |r| r.get(0))? {
        return Ok(false);
    }
    let steps = steps::list(conn, &run.id)?;
    let last = steps.last().map(|s| s.n);
    Ok(steps
        .iter()
        .filter(|s| last == Some(s.n) || unknown.contains(&s.n))
        .all(|s| !s.side_effect))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::NewStep;
    use crate::testing::store;
    use forge_core::run::StepStatus;

    fn new_run(id: &str) -> NewRun<'_> {
        NewRun {
            budget_tokens: 1000,
            ..NewRun::new(
                id,
                "developer",
                "all",
                Authorization::YouConfirmed,
                RunMode::Interactive,
                WorkspaceKind::None,
                "snap",
            )
        }
    }

    fn model_turn(run_id: &str) -> NewStep<'_> {
        NewStep {
            run_id,
            kind: StepKind::ModelCall,
            tool: None,
            args: None,
            side_effect: false,
            idempotency_key: None,
            summary: None,
        }
    }

    /// A newer Forge's status, or JSON cut short, is an error that says
    /// what doesn't read: never a run with a guessed status or no budget.
    #[tokio::test]
    async fn a_row_that_doesnt_read_is_an_error_not_a_guess() {
        let (_dir, store) = store().await;
        store.write(5, |tx| insert(tx, new_run("a"))).await.unwrap();
        let broken = |column: &'static str, value: &'static str| {
            let store = store.clone();
            async move {
                let (was, _) = store
                    .write(6, move |tx| {
                        let read = format!("SELECT {column} FROM runs");
                        let was: Option<String> = tx.conn().query_row(&read, [], |r| r.get(0))?;
                        tx.conn()
                            .execute(&format!("UPDATE runs SET {column} = ?1"), [value])?;
                        Ok(was)
                    })
                    .await
                    .unwrap();
                let read = store.read(|c| get(c, "a")).await;
                store
                    .write(7, move |tx| {
                        tx.conn()
                            .execute(&format!("UPDATE runs SET {column} = ?1"), [was])?;
                        Ok(())
                    })
                    .await
                    .unwrap();
                read.unwrap_err().to_string()
            }
        };
        let status = broken("status", "hibernating").await;
        assert!(
            status.contains("unknown run status `hibernating`"),
            "{status}"
        );
        let mode = broken("mode", "dreaming").await;
        assert!(mode.contains("unknown run mode `dreaming`"), "{mode}");
        let wait = broken("wait_reason", "the tide").await;
        assert!(wait.contains("unknown wait reason `the tide`"), "{wait}");
        let budget = broken("budget", r#"{"limits":"#).await;
        assert!(budget.contains("index: 25"), "{budget}");
        let sources = broken("taint_sources", "not a list").await;
        assert!(sources.contains("index: 28"), "{sources}");
        let run = store.read(|c| get(c, "a")).await.unwrap().unwrap();
        assert_eq!(run.budget, None, "a run from before budgets has none");
    }

    #[tokio::test]
    async fn a_run_keeps_its_budget_and_its_running_time() {
        let (_dir, store) = store().await;
        let (run, _) = store.write(5, |tx| insert(tx, new_run("a"))).await.unwrap();
        assert_eq!((run.budget, run.running_ms), (None, 0));
        let budget = RunBudget::new(forge_core::budget::Limits {
            tokens: 2000,
            tool_calls: 10,
            wall_time_ms: 60_000,
            tool_timeout_ms: 1000,
        });
        let (run, _) = store
            .write(6, move |tx| {
                set_budget(tx, "a", &budget)?;
                add_running_ms(tx, "a", 1500)?;
                add_running_ms(tx, "a", 500)?;
                must_get(tx.conn(), "a")
            })
            .await
            .unwrap();
        assert_eq!(run.budget, Some(budget));
        assert_eq!((run.budget_tokens, run.running_ms), (2000, 2000));
    }

    #[tokio::test]
    async fn a_budget_that_doesnt_read_is_an_error() {
        let (_dir, store) = store().await;
        store.write(5, |tx| insert(tx, new_run("a"))).await.unwrap();
        for bad in [r#"{"limits":{}}"#, "unlimited"] {
            store
                .write(6, move |tx| {
                    tx.conn()
                        .execute("UPDATE runs SET budget = ?1 WHERE id = 'a'", [bad])?;
                    Ok(())
                })
                .await
                .unwrap();
            store
                .read(move |c| get(c, "a"))
                .await
                .expect_err(&format!("`{bad}` isn't a budget"));
        }
    }

    #[tokio::test]
    async fn what_a_tainted_run_or_one_nobody_can_find_writes_is_tainted() {
        let (_dir, store) = store().await;
        let marks = store
            .write(5, |tx| {
                insert(tx, new_run("clean"))?;
                insert(tx, new_run("read"))?;
                taint(tx, "read", "shell output in #all")?;
                let mut marks = Vec::new();
                for run in ["clean", "read", "gone"] {
                    marks.push(tainted(tx.conn(), run)?);
                }
                // A message is marked the same way, in the transaction that
                // writes it.
                tx.conn().pragma_update(None, "foreign_keys", "OFF")?;
                crate::channels::ensure(tx, "all", "factory")?;
                for run in ["clean", "read", "gone"] {
                    let m = crate::messages::insert(
                        tx,
                        crate::messages::NewMessage {
                            id: run,
                            channel: "all",
                            author: "qa",
                            author_kind: "bot",
                            trust: "bot",
                            text: "Done.",
                            run_id: Some(run),
                            reply: None,
                            visibility: forge_core::chat::Visibility::All,
                            approval: None,
                        },
                    )?;
                    marks.push(m.tainted);
                }
                Ok(marks)
            })
            .await
            .unwrap();
        assert_eq!(marks.0, [false, true, true, false, true, true]);
    }

    #[tokio::test]
    async fn a_taint_keeps_each_source_once_and_is_announced_once() {
        let (_dir, store) = store().await;
        store.write(5, |tx| insert(tx, new_run("a"))).await.unwrap();
        let (run, events) = store
            .write(6, |tx| {
                taint(tx, "a", "shell output in #all")?;
                taint(tx, "a", "shell output in #all")?;
                taint(tx, "a", "a note left after reading untrusted content")?;
                for n in 0..MAX_TAINT_SOURCES {
                    taint(tx, "a", &format!("source {n}"))?;
                }
                must_get(tx.conn(), "a")
            })
            .await
            .unwrap();
        assert!(run.tainted);
        assert_eq!(run.taint_sources.len(), MAX_TAINT_SOURCES);
        assert_eq!(
            run.taint_sources[..3],
            [
                "shell output in #all",
                "a note left after reading untrusted content",
                "source 0"
            ]
        );
        let announced: Vec<&str> = events
            .iter()
            .filter(|e| e.kind == "run.tainted")
            .map(|e| e.data["source"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(announced, ["shell output in #all"]);
        let clean = store
            .write(7, |tx| insert(tx, new_run("b")))
            .await
            .unwrap()
            .0;
        assert_eq!((clean.tainted, clean.taint_sources.len()), (false, 0));
    }

    #[tokio::test]
    async fn runs_are_numbered_and_announce_themselves() {
        let (_dir, store) = store().await;
        let (a, _) = store.write(5, |tx| insert(tx, new_run("a"))).await.unwrap();
        let (b, events) = store.write(6, |tx| insert(tx, new_run("b"))).await.unwrap();
        assert_eq!((a.number, b.number), (1, 2));
        assert_eq!(
            (events[0].kind.as_str(), events[0].subject.as_str()),
            ("run.queued", "run:2")
        );
    }

    /// What `NewRun::new` leaves out, a run doesn't have.
    #[tokio::test]
    async fn a_run_has_only_what_it_was_given() {
        let (_dir, store) = store().await;
        let new = NewRun::new(
            "a",
            "qa",
            "dev",
            Authorization::System,
            RunMode::Setup,
            WorkspaceKind::Checkout,
            "snap",
        );
        let (run, _) = store.write(5, move |tx| insert(tx, new)).await.unwrap();
        assert_eq!((run.bot.as_str(), run.channel.as_str()), ("qa", "dev"));
        assert_eq!(
            (run.authorization, run.mode, run.workspace),
            (
                Authorization::System,
                RunMode::Setup,
                WorkspaceKind::Checkout
            )
        );
        assert_eq!(run.config_snapshot, "snap");
        assert_eq!((run.root_id.as_str(), run.depth), ("a", 0), "no parent");
        assert_eq!(run.parent_id, None);
        assert_eq!(run.trigger_message, None);
        assert_eq!((run.project, run.workspace_path), (None, None));
        assert_eq!((run.budget_tokens, run.budget), (0, None));
        assert_eq!(run.card, None);
        assert_eq!((run.automation, run.at_commit), (None, None));
        assert_eq!(run.workflow_run, None);
    }

    #[tokio::test]
    async fn a_run_knows_the_card_that_started_it() {
        let (_dir, store) = store().await;
        let ((of_three, newest), _) = store
            .write(5, |tx| {
                let card = |id, card| NewRun {
                    card,
                    ..new_run(id)
                };
                insert(tx, card("a", Some(3)))?;
                insert(tx, card("b", None))?;
                insert(tx, card("c", Some(4)))?;
                let last = insert(tx, card("d", Some(3)))?;
                assert_eq!(last.card, Some(3));
                Ok((of_card(tx.conn(), 3)?, newest_by_card(tx.conn())?))
            })
            .await
            .unwrap();
        let numbers: Vec<i64> = of_three.iter().map(|r| r.number).collect();
        assert_eq!(numbers, [1, 4]);
        let mut newest: Vec<(i64, i64)> = newest.iter().map(|(c, r)| (*c, r.number)).collect();
        newest.sort_unstable();
        assert_eq!(newest, [(3, 4), (4, 3)]);
    }

    #[tokio::test]
    async fn status_changes_follow_the_state_machine() {
        let (_dir, store) = store().await;
        store.write(5, |tx| insert(tx, new_run("a"))).await.unwrap();
        store
            .write(7, |tx| set_status(tx, "a", RunStatus::Running, None, None))
            .await
            .unwrap();
        let (done, _) = store
            .write(8, |tx| {
                set_status(tx, "a", RunStatus::Completed, None, None)
            })
            .await
            .unwrap();
        assert_eq!(done.finished_at_ms, Some(8));

        let err = store
            .write(9, |tx| set_status(tx, "a", RunStatus::Queued, None, None))
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Conflict(_)), "{err}");
    }

    /// Each is a run a crash cut off: how it was started, and its steps, by
    /// whether each had a side effect and finished.
    #[tokio::test]
    async fn an_automated_run_cut_off_at_a_read_goes_on_once() {
        let (_dir, store) = store().await;
        let call = |run_id, side_effect| NewStep {
            kind: StepKind::ToolCall,
            side_effect,
            ..model_turn(run_id)
        };
        for (id, mode, cut_off, goes_on) in [
            ("model", RunMode::Automated, &[(false, false)][..], true),
            ("none", RunMode::Automated, &[], true),
            (
                "read",
                RunMode::Automated,
                &[(true, true), (false, true)],
                true,
            ),
            (
                "wrote",
                RunMode::Automated,
                &[(false, true), (true, true)],
                false,
            ),
            (
                "writing",
                RunMode::Automated,
                &[(true, false), (false, true)],
                false,
            ),
            ("yours", RunMode::Interactive, &[(false, false)], false),
            ("step", RunMode::WorkflowStep, &[(false, false)], true),
            ("step-wrote", RunMode::WorkflowStep, &[(true, true)], false),
        ] {
            let crash = move |tx: &mut Tx<'_>| {
                insert(
                    tx,
                    NewRun {
                        mode,
                        ..new_run(id)
                    },
                )?;
                set_status(tx, id, RunStatus::Running, None, None)?;
                for (side_effect, finished) in cut_off {
                    let n = steps::start(tx, call(id, *side_effect))?;
                    if *finished {
                        steps::finish(tx, id, n, StepStatus::Finished, None)?;
                    }
                }
                let runs = recover_after_crash(tx)?;
                // The next time is for you to look at.
                if runs[0].status == RunStatus::Queued {
                    set_status(tx, id, RunStatus::Running, None, None)?;
                    let again = recover_after_crash(tx)?;
                    assert_eq!(again[0].status, RunStatus::Interrupted, "{id}");
                }
                Ok(runs)
            };
            let (runs, _) = store.write(5, crash).await.unwrap();
            let went_on = runs[0].status == RunStatus::Queued;
            assert_eq!((runs.len(), went_on), (1, goes_on), "{id}");
        }
    }

    #[tokio::test]
    async fn crash_recovery_interrupts_runs_and_marks_steps_unknown() {
        let (_dir, store) = store().await;
        store
            .write(5, |tx| {
                insert(tx, new_run("a"))?;
                set_status(tx, "a", RunStatus::Running, None, None)?;
                let n = steps::start(tx, model_turn("a"))?;
                steps::finish(tx, "a", n, StepStatus::Finished, Some("ok"))?;
                steps::start(tx, model_turn("a"))?;
                insert(tx, new_run("b"))?;
                Ok(())
            })
            .await
            .unwrap();

        let (runs, events) = store.write(10, recover_after_crash).await.unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, RunStatus::Interrupted);
        assert_eq!(events[0].data["unknown_steps"], json!([2]));

        let statuses: Vec<_> = store
            .read(|c| steps::list(c, "a"))
            .await
            .unwrap()
            .into_iter()
            .map(|s| s.status)
            .collect();
        assert_eq!(statuses, [StepStatus::Finished, StepStatus::Unknown]);
        let b = store.read(|c| get(c, "b")).await.unwrap().unwrap();
        assert_eq!(b.status, RunStatus::Queued, "queued runs aren't touched");

        let (resumed, _) = store
            .write(11, |tx| set_status(tx, "a", RunStatus::Queued, None, None))
            .await
            .unwrap();
        assert_eq!(resumed.status, RunStatus::Queued);
    }

    /// A run cut short in a tool, in a project, is unsettled: what its
    /// command moved can't be known (ADR 13). One cut short thinking, or
    /// with no project, isn't.
    #[tokio::test]
    async fn a_run_cut_short_in_a_command_is_unsettled() {
        let (_dir, store) = store().await;
        let tool = |run_id, tool| NewStep {
            kind: StepKind::ToolCall,
            tool: Some(tool),
            ..model_turn(run_id)
        };
        store
            .write(5, move |tx| {
                for (id, project, step) in [
                    ("command", Some("shop"), tool("command", "run_command")),
                    ("writing", Some("shop"), tool("writing", "write_file")),
                    ("thinking", Some("shop"), model_turn("thinking")),
                    ("nowhere", None, tool("nowhere", "run_command")),
                ] {
                    insert(
                        tx,
                        NewRun {
                            project,
                            ..new_run(id)
                        },
                    )?;
                    set_status(tx, id, RunStatus::Running, None, None)?;
                    steps::start(tx, step)?;
                }
                recover_after_crash(tx).map(drop)
            })
            .await
            .unwrap();
        let marks = store.read(crate::run_moves::marks).await.unwrap();
        let ids: Vec<&str> = marks.iter().map(|m| m.run.id.as_str()).collect();
        assert_eq!(
            ids,
            ["command"],
            "not writing, thinking, nor with no project"
        );
    }

    #[tokio::test]
    async fn runs_waiting_for_you_survive_a_crash() {
        let (_dir, store) = store().await;
        store
            .write(5, |tx| {
                for (id, reason) in [
                    ("asks", WaitReason::Permission),
                    ("rate", WaitReason::Provider),
                    ("starts", WaitReason::Start),
                ] {
                    insert(tx, new_run(id))?;
                    set_status(tx, id, RunStatus::Running, None, None)?;
                    set_status(tx, id, RunStatus::Waiting, Some(reason), None)?;
                }
                Ok(())
            })
            .await
            .unwrap();
        let (runs, _) = store.write(10, recover_after_crash).await.unwrap();
        let ids: Vec<&str> = runs.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["rate", "starts"], "only a live wait is cut off");
        let asks = store.read(|c| get(c, "asks")).await.unwrap().unwrap();
        assert_eq!(
            (asks.status, asks.wait_reason),
            (RunStatus::Waiting, Some(WaitReason::Permission))
        );
    }
}
