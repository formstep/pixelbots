//! Schema migrations, tracked with `PRAGMA user_version`.
//!
//! Migrations only ever append. Before an existing database is upgraded it is
//! copied with `VACUUM INTO`, so a failed upgrade can be rolled back by hand.

use crate::Result;
use rusqlite::Connection;
use std::path::Path;

const MIGRATIONS: &[&str] = &[
    // 1: M0 — conversation, runs and their journal, events.
    r"
    CREATE TABLE counters (
        name  TEXT PRIMARY KEY,
        value INTEGER NOT NULL
    );

    CREATE TABLE config_snapshots (
        id         TEXT PRIMARY KEY,          -- sha256 of body
        created_at INTEGER NOT NULL,
        body       TEXT NOT NULL              -- the validated factory config, JSON
    );

    CREATE TABLE channels (
        name       TEXT PRIMARY KEY,
        source     TEXT NOT NULL,             -- factory | custom
        created_at INTEGER NOT NULL
    );

    CREATE TABLE messages (
        seq         INTEGER PRIMARY KEY AUTOINCREMENT,
        id          TEXT NOT NULL UNIQUE,
        channel     TEXT NOT NULL REFERENCES channels(name),
        author      TEXT NOT NULL,            -- 'you' or a bot id
        author_kind TEXT NOT NULL,            -- you | bot | forge | shell
        visibility  TEXT NOT NULL DEFAULT 'all',
        trust       TEXT NOT NULL,            -- you | factory | bot | external
        text        TEXT NOT NULL,
        run_id      TEXT,
        created_at  INTEGER NOT NULL
    );
    CREATE INDEX messages_by_channel ON messages(channel, seq);

    CREATE TABLE runs (
        id              TEXT PRIMARY KEY,     -- uuid v7
        number          INTEGER NOT NULL UNIQUE,
        bot             TEXT NOT NULL,
        channel         TEXT NOT NULL,
        status          TEXT NOT NULL,
        wait_reason     TEXT,
        authorization   TEXT NOT NULL,
        mode            TEXT NOT NULL,
        workspace       TEXT NOT NULL,
        root_id         TEXT NOT NULL,
        parent_id       TEXT,
        depth           INTEGER NOT NULL DEFAULT 0,
        tainted         INTEGER NOT NULL DEFAULT 0,
        trigger_message TEXT,
        config_snapshot TEXT NOT NULL REFERENCES config_snapshots(id),
        budget_tokens   INTEGER NOT NULL,
        tokens_in       INTEGER NOT NULL DEFAULT 0,
        tokens_out      INTEGER NOT NULL DEFAULT 0,
        error           TEXT,
        created_at      INTEGER NOT NULL,
        updated_at      INTEGER NOT NULL,
        finished_at     INTEGER
    );
    CREATE INDEX runs_by_status ON runs(status);

    CREATE TABLE run_steps (
        run_id          TEXT NOT NULL REFERENCES runs(id),
        n               INTEGER NOT NULL,
        kind            TEXT NOT NULL,        -- model_turn | tool_call | ...
        status          TEXT NOT NULL,        -- started | finished | unknown | failed
        side_effect     INTEGER NOT NULL DEFAULT 0,
        idempotency_key TEXT,
        summary         TEXT,
        output          TEXT,
        started_at      INTEGER NOT NULL,
        finished_at     INTEGER,
        PRIMARY KEY (run_id, n)
    );

    CREATE TABLE events (
        seq     INTEGER PRIMARY KEY AUTOINCREMENT,
        ts      INTEGER NOT NULL,
        kind    TEXT NOT NULL,
        subject TEXT NOT NULL,
        data    TEXT NOT NULL
    );

    CREATE TABLE consumer_offsets (
        consumer TEXT PRIMARY KEY,
        seq      INTEGER NOT NULL
    );
    ",
    // 2: M1 — where a run works.
    r"
    ALTER TABLE runs ADD COLUMN project TEXT;
    ALTER TABLE runs ADD COLUMN workspace_path TEXT;
    ",
];

/// The schema version this build writes: one per entry in `MIGRATIONS`.
pub const SCHEMA_VERSION: u32 = 2;
const _: () = assert!(MIGRATIONS.len() == SCHEMA_VERSION as usize);

pub fn migrate(conn: &mut Connection, backup_dir: &Path) -> Result<()> {
    let current: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(crate::StoreError::Corrupt(format!(
            "the database is at schema {current}, newer than this build ({SCHEMA_VERSION}); upgrade Forge"
        )));
    }
    if current == SCHEMA_VERSION {
        return Ok(());
    }
    if current > 0 {
        std::fs::create_dir_all(backup_dir)?;
        let backup = backup_dir.join(format!("before-schema-{}.db", current + 1));
        if !backup.exists() {
            conn.execute("VACUUM INTO ?1", [backup.to_string_lossy()])?;
        }
    }
    for (version, sql) in (1..=SCHEMA_VERSION).zip(MIGRATIONS).skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!(version, "migrated database");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_from_empty_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let v: u32 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, SCHEMA_VERSION);
        assert!(
            !dir.path().join("backups").exists(),
            "no backup for a new database"
        );
    }

    #[test]
    fn refuses_a_newer_database() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        assert!(migrate(&mut conn, dir.path()).is_err());
    }
}
