//! Routines on this Mac (spec §9.1).
//!
//! Whether each is switched on (`routine_state`), what started it
//! (`routine_fires`), the commits the watched refs had when they were
//! last looked at (`watched_refs`), and whether all of them are paused.

use crate::{Result, Tx, counters, named, named_if_any};
use forge_core::routine::{FireOutcome, Switch};
use forge_core::run::RunStatus;
use forge_core::workflow::WorkflowStatus;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use std::collections::BTreeMap;

/// A routine as this Mac keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State {
    pub switch: Switch,
    pub switched_at_ms: Option<i64>,
    /// The moment up to which its schedule was looked at.
    pub looked_until_ms: Option<i64>,
}

/// How this Mac keeps `routine`; one it never switched is `first`
/// (on, or off for a template's: `Routine::first_switch`).
pub fn state(conn: &Connection, routine: &str, first: Switch) -> Result<State> {
    Ok(conn
        .query_row(
            "SELECT switched, switched_at, looked_until FROM routine_state
             WHERE routine = ?1",
            [routine],
            |r| {
                Ok(State {
                    switch: named(r, 0, "switch", Switch::parse)?,
                    switched_at_ms: r.get(1)?,
                    looked_until_ms: r.get(2)?,
                })
            },
        )
        .optional()?
        .unwrap_or(State {
            switch: first,
            ..State::default()
        }))
}

/// Switch a routine on or off on this Mac. What was due while it was
/// off isn't caught up with. One never looked at here stays so: the Mac
/// that becomes the host starts nothing old.
pub fn switch(tx: &mut Tx<'_>, routine: &str, to: Switch) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO routine_state (routine, switched, switched_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(routine) DO UPDATE
             SET switched = excluded.switched, switched_at = excluded.switched_at,
                 looked_until = CASE WHEN looked_until IS NULL THEN NULL
                                     ELSE excluded.switched_at END",
        params![routine, to.as_str(), tx.now_ms()],
    )?;
    tx.event(
        "routine.switched",
        &subject(routine),
        json!({ "routine": routine, "to": to.as_str() }),
    )?;
    Ok(())
}

/// Its schedule was looked at up to `until_ms`. One this Mac never
/// switched keeps `first`: looking switches nothing.
pub fn looked(tx: &mut Tx<'_>, routine: &str, until_ms: i64, first: Switch) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO routine_state (routine, switched, looked_until) VALUES (?1, ?3, ?2)
         ON CONFLICT(routine) DO UPDATE SET looked_until = excluded.looked_until",
        params![routine, until_ms, first.as_str()],
    )?;
    Ok(())
}

/// What an event did to a routine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fire {
    pub routine: String,
    pub event_key: String,
    pub outcome: FireOutcome,
    /// The number of the run it started, and how that is now.
    pub run: Option<(i64, RunStatus)>,
    /// The number of the workflow run it started, and how that is now.
    pub workflow_run: Option<(i64, WorkflowStatus)>,
    pub fired_at_ms: i64,
}

/// What an event started: a bot's run or a workflow run, by id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Started<'a> {
    Run(&'a str),
    WorkflowRun(&'a str),
}

/// Whether the event `key` has already been answered by `routine`.
pub fn has_fired(conn: &Connection, routine: &str, key: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM routine_fires WHERE routine = ?1 AND event_key = ?2)",
        [routine, key],
        |r| r.get(0),
    )?)
}

/// Record what the event `key` did to `routine`. An event does something
/// once: a second record of it is an error, and undoes the transaction that
/// would have started a second run.
pub fn fired(
    tx: &mut Tx<'_>,
    routine: &str,
    key: &str,
    outcome: FireOutcome,
    started: Option<Started<'_>>,
) -> Result<()> {
    let (run_id, workflow_run_id) = match started {
        Some(Started::Run(id)) => (Some(id), None),
        Some(Started::WorkflowRun(id)) => (None, Some(id)),
        None => (None, None),
    };
    tx.conn().execute(
        "INSERT INTO routine_fires
             (routine, event_key, outcome, run_id, workflow_run_id, fired_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            routine,
            key,
            outcome.as_str(),
            run_id,
            workflow_run_id,
            tx.now_ms()
        ],
    )?;
    tx.event(
        "routine.fired",
        &subject(routine),
        json!({
            "routine": routine,
            "event_key": key,
            "outcome": outcome.as_str(),
            "run_id": run_id,
            "workflow_run_id": workflow_run_id,
        }),
    )?;
    Ok(())
}

