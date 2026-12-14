//! Channels that have a history in this database. Definitions live in the
//! factory's `channels.toml`; this table only records that a channel exists.

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

/// Make sure a channel exists; returns true if it was created.
/// `source` is `factory`, `bot` (a bot chat) or `custom`.
pub fn ensure(tx: &mut Tx<'_>, name: &str, source: &str) -> Result<bool> {
    let inserted = tx.conn().execute(
        "INSERT OR IGNORE INTO channels (name, source, created_at) VALUES (?1, ?2, ?3)",
        params![name, source, tx.now_ms()],
    )?;
    if inserted == 1 {
        tx.event(
            "channel.created",
            &format!("channel:{name}"),
            json!({ "name": name, "source": source }),
        )?;
    }
    Ok(inserted == 1)
}

pub fn exists(conn: &Connection, name: &str) -> Result<bool> {
    let found = conn
        .query_row("SELECT 1 FROM channels WHERE name = ?1", [name], |_| Ok(()))
        .optional()?;
    Ok(found.is_some())
}

/// Every channel, oldest first.
pub fn names(conn: &Connection) -> Result<Vec<String>> {
    let mut st = conn.prepare_cached("SELECT name FROM channels ORDER BY created_at, name")?;
    let rows = st.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
