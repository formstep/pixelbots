//! Forge's persistence (spec §15).
//!
//! One SQLite database per factory, owned by a store actor: a dedicated
//! thread with the only connection. Every change is a `BEGIN IMMEDIATE`
//! transaction, and every state change appends to `events` in the same
//! transaction, so the event log is both the outbox and the audit log.
//!
//! The modules are the tables they own: [`events`], [`channels`],
//! [`messages`], [`runs`], [`run_messages`], [`run_grants`], [`steps`],
//! [`file_changes`], [`approvals`], [`permission_decisions`], [`counters`],
//! [`automations`] and [`snapshots`]. Their write functions take a [`Tx`];
//! read functions take a `&Connection`.

pub mod approvals;
pub mod artifacts;
pub mod automations;
pub mod cards;
pub mod channels;
pub mod counters;
pub mod events;
pub mod factory_files;
pub mod file_changes;
pub mod git_snapshots;
pub mod mcp;
pub mod memories;
pub mod messages;
mod migrations;
pub mod notes;
pub mod permission_decisions;
pub mod proposals;
pub mod pulls;
pub mod questions;
pub mod run_grants;
pub mod run_messages;
pub mod run_moves;
pub mod runs;
pub mod snapshots;
pub mod steps;
pub mod workflow_runs;

pub use migrations::SCHEMA_VERSION;
pub use rusqlite::Connection;

use rusqlite::{OpenFlags, Transaction};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use tokio::sync::oneshot;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("the store has stopped")]
    Closed,
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("stored data is corrupt: {0}")]
    Corrupt(String),
}

pub type Result<T, E = StoreError> = std::result::Result<T, E>;

/// A transaction that collects the events appended during it.
#[derive(Debug)]
pub struct Tx<'c> {
    inner: Transaction<'c>,
    events: Vec<events::Event>,
    now_ms: i64,
}

impl Tx<'_> {
    pub fn conn(&self) -> &Connection {
        &self.inner
    }

    /// The time the transaction started; every timestamp written in it uses it.
    pub fn now_ms(&self) -> i64 {
        self.now_ms
    }

    /// Append an event to the log as part of this transaction.
    pub fn event(&mut self, kind: &str, subject: &str, data: serde_json::Value) -> Result<i64> {
        let event = events::append(&self.inner, self.now_ms, kind, subject, data)?;
        let seq = event.seq;
        self.events.push(event);
        Ok(seq)
    }
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Handle to the store actor. Cheap to clone; the thread stops when the last
/// handle is dropped.
#[derive(Debug, Clone)]
pub struct Store {
    jobs: mpsc::Sender<Job>,
    path: PathBuf,
}

impl Store {
    /// Open (creating if needed) and migrate the database at `path`. Before an
    /// existing database is upgraded, a copy goes to `backups/` next to it.
    pub fn open(path: &Path) -> Result<Self> {
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir)?;
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrations::migrate(&mut conn, &dir.join("backups"))?;

        let (jobs, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("forge-store".into())
            .spawn(move || {
                for job in rx {
                    job(&mut conn);
                }
            })?;
        Ok(Self {
            jobs,
            path: path.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    async fn run<R: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        let (reply, rx) = oneshot::channel();
        let job: Job = Box::new(move |conn| {
            // The caller may have given up waiting; then nobody needs the result.
            let _ = reply.send(f(conn));
        });
        // Both errors mean the store thread is gone; there's nothing more to say.
        self.jobs.send(job).map_err(|_closed| StoreError::Closed)?;
        rx.await.map_err(|_closed| StoreError::Closed)?
    }

    /// Read without a write transaction.
    pub async fn read<R: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        self.run(move |conn| f(conn)).await
    }

    /// Change things in one `BEGIN IMMEDIATE` transaction. Returns the result
    /// and the events appended, which the caller publishes after the commit.
    /// Nothing is written if `f` fails.
    pub async fn write<R: Send + 'static>(
        &self,
        now_ms: i64,
        f: impl FnOnce(&mut Tx<'_>) -> Result<R> + Send + 'static,
    ) -> Result<(R, Vec<events::Event>)> {
        self.run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let mut tx = Tx {
                inner: tx,
                events: Vec::new(),
                now_ms,
            };
            let value = f(&mut tx)?;
            let Tx { inner, events, .. } = tx;
            inner.commit()?;
            Ok((value, events))
        })
        .await
    }
}

/// Error for a column holding a value this build doesn't know.
pub(crate) fn unknown(what: &str, value: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Text,
        format!("unknown {what} `{value}`").into(),
    )
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A fresh store with `#all` and a config snapshot `snap`.
    pub async fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("forge.db")).unwrap();
        store
            .write(1, |tx| {
                channels::ensure(tx, "all", "factory")?;
                snapshots::put(tx, "snap", "{}")?;
                Ok(())
            })
            .await
            .unwrap();
        (dir, store)
    }

    /// Insert a queued interactive run `id` working in `/p`.
    pub fn insert_run(tx: &mut Tx<'_>, id: &str) -> Result<runs::Run> {
        use forge_core::authz::Authorization;
        use forge_core::run::{RunMode, WorkspaceKind};
        runs::insert(
            tx,
            runs::NewRun {
                id,
                bot: "developer",
                channel: "all",
                authorization: Authorization::YouConfirmed,
                mode: RunMode::Interactive,
                workspace: WorkspaceKind::Checkout,
                parent: None,
                trigger_message: None,
                config_snapshot: "snap",
                budget_tokens: 1000,
                project: Some("shop"),
                workspace_path: Some("/p"),
                budget: None,
                card: None,
                automation: None,
                at_commit: None,
                workflow: None,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn a_failed_write_leaves_nothing_behind() {
        let (_dir, store) = testing::store().await;
        let before = store.read(events::last_seq).await.unwrap();

        let (n, appended) = store
            .write(1000, |tx| {
                tx.event("test.one", "x:1", json!({"a": 1}))?;
                tx.event("test.two", "x:1", json!({}))?;
                Ok(42)
            })
            .await
            .unwrap();
        assert_eq!(n, 42);
        assert_eq!(
            appended.iter().map(|e| e.seq).collect::<Vec<_>>(),
            [before + 1, before + 2]
        );

        let failed = store
            .write(2000, |tx| {
                tx.event("test.three", "x:1", json!({}))?;
                Err::<(), _>(StoreError::Conflict("nope".into()))
            })
            .await;
        assert!(matches!(failed, Err(StoreError::Conflict(_))));

        let all = store
            .read(move |c| events::after(c, before, 100))
            .await
            .unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].data, json!({"a": 1}));
    }
}