/// What last happened to a routine, newest first.
pub fn fires(conn: &Connection, routine: &str, limit: u32) -> Result<Vec<Fire>> {
    let mut st = conn.prepare_cached(
        "SELECT f.routine, f.event_key, f.outcome, r.number, r.status, f.fired_at,
                w.number, w.status
         FROM routine_fires f LEFT JOIN runs r ON r.id = f.run_id
              LEFT JOIN workflow_runs w ON w.id = f.workflow_run_id
         WHERE f.routine = ?1 ORDER BY f.id DESC LIMIT ?2",
    )?;
    let rows = st.query_map(params![routine, limit], fire)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn fire(r: &Row<'_>) -> rusqlite::Result<Fire> {
    let run = match named_if_any(r, 4, "run status", RunStatus::parse)? {
        Some(status) => Some((r.get(3)?, status)),
        None => None,
    };
    let workflow_run = match named_if_any(r, 7, "workflow status", WorkflowStatus::parse)? {
        Some(status) => Some((r.get(6)?, status)),
        None => None,
    };
    Ok(Fire {
        routine: r.get(0)?,
        event_key: r.get(1)?,
        outcome: named(r, 2, "fire outcome", FireOutcome::parse)?,
        run,
        workflow_run,
        fired_at_ms: r.get(5)?,
    })
}

/// The tokens used since `since_ms` by the runs a routine started and
/// those they led to, and by the steps of the workflow runs it started.
pub fn tokens_since(conn: &Connection, routine: &str, since_ms: i64) -> Result<u64> {
    let used: i64 = conn.query_row(
        "SELECT COALESCE(SUM(tokens_in + tokens_out), 0) FROM runs
         WHERE (routine = ?1
                OR workflow_run IN (SELECT id FROM workflow_runs WHERE routine = ?1))
           AND created_at >= ?2",
        params![routine, since_ms],
        |r| r.get(0),
    )?;
    Ok(used.unsigned_abs())
}

/// The tokens all of a factory's runs used since `since_ms`.
pub fn all_tokens_since(conn: &Connection, since_ms: i64) -> Result<u64> {
    let used: i64 = conn.query_row(
        "SELECT COALESCE(SUM(tokens_in + tokens_out), 0) FROM runs WHERE created_at >= ?1",
        [since_ms],
        |r| r.get(0),
    )?;
    Ok(used.unsigned_abs())
}

/// The numbers of the runs routines started that haven't ended.
pub fn under_way(conn: &Connection) -> Result<Vec<i64>> {
    let mut st = conn.prepare_cached(
        "SELECT number, status FROM runs WHERE routine IS NOT NULL ORDER BY number",
    )?;
    let runs = st.query_map([], |r| {
        Ok((r.get(0)?, named(r, 1, "run status", RunStatus::parse)?))
    })?;
    let mut numbers = Vec::new();
    for run in runs {
        let (number, status) = run?;
        if !status.is_terminal() {
            numbers.push(number);
        }
    }
    Ok(numbers)
}

/// The numbers of the workflow runs routines started that haven't
/// ended.
pub fn workflows_under_way(conn: &Connection) -> Result<Vec<i64>> {
    let mut st = conn.prepare_cached(
        "SELECT number, status FROM workflow_runs WHERE routine IS NOT NULL ORDER BY number",
    )?;
    let runs = st.query_map([], |r| {
        Ok((
            r.get(0)?,
            named(r, 1, "workflow status", WorkflowStatus::parse)?,
        ))
    })?;
    let mut numbers = Vec::new();
    for run in runs {
        let (number, status) = run?;
        if !status.is_over() {
            numbers.push(number);
        }
    }
    Ok(numbers)
}

/// How many of the runs a routine started last failed, one after the
/// other, since it was switched on. One still going doesn't count yet, and
/// one you cancelled says nothing about it.
pub fn failures_in_a_row(conn: &Connection, routine: &str) -> Result<u32> {
    // When it was switched, whatever it was first.
    let since = state(conn, routine, Switch::On)?
        .switched_at_ms
        .unwrap_or(0);
    let mut st = conn.prepare_cached(
        "SELECT r.status FROM routine_fires f JOIN runs r ON r.id = f.run_id
         WHERE f.routine = ?1 AND f.fired_at >= ?2 AND r.status IN (?3, ?4)
         ORDER BY f.id DESC",
    )?;
    let ended = st.query_map(
        params![
            routine,
            since,
            RunStatus::Failed.as_str(),
            RunStatus::Completed.as_str()
        ],
        |r| r.get::<_, String>(0),
    )?;
    let mut failures = 0;
    for status in ended {
        if status? != RunStatus::Failed.as_str() {
            break;
        }
        failures += 1;
    }
    Ok(failures)
}

/// When you paused every routine; `None` while they run.
pub fn paused_at(conn: &Connection) -> Result<Option<i64>> {
    Ok(conn
        .query_row("SELECT paused_at FROM routines_paused", [], |r| r.get(0))
        .optional()?)
}

/// Pause every routine (spec §9.1, the kill switch).
pub fn pause_all(tx: &mut Tx<'_>) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO routines_paused (id, paused_at) VALUES (1, ?1) ON CONFLICT(id) DO NOTHING",
        [tx.now_ms()],
    )?;
    tx.event("routine.paused_all", "routines", json!({}))?;
    Ok(())
}

