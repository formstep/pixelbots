//! The event log (`events`) and how far each consumer has read it
//! (`consumer_offsets`). Events are appended through [`crate::Tx::event`].

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub seq: i64,
    pub ts_ms: i64,
    /// e.g. `message.posted`, `run.interrupted`.
    pub kind: String,
    /// What the event is about, e.g. `run:152`, `channel:all`.
    pub subject: String,
    pub data: Value,
}

pub(crate) fn append(
    conn: &Connection,
    ts_ms: i64,
    kind: &str,
    subject: &str,
    data: Value,
) -> Result<Event> {
    conn.execute(
        "INSERT INTO events (ts, kind, subject, data) VALUES (?1, ?2, ?3, ?4)",
        params![ts_ms, kind, subject, data.to_string()],
    )?;
    Ok(Event {
        seq: conn.last_insert_rowid(),
        ts_ms,
        kind: kind.into(),
        subject: subject.into(),
        data,
    })
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Event> {
    let data: String = r.get(4)?;
    Ok(Event {
        seq: r.get(0)?,
        ts_ms: r.get(1)?,
        kind: r.get(2)?,
        subject: r.get(3)?,
        data: serde_json::from_str(&data).unwrap_or(Value::Null),
    })
}

/// Up to `limit` events after `seq`, oldest first.
pub fn after(conn: &Connection, seq: i64, limit: u32) -> Result<Vec<Event>> {
    let mut st = conn.prepare_cached(
        "SELECT seq, ts, kind, subject, data FROM events WHERE seq > ?1 ORDER BY seq LIMIT ?2",
    )?;
    let rows = st.query_map(params![seq, limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn last_seq(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM events", [], |r| r.get(0))?)
}

/// Where a consumer (dispatcher, notifier, ...) has read up to; 0 if never.
pub fn offset(conn: &Connection, consumer: &str) -> Result<i64> {
    let seq = conn
        .query_row(
            "SELECT seq FROM consumer_offsets WHERE consumer = ?1",
            [consumer],
            |r| r.get(0),
        )
        .optional()?;
    Ok(seq.unwrap_or(0))
}

/// Advance a consumer, in the same transaction as the work it did.
pub fn set_offset(tx: &mut Tx<'_>, consumer: &str, seq: i64) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO consumer_offsets (consumer, seq) VALUES (?1, ?2)
         ON CONFLICT(consumer) DO UPDATE SET seq = excluded.seq",
        params![consumer, seq],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn offsets_start_at_zero_and_advance() {
        let (_dir, store) = store().await;
        assert_eq!(store.read(|c| offset(c, "dispatcher")).await.unwrap(), 0);
        store
            .write(2, |tx| set_offset(tx, "dispatcher", 7))
            .await
            .unwrap();
        assert_eq!(store.read(|c| offset(c, "dispatcher")).await.unwrap(), 7);
        assert_eq!(store.read(|c| offset(c, "other")).await.unwrap(), 0);
    }
}
