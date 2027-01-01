//! Runs and their life cycle (spec §7.2). Every status change is checked
//! against [`RunStatus::can_transition_to`] and appends `run.<status>`.

use crate::{Result, StoreError, Tx, counters, json_if_any, named, named_if_any};
use forge_core::authz::Authorization;
use forge_core::budget::RunBudget;
use forge_core::caller::Caller;
use forge_core::chat::Place;
use forge_core::run::{RunMode, RunStatus, WaitReason, WorkspaceKind};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;

pub mod at_limit;
mod lately;
mod of_bot;
mod recovery;
mod roll_calls;
mod started_by;

pub use lately::{ended_since, failed_since, last_end_of};
pub(crate) use of_bot::only_answering;
pub use of_bot::{going_of, last_ended_of};
pub use recovery::{CUT_OFF, recover_after_crash};
pub use roll_calls::roll_call;
pub(crate) use roll_calls::unasked;
pub use started_by::StartedBy;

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
    /// The project it's for, whether or not it works in that one's folder.
    pub project: String,
    /// The folder the run works in, fixed when it is created.
    pub workspace_path: Option<String>,
    /// The budgets in force (spec §7.3); `None` for runs from before
    /// budgets were kept.
    pub budget: Option<RunBudget>,
    /// Time spent running so far; waiting for you doesn't count.
    pub running_ms: i64,
    /// The card it works on: the one whose Ready started it (spec §10.1).
    pub card: Option<i64>,
    /// The routine that started it, or the run that led to it.
    pub routine: Option<String>,
    /// The commit its snapshot is of; none for the project's newest when
    /// it starts (spec §7.1).
    pub at_commit: Option<String>,
    /// The workflow run it's a step of, or the run that led to it is.
    pub workflow_run: Option<String>,
}

impl Run {
    /// Whether nobody at the keyboard started it, or the run it answers:
    /// a routine did, or a workflow run. Such a run is held to what
    /// the team's files let automated runs do, not to what you let yours
    /// do on this Mac (spec §9.1).
    pub fn unattended(&self) -> bool {
        self.routine.is_some() || self.workflow_run.is_some()
    }

    /// Whether it's the lead's optional report ([`StartedBy::Report`]): a
    /// roll call that no message of yours called and no run led to.
    pub fn is_report(&self) -> bool {
        self.unasked() && self.parent_id.is_none()
    }

    /// Whether it's the lead's that passes on what another run found out
    /// ([`StartedBy::Findings`]), its parent.
    pub fn passes_findings_on(&self) -> bool {
        self.unasked() && self.parent_id.is_some()
    }

    /// Whether it's a roll call that no message of yours called: one of the
    /// two above.
    pub fn unasked(&self) -> bool {
        self.mode == RunMode::RollCall && self.trigger_message.is_none()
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
    pub started_by: StartedBy<'a>,
    pub config_snapshot: &'a str,
    pub budget_tokens: i64,
    pub project: &'a str,
    pub workspace_path: Option<&'a str>,
    /// The budgets it starts with.
    pub budget: Option<&'a RunBudget>,
}

const COLUMNS: &str = "id, number, bot, channel, status, wait_reason, authorization, mode, \
    workspace, root_id, parent_id, depth, tainted, trigger_message, config_snapshot, \
    budget_tokens, tokens_in, tokens_out, error, created_at, updated_at, finished_at, \
    project, workspace_path, tokens_cached, budget, running_ms, card, taint_sources, \
    routine, at_commit, workflow_run";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Run> {
    Ok(Run {
        id: r.get(0)?,
        number: r.get(1)?,
        bot: r.get(2)?,
        channel: r.get(3)?,
        status: named(r, 4, "run status", RunStatus::parse)?,
        wait_reason: named_if_any(r, 5, "wait reason", WaitReason::parse)?,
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
        routine: r.get(29)?,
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
        "routine": run.routine,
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
    crate::projects::must_exist(tx.conn(), new.project)?;
    crate::deleted_bots::must_stay(tx.conn(), new.bot)?;
    let number = counters::next(tx, "run")?;
    let by = new.started_by;
    let chain = by.chain(new.id);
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
            chain.root,
            chain.parent,
            chain.depth,
            by.message(),
            new.config_snapshot,
            new.budget_tokens,
            tx.now_ms(),
            new.project,
            new.workspace_path,
            new.budget.map(budget_json).transpose()?,
            by.card(),
            by.routine(),
            by.commit(),
            by.workflow_run(),
        ],
    )?;
    if let StartedBy::Card { number, .. } | StartedBy::Backlog { number, .. } = by {
        crate::reports::work_started(tx, number)?;
    }
    // Another bot's work there: the card's own closes the ask as it starts,
    // which your words may answer first (`cards::started`).
    if by.card().is_none()
        && let Some(card) = Place::card_of(new.channel)
    {
        crate::approvals::close_done(tx, card)?;
    }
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

/// The runs numbered above `after` that card `card` started or that were
/// asked on it, whichever bot's, oldest first.
pub fn on_card_after(conn: &Connection, card: i64, after: i64) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs WHERE number > ?1 AND (card = ?2 OR channel = ?3)
         ORDER BY number"
    ))?;
    let place = Place::Card(card).to_string();
    let rows = st.query_map(params![after, card, place], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The runs that worked in the folder `path` or were to, whatever for,
/// oldest first.
pub fn in_folder(conn: &Connection, path: &str) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM runs WHERE workspace_path = ?1 ORDER BY number"
    ))?;
    let rows = st.query_map([path], from_row)?;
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

