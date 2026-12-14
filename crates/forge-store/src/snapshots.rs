//! Config snapshots: the effective configuration a run started with, stored
//! once per content hash (spec §7.4). Hashing is the caller's job.

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, params};

/// Store a snapshot unless it exists; returns true if it was new.
pub fn put(tx: &mut Tx<'_>, id: &str, body: &str) -> Result<bool> {
    let inserted = tx.conn().execute(
        "INSERT OR IGNORE INTO config_snapshots (id, created_at, body) VALUES (?1, ?2, ?3)",
        params![id, tx.now_ms(), body],
    )?;
    Ok(inserted == 1)
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT body FROM config_snapshots WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}
