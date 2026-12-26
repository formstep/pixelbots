//! Bots waiting for their setup (ADR 23).
//!
//! A bot added through Forge on this Mac whose `bot.toml` has `[setup]`
//! waits until you start its setup. Started, it's open across the runs of
//! its interview until the bot says it's done, or you put it off, which
//! makes it wait again. Each run of it is marked as part of one for good
//! ([`runs::of_setup`]). Nothing here starts a run.

use crate::{Result, Tx, runs};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Added, its setup not started, or put off.
    Waiting,
    /// Its setup is open: it interviews you.
    Started,
    /// It said its setup is done.
    Done,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Started => "started",
            Self::Done => "done",
        }
    }

    fn parse(s: &str) -> rusqlite::Result<Self> {
        Ok(match s {
            "waiting" => Self::Waiting,
            "started" => Self::Started,
            "done" => Self::Done,
            other => {
                return Err(rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    format!("a setup's state `{other}`").into(),
                ));
            }
        })
    }
}

/// A bot's setup as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    pub bot: String,
    pub state: State,
    /// The run that set it up last, if one started.
    pub run_id: Option<String>,
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Setup> {
    Ok(Setup {
        bot: r.get(0)?,
        state: State::parse(&r.get::<_, String>(1)?)?,
        run_id: r.get(2)?,
    })
}

/// `bot` was added with a setup: it waits for you to start it. One under
/// way goes on, and nothing is said of it.
pub fn wait_for(tx: &mut Tx<'_>, bot: &str) -> Result<()> {
    let at = tx.now_ms();
    let waits = tx.conn().execute(
        "INSERT INTO setups (bot, state, run_id, added_at, updated_at)
         VALUES (?1, 'waiting', NULL, ?2, ?2)
         ON CONFLICT(bot) DO UPDATE SET state = 'waiting', updated_at = ?2
         WHERE setups.state != 'started'",
        params![bot, at],
    )?;
    if waits == 1 {
        tx.event("setup.waiting", bot, json!({ "bot": bot }))?;
    }
    Ok(())
}

/// `run` sets `bot` up; a bot set up before, or never waiting, gets a row.
pub fn started(tx: &mut Tx<'_>, bot: &str, run_id: &str) -> Result<()> {
    let at = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO setups (bot, state, run_id, added_at, updated_at)
         VALUES (?1, 'started', ?2, ?3, ?3)
         ON CONFLICT(bot) DO UPDATE SET state = 'started', run_id = ?2, updated_at = ?3",
        params![bot, run_id, at],
    )?;
    runs::joins_setup(tx, run_id)?;
    tx.event(
        "setup.started",
        bot,
        json!({ "bot": bot, "run_id": run_id }),
    )?;
    Ok(())
}

/// The open setup's latest run is `run_id`, one your answer in `bot`'s
/// chat started; nothing changes unless `bot`'s setup is open.
pub fn told(tx: &mut Tx<'_>, bot: &str, run_id: &str) -> Result<bool> {
    let at = tx.now_ms();
    let n = tx.conn().execute(
        "UPDATE setups SET run_id = ?2, updated_at = ?3 WHERE bot = ?1 AND state = 'started'",
        params![bot, run_id, at],
    )?;
    if n == 1 {
        runs::joins_setup(tx, run_id)?;
    }
    Ok(n == 1)
}

/// The run `run_id` says `bot`'s open setup is done, which makes it part of
/// it, also if it's from before. False, and nothing changes, if it wasn't
/// open.
pub fn finished(tx: &mut Tx<'_>, bot: &str, run_id: &str) -> Result<bool> {
    let closed = close(tx, bot, State::Done)?;
    if closed {
        runs::joins_setup(tx, run_id)?;
    }
    Ok(closed)
}

/// `bot`'s open setup waits until you start it again. False if it wasn't
/// open.
pub fn put_off(tx: &mut Tx<'_>, bot: &str) -> Result<bool> {
    close(tx, bot, State::Waiting)
}