/// Let them start again. What was due meanwhile isn't caught up with.
pub fn resume_all(tx: &mut Tx<'_>) -> Result<()> {
    tx.conn().execute("DELETE FROM routines_paused", [])?;
    tx.conn().execute(
        "UPDATE routine_state SET looked_until = ?1 WHERE looked_until IS NOT NULL",
        [tx.now_ms()],
    )?;
    tx.event("routine.resumed_all", "routines", json!({}))?;
    Ok(())
}

/// The row that says a folder was looked at, so one without a commit yet
/// isn't one never seen; git names no ref so.
const LOOKED_AT: &str = "";

/// The commit each of a folder's refs had when they were looked at last;
/// `None` if they never were.
pub fn watched_refs(conn: &Connection, folder: &str) -> Result<Option<BTreeMap<String, String>>> {
    let mut st = conn.prepare_cached("SELECT ref, sha FROM watched_refs WHERE folder = ?1")?;
    let rows = st.query_map([folder], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut refs: BTreeMap<String, String> = rows.collect::<rusqlite::Result<_>>()?;
    Ok(refs.remove(LOOKED_AT).map(|_marker| refs))
}

/// A folder's refs were looked at, and are these.
pub fn refs_looked_at(
    tx: &mut Tx<'_>,
    folder: &str,
    refs: &BTreeMap<String, String>,
) -> Result<()> {
    delete_refs(tx, folder)?;
    let mut st = tx
        .conn()
        .prepare_cached("INSERT INTO watched_refs (folder, ref, sha) VALUES (?1, ?2, ?3)")?;
    st.execute([folder, LOOKED_AT, ""])?;
    for (name, sha) in refs {
        st.execute([folder, name, sha])?;
    }
    Ok(())
}

/// Forget a folder's refs, so the next look at them starts anew: it was
/// just linked, to another repository maybe, or unlinked.
pub fn forget_refs(tx: &mut Tx<'_>, folder: &str) -> Result<()> {
    delete_refs(tx, folder)?;
    count_forgotten(tx)
}

fn delete_refs(tx: &mut Tx<'_>, folder: &str) -> Result<()> {
    tx.conn()
        .execute("DELETE FROM watched_refs WHERE folder = ?1", [folder])?;
    Ok(())
}

/// The counter of the times something seen was forgotten.
const FORGOTTEN: &str = "forgotten";

/// How many times something seen was forgotten, a folder's refs or a
/// repository's pull requests.
///
/// A look that began at another number may have read what's forgotten now:
/// writing down what it saw would bring that back.
pub fn times_forgotten(conn: &Connection) -> Result<i64> {
    counters::last(conn, FORGOTTEN)
}

pub(crate) fn count_forgotten(tx: &mut Tx<'_>) -> Result<()> {
    counters::next(tx, FORGOTTEN).map(drop)
}

/// Forget all that was seen, so the next look starts anew and nothing that
/// happened before it starts a routine: this Mac doesn't run them now.
pub fn forget_seen(tx: &mut Tx<'_>) -> Result<()> {
    tx.conn().execute("DELETE FROM watched_refs", [])?;
    crate::pulls::forget(tx)?;
    tx.conn()
        .execute("UPDATE routine_state SET looked_until = NULL", [])?;
    count_forgotten(tx)
}

fn subject(routine: &str) -> String {
    format!("routine:{routine}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs;
    use crate::testing::{insert_run, store};

    const DAY: i64 = 86_400_000;

    /// `name` started the run `id`, which ended `as_` (or is still queued).
    fn started(tx: &mut Tx<'_>, name: &str, id: &str, ended: Option<RunStatus>) -> Result<()> {
        insert_run(tx, id)?;
        tx.conn()
            .execute("UPDATE runs SET routine = ?2 WHERE id = ?1", [id, name])?;
        fired(tx, name, id, FireOutcome::Started, Some(Started::Run(id)))?;
        if let Some(status) = ended {
            tx.conn().execute(
                "UPDATE runs SET status = ?2 WHERE id = ?1",
                [id, status.as_str()],
            )?;
        }
        Ok(())
    }

    /// A template's routine is off on a Mac that never switched it
    /// (ADR 21), and looking at its schedule doesn't switch it on.
    #[tokio::test]
    async fn one_first_off_stays_off_until_its_switched_on() {
        let (_dir, store) = store().await;
        let retro = |c: &Connection| state(c, "retro", Switch::Off);
        assert_eq!(store.read(retro).await.unwrap().switch, Switch::Off);
        store
            .write(5, |tx| looked(tx, "retro", 5, Switch::Off))
            .await
            .unwrap();
        let looked_at = store.read(retro).await.unwrap();
        assert_eq!(
            (looked_at.switch, looked_at.looked_until_ms),
            (Switch::Off, Some(5))
        );
        let as_on = store.read(|c| state(c, "retro", Switch::On)).await.unwrap();
        assert_eq!(as_on.switch, Switch::Off, "kept, whatever it's read as");
        store
            .write(7, |tx| switch(tx, "retro", Switch::On))
            .await
            .unwrap();
        store
            .write(8, |tx| looked(tx, "retro", 8, Switch::Off))
            .await
            .unwrap();
        assert_eq!(store.read(retro).await.unwrap().switch, Switch::On);
    }

    #[tokio::test]
    async fn a_routine_is_on_until_its_switched() {
        let (_dir, store) = store().await;
        let nightly = |c: &Connection| state(c, "nightly", Switch::On);
        assert_eq!(store.read(nightly).await.unwrap(), State::default());
        store
            .write(5, |tx| looked(tx, "nightly", 5, Switch::On))
            .await
            .unwrap();
        store
            .write(7, |tx| switch(tx, "nightly", Switch::Off))
            .await
            .unwrap();
        let off = State {
            switch: Switch::Off,
            switched_at_ms: Some(7),
            looked_until_ms: Some(7),
        };
        assert_eq!(store.read(nightly).await.unwrap(), off);
        let other = store
            .read(|c| state(c, "review", Switch::On))
            .await
            .unwrap();
        assert_eq!(other.switch, Switch::On);
        // One never looked at here, as on a Mac that isn't the host.
        for at in [8, 9] {
            store
                .write(at, |tx| switch(tx, "review", Switch::Off))
                .await
                .unwrap();
        }
        let review = store
            .read(|c| state(c, "review", Switch::On))
            .await
            .unwrap();
        assert_eq!(review.looked_until_ms, None);
    }

    /// A second record of an event takes back all its transaction did, the
    /// run it would have started too.
    #[tokio::test]
    async fn an_event_starts_a_routine_once() {
        let (_dir, store) = store().await;
        let start = |id: &'static str| {
            move |tx: &mut Tx<'_>| {
                insert_run(tx, id)?;
                fired(
                    tx,
                    "review",
                    "commit:app:abc",
                    FireOutcome::Started,
                    Some(Started::Run(id)),
                )
            }
        };
        store.write(1, start("a")).await.unwrap();
        store
            .write(2, start("b"))
            .await
            .expect_err("the same event");
        assert!(store.read(|c| runs::get(c, "b")).await.unwrap().is_none());
        assert!(
            store
                .read(|c| has_fired(c, "review", "commit:app:abc"))
                .await
                .unwrap()
        );
        for (routine, key) in [("review", "commit:app:def"), ("audit", "commit:app:abc")] {
            let fired = store.read(move |c| has_fired(c, routine, key)).await;
            assert!(!fired.unwrap(), "{routine} {key}");
        }
        let fires = store.read(|c| fires(c, "review", 10)).await.unwrap();
        assert_eq!(fires.len(), 1);
        let a = store.read(|c| runs::get(c, "a")).await.unwrap().unwrap();
        assert_eq!(fires[0].run, Some((a.number, RunStatus::Queued)));
        assert_eq!(fires[0].outcome, FireOutcome::Started);
    }

    #[tokio::test]
    async fn a_days_tokens_are_those_of_the_runs_it_led_to() {
        let (_dir, store) = store().await;
        let used = |routine: Option<&'static str>, id: &'static str, tokens: i64| {
            move |tx: &mut Tx<'_>| {
                insert_run(tx, id)?;
                tx.conn().execute(
                    "UPDATE runs SET routine = ?2, tokens_in = ?3, tokens_out = 1
                     WHERE id = ?1",
                    params![id, routine, tokens],
                )?;
                Ok(())
            }
        };
        store
            .write(DAY - 1, used(Some("review"), "yesterday", 100))
            .await
            .unwrap();
        store
            .write(DAY, used(Some("review"), "first", 10))
            .await
            .unwrap();
        store
            .write(DAY + 1, used(Some("review"), "second", 20))
            .await
            .unwrap();
        store
            .write(DAY + 2, used(Some("audit"), "other", 40))
            .await
            .unwrap();
        store.write(DAY + 3, used(None, "yours", 80)).await.unwrap();
        let today = store
            .read(|c| tokens_since(c, "review", DAY))
            .await
            .unwrap();
        assert_eq!(today, 32);
        let all = store.read(|c| all_tokens_since(c, DAY)).await.unwrap();
        assert_eq!(all, 154, "yours too");
    }

    /// A workflow run a routine started is its fire, and what its
    /// steps use is the routine's, though they're no run of its.
    #[tokio::test]
    async fn a_workflow_run_it_started_is_its_and_so_are_its_steps_tokens() {
        let (_dir, store) = store().await;
        store
            .write(DAY, |tx| {
                let inputs = json!({});
                let new = crate::workflow_runs::NewWorkflowRun {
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
                    authorization: forge_core::authz::Authorization::StandingPolicy,
                    chain: None,
                    budget_tokens: 1000,
                    routine: Some("heal-errors"),
                };
                crate::workflow_runs::insert(tx, new)?;
                let fire = Some(Started::WorkflowRun("w"));
                fired(tx, "heal-errors", "error:app:1", FireOutcome::Started, fire)?;
                for (id, of) in [("step", Some("w")), ("other", None)] {
                    insert_run(tx, id)?;
                    tx.conn().execute(
                        "UPDATE runs SET workflow_run = ?2, tokens_in = 10, tokens_out = 1
                         WHERE id = ?1",
                        params![id, of],
                    )?;
                }
                Ok(())
            })
            .await
            .unwrap();
        let used = store.read(|c| tokens_since(c, "heal-errors", DAY)).await;
        assert_eq!(used.unwrap(), 11);
        let fires = store.read(|c| fires(c, "heal-errors", 1)).await.unwrap();
        assert_eq!(fires[0].workflow_run, Some((1, WorkflowStatus::Running)));
        assert_eq!(fires[0].run, None);
        let started = store.read(|c| crate::workflow_runs::get(c, "w")).await;
        let started = started.unwrap().expect("its run");
        assert_eq!(started.routine.as_deref(), Some("heal-errors"));
        let going = store.read(workflows_under_way).await.unwrap();
        assert_eq!(going, [1]);
        store
            .write(DAY + 1, |tx| {
                crate::workflow_runs::set_status(tx, "w", WorkflowStatus::Cancelled, None)
            })
            .await
            .unwrap();
        assert!(store.read(workflows_under_way).await.unwrap().is_empty());
    }

    /// A status a newer Forge wrote may be one that's under way: it's an
    /// error that says which, not a run that has ended.
    #[tokio::test]
    async fn a_status_this_build_doesnt_know_isnt_taken_for_ended() {
        let (_dir, store) = store().await;
        store
            .write(DAY, |tx| {
                started(tx, "nightly", "a", None)?;
                tx.conn()
                    .execute("UPDATE runs SET status = 'resting' WHERE id = 'a'", [])?;
                Ok(())
            })
            .await
            .unwrap();
        let err = store.read(under_way).await.unwrap_err();
        assert!(
            err.to_string().contains("unknown run status `resting`"),
            "{err}"
        );

        let (_dir, store) = crate::testing::store().await;
        store
            .write(DAY, |tx| {
                let inputs = json!({});
                let new = crate::workflow_runs::NewWorkflowRun {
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
                    authorization: forge_core::authz::Authorization::StandingPolicy,
                    chain: None,
                    budget_tokens: 1000,
                    routine: Some("heal-errors"),
                };
                crate::workflow_runs::insert(tx, new)?;
                tx.conn()
                    .execute("UPDATE workflow_runs SET status = 'resting'", [])?;
                Ok(())
            })
            .await
            .unwrap();
        let err = store.read(workflows_under_way).await.unwrap_err();
        let said = err.to_string();
        assert!(said.contains("unknown workflow status `resting`"), "{said}");
    }

    /// What the breaker counts: failures after the last run that worked,
    /// since you switched it on.
    #[tokio::test]
    async fn failures_count_from_the_last_run_that_worked() {
        use RunStatus::{Cancelled, Completed, Failed};
        let (_dir, store) = store().await;
        let count = |c: &Connection| failures_in_a_row(c, "nightly");
        let mut now = 10;
        for (id, ended, expected) in [
            ("a", Some(Failed), 1),
            ("b", Some(Completed), 0),
            ("c", Some(Failed), 1),
            ("d", Some(Cancelled), 1),
            ("e", None, 1),
            ("f", Some(Failed), 2),
        ] {
            now += 1;
            store
                .write(now, move |tx| started(tx, "nightly", id, ended))
                .await
                .unwrap();
            assert_eq!(store.read(count).await.unwrap(), expected, "after {id}");
        }
        assert_eq!(store.read(under_way).await.unwrap(), [5], "e hasn't ended");
        store
            .write(now + 1, |tx| switch(tx, "nightly", Switch::On))
            .await
            .unwrap();
        assert_eq!(store.read(count).await.unwrap(), 0, "you switched it on");
    }

    #[tokio::test]
    async fn all_are_paused_until_you_resume_them() {
        let (_dir, store) = store().await;
        assert_eq!(store.read(paused_at).await.unwrap(), None);
        store.write(3, pause_all).await.unwrap();
        store.write(4, pause_all).await.unwrap();
        assert_eq!(store.read(paused_at).await.unwrap(), Some(3));
        store
            .write(4, |tx| looked(tx, "nightly", 2, Switch::On))
            .await
            .unwrap();
        store.write(5, resume_all).await.unwrap();
        assert_eq!(store.read(paused_at).await.unwrap(), None);
        let nightly = store
            .read(|c| state(c, "nightly", Switch::On))
            .await
            .unwrap();
        assert_eq!(nightly.looked_until_ms, Some(5), "nothing to catch up with");
    }

    #[tokio::test]
    async fn a_projects_refs_are_the_ones_last_seen() {
        let (_dir, store) = store().await;
        let refs = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            let owned = pairs.iter().map(|(n, s)| ((*n).into(), (*s).into()));
            owned.collect()
        };
        let (first, then) = (
            refs(&[("main", "abc"), ("gone", "def")]),
            refs(&[("main", "123")]),
        );
        let (a, b) = (first.clone(), then.clone());
        store
            .write(1, move |tx| refs_looked_at(tx, "app", &a))
            .await
            .unwrap();
        store
            .write(1, move |tx| refs_looked_at(tx, "web", &BTreeMap::new()))
            .await
            .unwrap();
        let app = |c: &Connection| watched_refs(c, "app");
        assert_eq!(store.read(app).await.unwrap(), Some(first));
        let web = store.read(|c| watched_refs(c, "web")).await.unwrap();
        assert_eq!(web, Some(BTreeMap::new()), "seen, with no commit yet");
        let never = store.read(|c| watched_refs(c, "api")).await.unwrap();
        assert_eq!(never, None);
        store
            .write(2, move |tx| refs_looked_at(tx, "app", &b))
            .await
            .unwrap();
        assert_eq!(store.read(app).await.unwrap(), Some(then));
        store
            .write(3, |tx| looked(tx, "nightly", 3, Switch::On))
            .await
            .unwrap();
        store.write(4, forget_seen).await.unwrap();
        assert_eq!(store.read(app).await.unwrap(), None);
        let nightly = store
            .read(|c| state(c, "nightly", Switch::On))
            .await
            .unwrap();
        assert_eq!(nightly.looked_until_ms, None);
    }
}
