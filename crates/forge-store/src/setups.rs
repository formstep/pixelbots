//! Bots waiting for their setup (ADR 23).
//!
//! A bot added through Forge on this Mac whose `bot.toml` has `[setup]` waits until you start its setup run;
//! it's done once that run finishes, and waiting again if it ends any
//! other way. Nothing here starts a run.

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Added, its setup not started (or not finished).
    Waiting,
    /// Its setup run is under way.
    Started,
    /// Its setup run finished.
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
/// way goes on.
pub fn wait_for(tx: &mut Tx<'_>, bot: &str) -> Result<()> {
    let at = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO setups (bot, state, run_id, added_at, updated_at)
         VALUES (?1, 'waiting', NULL, ?2, ?2)
         ON CONFLICT(bot) DO UPDATE SET state = 'waiting', updated_at = ?2
         WHERE setups.state != 'started'",
        params![bot, at],
    )?;
    tx.event("setup.waiting", bot, json!({ "bot": bot }))?;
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
    tx.event(
        "setup.started",
        bot,
        json!({ "bot": bot, "run_id": run_id }),
    )?;
    Ok(())
}

/// The setup run `run_id` ended: its bot is done if it `finished`, else
/// waiting again. The setup it was, if it was one still under way.
pub fn ended(tx: &mut Tx<'_>, run_id: &str, finished: bool) -> Result<Option<Setup>> {
    let state = if finished {
        State::Done
    } else {
        State::Waiting
    };
    let at = tx.now_ms();
    let bot: Option<String> = tx
        .conn()
        .query_row(
            "UPDATE setups SET state = ?1, updated_at = ?2
             WHERE run_id = ?3 AND state = 'started' RETURNING bot",
            params![state.as_str(), at, run_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(bot) = bot else {
        return Ok(None);
    };
    tx.event(
        "setup.ended",
        &bot,
        json!({ "bot": bot, "run_id": run_id, "state": state.as_str() }),
    )?;
    Ok(Some(Setup {
        bot,
        state,
        run_id: Some(run_id.into()),
    }))
}

/// Every setup, in the order the bots were added.
pub fn all(conn: &Connection) -> Result<Vec<Setup>> {
    let mut stmt = conn.prepare("SELECT bot, state, run_id FROM setups ORDER BY added_at, bot")?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The setup under way, if one is.
pub fn under_way(conn: &Connection) -> Result<Option<Setup>> {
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
    async fn a_setup_is_done_once_its_run_finishes_and_waits_again_otherwise() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                wait_for(tx, "qa")?;
                wait_for(tx, "ops")?;
                let waiting = all(tx.conn())?;
                assert_eq!(
                    waiting.iter().map(|s| s.bot.as_str()).collect::<Vec<_>>(),
                    ["ops", "qa"]
                );
                assert_eq!(under_way(tx.conn())?, None);

                insert_run(tx, "r1")?;
                started(tx, "qa", "r1")?;
                assert_eq!(under_way(tx.conn())?.map(|s| s.bot), Some("qa".into()));
                // Another run's end changes nothing.
                assert_eq!(ended(tx, "other", true)?, None);
                let back = ended(tx, "r1", false)?.expect("qa's");
                assert_eq!((back.bot.as_str(), back.state), ("qa", State::Waiting));
                // Once ended, ending again changes nothing.
                assert_eq!(ended(tx, "r1", true)?, None);

                insert_run(tx, "r2")?;
                started(tx, "qa", "r2")?;
                let done = ended(tx, "r2", true)?.expect("qa's");
                assert_eq!(done.state, State::Done);
                // A bot never waiting can be set up too.
                insert_run(tx, "r3")?;
                started(tx, "developer", "r3")?;
                // Added again while under way, it goes on.
                wait_for(tx, "developer")?;
                wait_for(tx, "qa")?;
                let left: Vec<(String, State)> = all(tx.conn())?
                    .into_iter()
                    .map(|s| (s.bot, s.state))
                    .collect();
                assert_eq!(
                    left,
                    // Added at once: by name.
                    [
                        ("developer".to_string(), State::Started),
                        ("ops".to_string(), State::Waiting),
                        ("qa".to_string(), State::Waiting),
                    ]
                );
                Ok(())
            })
            .await
            .unwrap();
    }
}
