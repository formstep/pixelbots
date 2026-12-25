//! The run journal (spec §7.4).
//!
//! A step is written as `started` before it happens and `finished` after. A
//! step still `started` after an unclean stop becomes `unknown` and is never
//! retried automatically if it had effects.

use crate::{Result, StoreError, Tx, named};
use forge_core::run::{StepKind, StepStatus};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub run_id: String,
    pub n: i64,
    pub kind: StepKind,
    /// The tool a `tool_call` step ran, and its arguments as JSON.
    pub tool: Option<String>,
    pub args: Option<String>,
    pub status: StepStatus,
    pub side_effect: bool,
    pub idempotency_key: Option<String>,
    pub summary: Option<String>,
    /// What came of it. A tool call's is the message that gave the model its
    /// result, read from the run's conversation: it's stored only there.
    pub output: Option<String>,
    pub started_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    /// The secrets its command was given, by name (spec §16.2).
    pub secrets: Vec<String>,
}

/// What a step is, recorded before it runs.
#[derive(Debug, Clone, Copy)]
pub struct NewStep<'a> {
    pub run_id: &'a str,
    pub kind: StepKind,
    pub tool: Option<&'a str>,
    pub args: Option<&'a str>,
    pub side_effect: bool,
    pub idempotency_key: Option<&'a str>,
    pub summary: Option<&'a str>,
}

const COLUMNS: &str = "run_id, n, kind, status, side_effect, idempotency_key, summary, \
    COALESCE(output, (SELECT m.content FROM run_messages m \
        WHERE m.run_id = run_steps.run_id AND m.seq = run_steps.result)), \
    started_at, finished_at, tool, args, secrets";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Step> {
    Ok(Step {
        run_id: r.get(0)?,
        n: r.get(1)?,
        kind: named(r, 2, "step kind", StepKind::parse)?,
        status: named(r, 3, "step status", StepStatus::parse)?,
        side_effect: r.get(4)?,
        idempotency_key: r.get(5)?,
        summary: r.get(6)?,
        output: r.get(7)?,
        started_at_ms: r.get(8)?,
        finished_at_ms: r.get(9)?,
        tool: r.get(10)?,
        args: r.get(11)?,
        secrets: secrets(r.get(12)?)?,
    })
}

/// The names a step's secrets column lists; none when it's empty.
fn secrets(listed: Option<String>) -> rusqlite::Result<Vec<String>> {
    listed.map_or_else(
        || Ok(Vec::new()),
        |text| {
            serde_json::from_str(&text)
                .map_err(|e| crate::unknown("secrets list", &format!("{text}: {e}")))
        },
    )
}

/// Journal a step as started; returns its number within the run.
pub fn start(tx: &mut Tx<'_>, step: NewStep<'_>) -> Result<i64> {
    let n: i64 = tx.conn().query_row(
        "SELECT COALESCE(MAX(n), 0) + 1 FROM run_steps WHERE run_id = ?1",
        [step.run_id],
        |r| r.get(0),
    )?;
    tx.conn().execute(
        "INSERT INTO run_steps
             (run_id, n, kind, status, side_effect, idempotency_key, summary, started_at, tool, args)
         VALUES (?1, ?2, ?3, 'started', ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            step.run_id,
            n,
            step.kind.as_str(),
            step.side_effect,
            step.idempotency_key,
            step.summary,
            tx.now_ms(),
            step.tool,
            step.args
        ],
    )?;
    Ok(n)
}

/// Record the secrets a started step's command is given, by name, and that
/// each was used now (spec §16.2): before the command runs, so the journal
/// has them even if forged stops while it does.
pub fn gave_secrets(tx: &mut Tx<'_>, run_id: &str, n: i64, names: &[String]) -> Result<()> {
    let now = tx.now_ms();
    let listed = serde_json::to_string(names)
        .map_err(|e| StoreError::Corrupt(format!("secret names that can't be stored: {e}")))?;
    let changed = tx.conn().execute(
        "UPDATE run_steps SET secrets = ?3 WHERE run_id = ?1 AND n = ?2 AND status = 'started'",
        params![run_id, n, listed],
    )?;
    if changed == 0 {
        return Err(StoreError::Conflict(format!(
            "step {n} of run {run_id} isn't in progress"
        )));
    }
    for name in names {
        tx.conn().execute(
            "INSERT INTO secrets_used (name, last_used_at) VALUES (?1, ?2)
             ON CONFLICT(name) DO UPDATE SET last_used_at = excluded.last_used_at",
            params![name, now],
        )?;
    }
    Ok(())
}