/// The runs that haven't ended, and so may still work in their project,
/// oldest first.
pub fn unfinished(conn: &Connection) -> Result<Vec<Run>> {
    let going = RunStatus::ALL.iter().copied().filter(|s| !s.is_terminal());
    with_status(conn, &going.collect::<Vec<_>>())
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
    change_status(tx, id, (to, wait_reason, error), Caller::Mac)
}

/// Cancel a run, as you did where `by` says.
pub fn cancel(tx: &mut Tx<'_>, id: &str, by: Caller) -> Result<Run> {
    change_status(tx, id, (RunStatus::Cancelled, None, None), by)
}

/// [`cancel`], saying `why` it was.
pub fn cancel_because(tx: &mut Tx<'_>, id: &str, why: &str, by: Caller) -> Result<Run> {
    change_status(tx, id, (RunStatus::Cancelled, None, Some(why)), by)
}

fn change_status(
    tx: &mut Tx<'_>,
    id: &str,
    (to, wait_reason, error): (RunStatus, Option<WaitReason>, Option<&str>),
    by: Caller,
) -> Result<Run> {
    let run = must_get(tx.conn(), id)?;
    // Every claim, including a live session going on after an answer,
    // uses the same durable gate in this transaction.
    if to == RunStatus::Running && !crate::pause::may_start(tx.conn(), &run.project)? {
        return Err(StoreError::Paused);
    }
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
    let mut data = event_data(&run);
    crate::events::say_via(&mut data, by.phone());
    tx.event(&format!("run.{to}"), &subject(&run), data)?;
    if to.is_terminal() {
        crate::approvals::expire_for_run(tx, id)?;
        crate::notes::run_ended(tx, id, run.number, to == RunStatus::Completed)?;
        crate::reports::changes::run(tx, &run)?;
    }
    // A step's end isn't its workflow's.
    if to == RunStatus::Completed && run.mode != RunMode::WorkflowStep {
        crate::cards::finished::run_ended(tx, &run)?;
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

/// The run works in its card's copy of the repository, at `path`: found as
/// it starts, once git can be asked whether there is one (spec §7.1).
pub fn works_in_copy(tx: &mut Tx<'_>, id: &str, path: &str) -> Result<Run> {
    tx.conn().execute(
        "UPDATE runs SET workspace = ?2, workspace_path = ?3 WHERE id = ?1",
        params![id, WorkspaceKind::Branch.as_str(), path],
    )?;
    must_get(tx.conn(), id)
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::steps::NewStep;
    use crate::testing::store;
    use forge_core::run::StepKind;

    pub(crate) fn new_run(id: &str) -> NewRun<'_> {
        NewRun {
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

    pub(super) fn model_turn(run_id: &str) -> NewStep<'_> {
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
                taint(tx, "read", "shell output in the lead's chat")?;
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
                taint(tx, "a", "shell output in the lead's chat")?;
                taint(tx, "a", "shell output in the lead's chat")?;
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
                "shell output in the lead's chat",
                "a note left after reading untrusted content",
                "source 0"
            ]
        );
        let announced: Vec<&str> = events
            .iter()
            .filter(|e| e.kind == "run.tainted")
            .map(|e| e.data["source"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(announced, ["shell output in the lead's chat"]);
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

    #[tokio::test]
    async fn a_run_knows_the_card_that_started_it() {
        let (_dir, store) = store().await;
        let ((of_three, newest), _) = store
            .write(5, |tx| {
                let card = |id, number| NewRun {
                    started_by: StartedBy::Card {
                        number,
                        message: None,
                        by: None,
                    },
                    ..new_run(id)
                };
                insert(tx, card("a", 3))?;
                insert(tx, new_run("b"))?;
                insert(tx, card("c", 4))?;
                let last = insert(tx, card("d", 3))?;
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
}