/// `bot`'s open setup is over, and `state` now.
fn close(tx: &mut Tx<'_>, bot: &str, state: State) -> Result<bool> {
    let at = tx.now_ms();
    let n = tx.conn().execute(
        "UPDATE setups SET state = ?2, updated_at = ?3 WHERE bot = ?1 AND state = 'started'",
        params![bot, state.as_str(), at],
    )?;
    if n == 1 {
        tx.event(
            "setup.closed",
            bot,
            json!({ "bot": bot, "state": state.as_str() }),
        )?;
    }
    Ok(n == 1)
}

/// Every setup, in the order the bots were added.
pub fn all(conn: &Connection) -> Result<Vec<Setup>> {
    let mut stmt = conn.prepare("SELECT bot, state, run_id FROM setups ORDER BY added_at, bot")?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The open setup, if one is: one at a time.
pub fn open(conn: &Connection) -> Result<Option<Setup>> {
    Ok(conn
        .query_row(
            "SELECT bot, state, run_id FROM setups WHERE state = 'started' LIMIT 1",
            [],
            from_row,
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};

    #[tokio::test]
    async fn a_setup_stays_open_until_done_or_put_off() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                wait_for(tx, "qa")?;
                wait_for(tx, "ops")?;
                let waiting = all(tx.conn())?;
                let bots: Vec<&str> = waiting.iter().map(|s| s.bot.as_str()).collect();
                assert_eq!(bots, ["ops", "qa"]);
                assert_eq!(open(tx.conn())?, None);

                insert_run(tx, "r1")?;
                started(tx, "qa", "r1")?;
                assert_eq!(open(tx.conn())?.map(|s| s.bot), Some("qa".into()));
                // Your answer's run carries it on; another bot's changes
                // nothing.
                insert_run(tx, "r2")?;
                assert!(told(tx, "qa", "r2")?);
                assert!(!told(tx, "ops", "r2")?);
                assert_eq!(open(tx.conn())?.and_then(|s| s.run_id), Some("r2".into()));
                // Added again while open, it stays open.
                wait_for(tx, "qa")?;
                assert_eq!(open(tx.conn())?.map(|s| s.bot), Some("qa".into()));

                // Put off, it waits; closing again changes nothing.
                assert!(put_off(tx, "qa")?);
                assert!(!finished(tx, "qa", "r2")?);
                assert_eq!(open(tx.conn())?, None);
                insert_run(tx, "r3")?;
                started(tx, "qa", "r3")?;
                assert!(finished(tx, "qa", "r3")?);
                assert!(!told(tx, "qa", "r3")?, "a done setup isn't told");
                let left: Vec<(String, State)> = all(tx.conn())?
                    .into_iter()
                    .map(|s| (s.bot, s.state))
                    .collect();
                assert_eq!(
                    left,
                    [
                        ("ops".to_string(), State::Waiting),
                        ("qa".to_string(), State::Done)
                    ]
                );
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn each_run_of_a_setup_stays_part_of_it() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                for run in ["before", "first", "answer", "last", "after"] {
                    insert_run(tx, run)?;
                }
                started(tx, "qa", "first")?;
                assert!(told(tx, "qa", "answer")?);
                assert!(told(tx, "qa", "last")?);
                // One from before it may say it's done.
                assert!(finished(tx, "qa", "before")?);
                // Not one your message started once it was over.
                assert!(!told(tx, "qa", "after")?);
                assert!(!finished(tx, "qa", "after")?);
                let mut part = Vec::new();
                for run in ["before", "first", "answer", "last", "after", "gone"] {
                    part.push(runs::of_setup(tx.conn(), run)?);
                }
                assert_eq!(part, [true, true, true, true, false, true]);
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_setup_under_way_isnt_said_to_wait() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                wait_for(tx, "qa")?;
                insert_run(tx, "r1")?;
                started(tx, "qa", "r1")?;
                // Added again while open: it goes on, and the log says so.
                wait_for(tx, "qa")?;
                let said: Vec<String> = crate::events::about(tx.conn(), "qa", 10)?
                    .into_iter()
                    .map(|e| e.kind)
                    .collect();
                assert_eq!(said, ["setup.waiting", "setup.started"]);
                // Done, and added again, it waits again.
                assert!(finished(tx, "qa", "r1")?);
                wait_for(tx, "qa")?;
                let last = crate::events::about(tx.conn(), "qa", 1)?;
                assert_eq!(last[0].kind, "setup.waiting");
                Ok(())
            })
            .await
            .unwrap();
    }
}