/// When each secret was last given to a command, by name.
pub fn secrets_last_used(conn: &Connection) -> Result<std::collections::BTreeMap<String, i64>> {
    let mut st = conn.prepare_cached("SELECT name, last_used_at FROM secrets_used")?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Record how a started step ended, and in `output` what there is to say of
/// it. A tool call that has its result is [`answered`].
pub fn finish(
    tx: &mut Tx<'_>,
    run_id: &str,
    n: i64,
    status: StepStatus,
    output: Option<&str>,
) -> Result<()> {
    end(tx, run_id, n, status, (output, None))
}

/// Record how a started tool call ended, its result being message `result`
/// of the run's conversation.
pub fn answered(
    tx: &mut Tx<'_>,
    run_id: &str,
    n: i64,
    status: StepStatus,
    result: i64,
) -> Result<()> {
    end(tx, run_id, n, status, (None, Some(result)))
}

fn end(
    tx: &mut Tx<'_>,
    run_id: &str,
    n: i64,
    status: StepStatus,
    (output, result): (Option<&str>, Option<i64>),
) -> Result<()> {
    let changed = tx.conn().execute(
        "UPDATE run_steps SET status = ?3, output = ?4, result = ?5, finished_at = ?6
         WHERE run_id = ?1 AND n = ?2 AND status = 'started'",
        params![run_id, n, status.as_str(), output, result, tx.now_ms()],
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
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM run_steps WHERE run_id = ?1 ORDER BY n"
    ))?;
    let rows = st.query_map([run_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Step `n` of a run, if there is one.
pub fn get(conn: &Connection, run_id: &str, n: i64) -> Result<Option<Step>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM run_steps WHERE run_id = ?1 AND n = ?2"),
            params![run_id, n],
            from_row,
        )
        .optional()?)
}

/// The step journaled with this idempotency key, if any.
pub fn by_key(conn: &Connection, run_id: &str, key: &str) -> Result<Option<Step>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM run_steps WHERE run_id = ?1 AND idempotency_key = ?2
         ORDER BY n DESC LIMIT 1"
    ))?;
    Ok(st.query_row([run_id, key], from_row).optional()?)
}

/// How many steps of a kind the run has taken.
pub fn count(conn: &Connection, run_id: &str, kind: StepKind) -> Result<u32> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM run_steps WHERE run_id = ?1 AND kind = ?2",
        params![run_id, kind.as_str()],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};

    #[tokio::test]
    async fn a_step_keeps_the_names_of_the_secrets_its_command_was_given() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(5, |tx| {
                insert_run(tx, "r1")?;
                let n = start(
                    tx,
                    NewStep {
                        run_id: "r1",
                        kind: StepKind::ToolCall,
                        tool: Some("run_command"),
                        args: Some("{}"),
                        side_effect: true,
                        idempotency_key: Some("k"),
                        summary: Some("npm test"),
                    },
                )?;
                gave_secrets(
                    tx,
                    "r1",
                    n,
                    &["STRIPE_TEST_KEY".into(), "DATABASE_URL".into()],
                )?;
                Ok(n)
            })
            .await
            .unwrap();
        let step = store.read(move |c| get(c, "r1", n)).await.unwrap().unwrap();
        assert_eq!(step.secrets, ["STRIPE_TEST_KEY", "DATABASE_URL"]);
        let used = store.read(secrets_last_used).await.unwrap();
        assert_eq!(used.get("STRIPE_TEST_KEY"), Some(&5));
        store
            .write(9, move |tx| {
                finish(tx, "r1", n, StepStatus::Finished, Some("ok"))?;
                // Only a step in progress is given anything.
                assert!(gave_secrets(tx, "r1", n, &["DATABASE_URL".into()]).is_err());
                Ok(())
            })
            .await
            .unwrap();
        let used = store.read(secrets_last_used).await.unwrap();
        assert_eq!(used.get("DATABASE_URL"), Some(&5));
    }

    #[tokio::test]
    async fn a_calls_result_is_stored_once_and_read_with_its_step() {
        use crate::run_messages::{self, NewRunMessage};
        use forge_core::run::MessageRole;
        let (_dir, store) = store().await;
        let call = NewStep {
            run_id: "r1",
            kind: StepKind::ToolCall,
            tool: Some("read_file"),
            args: Some("{}"),
            side_effect: false,
            idempotency_key: Some("r1/1/0"),
            summary: None,
        };
        store
            .write(5, move |tx| {
                insert_run(tx, "r1")?;
                let n = start(tx, call)?;
                let result = NewRunMessage {
                    role: MessageRole::Tool,
                    content: "the file's text",
                    tool_calls: None,
                    tool_call_id: Some("c1"),
                };
                let seq = run_messages::append(tx, "r1", result)?;
                answered(tx, "r1", n, StepStatus::Finished, seq)
            })
            .await
            .unwrap();
        let read = |c: &Connection| {
            let own = "SELECT output FROM run_steps WHERE run_id = 'r1'";
            let own: Option<String> = c.query_row(own, [], |r| r.get(0))?;
            Ok((own, by_key(c, "r1", "r1/1/0")?))
        };
        let (own, step) = store.read(read).await.unwrap();
        assert_eq!(own, None, "the step has no copy");
        assert_eq!(step.unwrap().output.as_deref(), Some("the file's text"));
    }
}
