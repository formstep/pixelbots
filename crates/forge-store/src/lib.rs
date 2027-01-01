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
//! [`routines`] and [`snapshots`]. Their write functions take a [`Tx`];
//! read functions take a `&Connection`.

pub mod approvals;
pub mod artifacts;
mod backups;
pub mod card_arrivals;
pub mod card_copies;
pub mod cards;
pub mod channels;
pub mod counters;
pub mod deleted_bots;
pub mod events;
pub mod faces;
pub mod factory_files;
pub mod file_changes;
pub mod git_snapshots;
pub mod mcp;
pub mod memories;
pub mod messages;
mod migrations;
pub mod notes;
pub mod pause;
pub mod permission_decisions;
pub mod phone_requests;
pub mod project_files;
pub mod projects;
pub mod proposals;
pub mod pulls;
pub mod questions;
pub mod renamed_bots;
pub mod reports;
pub mod results;
pub mod routines;
pub mod run_grants;
pub mod run_messages;
pub mod run_moves;
pub mod runs;
pub mod snapshots;
pub mod steps;
pub mod usage;
pub mod workflow_runs;

pub use migrations::SCHEMA_VERSION;
pub use rusqlite::Connection;

use rusqlite::{OpenFlags, Row, Transaction};
use serde::de::DeserializeOwned;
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
    /// Admission was deferred, not a failed run or a refused message.
    #[error("all work is paused; resume the factory to let it go on")]
    Paused,
    #[error("the store has stopped")]
    Closed,
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("stored data is corrupt: {0}")]
    Corrupt(String),
    /// A newer Forge changed the database, and nothing here wrote to it.
    #[error(
        "its database is at schema {found}, newer than this build ({ours}): go on with the newer \
         Forge, or see \"Go back\" in docs/guide/installing.md"
    )]
    Newer { found: u32, ours: u32 },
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

    /// Write with `f`, keeping what it wrote only if it went ahead: a
    /// refusal (`Ok(Err(_))`) or an error takes back everything it wrote,
    /// its events and the numbers it took too, and the rest of the
    /// transaction goes on. For a change that can be refused once it has
    /// begun to write.
    pub fn unless_refused<T, E>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<std::result::Result<T, E>>,
    ) -> Result<std::result::Result<T, E>> {
        self.inner.execute_batch("SAVEPOINT refusable")?;
        let events = self.events.len();
        let done = f(self);
        if matches!(done, Ok(Ok(_))) {
            self.inner.execute_batch("RELEASE refusable")?;
        } else {
            self.events.truncate(events);
            self.inner
                .execute_batch("ROLLBACK TO refusable; RELEASE refusable")?;
        }
        done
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

fn open_database(path: &Path) -> Result<Connection> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    // Before anything is set: a newer Forge's database stays as it is.
    migrations::version(&conn)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    migrations::migrate(&mut conn, &backups::folder(path))?;
    Ok(conn)
}

/// Seed a new test directory with the empty schema.
///
/// Migrate once per test binary and close SQLite before copying, so no
/// pages live only in the WAL.
/// Tests of creation and upgrades use `Store::open` directly.
#[cfg(any(test, feature = "test-hooks"))]
pub fn seed_empty_store(dir: &Path) -> Result<()> {
    use std::io::Write as _;
    use std::sync::LazyLock;

    static EMPTY: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let tmp = tempfile::tempdir().expect("temporary store directory");
        let path = tmp.path().join("forge.db");
        let conn = open_database(&path).expect("migrations create an empty database");
        conn.close().expect("empty database closes");
        std::fs::read(path).expect("closed database is readable")
    });

    std::fs::create_dir_all(dir)?;
    std::fs::File::create_new(dir.join("forge.db"))?.write_all(&EMPTY)?;
    Ok(())
}

impl Store {
    /// Open (creating if needed) and migrate the database at `path`. Before an
    /// existing database is upgraded, a copy goes to `backups/` next to it.
    pub fn open(path: &Path) -> Result<Self> {
        let mut conn = open_database(path)?;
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

    /// Install SQLite test hooks on the actor's connection. Only enabled by
    /// test dependencies, so tests can observe the real commit boundary.
    #[cfg(feature = "test-hooks")]
    pub async fn configure_for_test(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        self.run(f).await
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

/// Column `at` read as the state or kind it names: `what`, in the words of
/// the error for a name this build doesn't know.
pub(crate) fn named<T>(
    r: &Row<'_>,
    at: usize,
    what: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    let name: String = r.get(at)?;
    parse(&name).ok_or_else(|| unknown(what, &name))
}

/// Column `at` read as the state or kind it names, if it names any.
pub(crate) fn named_if_any<T>(
    r: &Row<'_>,
    at: usize,
    what: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> rusqlite::Result<Option<T>> {
    let name: Option<String> = r.get(at)?;
    name.map(|name| parse(&name).ok_or_else(|| unknown(what, &name)))
        .transpose()
}

/// Column `at` read from the JSON it holds.
pub(crate) fn json<T: DeserializeOwned>(r: &Row<'_>, at: usize) -> rusqlite::Result<T> {
    let text: String = r.get(at)?;
    from_json(at, &text)
}

/// Column `at` read from the JSON it holds, if it holds any.
pub(crate) fn json_if_any<T: DeserializeOwned>(
    r: &Row<'_>,
    at: usize,
) -> rusqlite::Result<Option<T>> {
    let text: Option<String> = r.get(at)?;
    text.map(|text| from_json(at, &text)).transpose()
}

fn from_json<T: DeserializeOwned>(at: usize, text: &str) -> rusqlite::Result<T> {
    serde_json::from_str(text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(at, rusqlite::types::Type::Text, e.into())
    })
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A fresh store with the lead's chat, a config snapshot `snap` and the project `shop`.
    pub async fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        seed_empty_store(dir.path()).unwrap();
        let store = Store::open(&dir.path().join("forge.db")).unwrap();
        store
            .write(1, |tx| {
                channels::ensure(tx, "all", "factory")?;
                snapshots::put(tx, "snap", "{}")?;
                let shop = forge_core::Slug::new("shop").unwrap();
                projects::settle(tx, &shop, None, &projects::Before::default())?;
                Ok(())
            })
            .await
            .unwrap();
        (dir, store)
    }

    /// Make the project `name`, about nothing and with no bots or folder.
    pub fn project(tx: &mut Tx<'_>, name: &str) -> Result<()> {
        let new = projects::NewProject {
            name: forge_core::Slug::new(name).unwrap(),
            about: String::new(),
            folder: None,
            columns: None,
            bots: Vec::new(),
        };
        projects::make(tx, &new).map(drop)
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
                started_by: runs::StartedBy::Message("asked"),
                config_snapshot: "snap",
                budget_tokens: 1000,
                project: "shop",
                workspace_path: Some("/p"),
                budget: None,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_empty_store_is_current_and_cannot_replace_another() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forge.db");
        seed_empty_store(dir.path()).unwrap();
        let conn = Connection::open(&path).unwrap();
        assert_eq!(migrations::version(&conn).unwrap(), SCHEMA_VERSION);
        conn.execute_batch("CREATE TABLE kept(value)").unwrap();
        drop(conn);
        let before = std::fs::read(&path).unwrap();
        assert!(matches!(
            seed_empty_store(dir.path()),
            Err(StoreError::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists
        ));
        assert_eq!(std::fs::read(path).unwrap(), before);
    }

    /// What a refused or failed part wrote is taken back, its events and
    /// its numbers too; the rest of the transaction is kept.
    #[tokio::test]
    async fn a_refused_part_of_a_write_leaves_nothing_behind() {
        let (_dir, store) = testing::store().await;
        let ((kept, refused, failed), appended) = store
            .write(1000, |tx| {
                tx.event("test.before", "x:1", json!({}))?;
                let kept = tx.unless_refused(|tx| {
                    tx.event("test.kept", "x:1", json!({}))?;
                    Ok(Ok::<_, String>(counters::next(tx, "card")?))
                })?;
                let refused = tx.unless_refused(|tx| {
                    tx.event("test.refused", "x:1", json!({}))?;
                    counters::next(tx, "card")?;
                    Ok(Err::<i64, _>("no".to_string()))
                })?;
                let failed = tx.unless_refused(|tx| {
                    tx.event("test.failed", "x:1", json!({}))?;
                    counters::next(tx, "card")?;
                    Err::<Result<i64, String>, _>(StoreError::Corrupt("broken".into()))
                });
                Ok((kept, refused, failed.is_err()))
            })
            .await
            .unwrap();
        assert_eq!((kept, refused, failed), (Ok(1), Err("no".into()), true));
        let kinds: Vec<_> = appended.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["test.before", "test.kept"]);
        let stored = store.read(|c| events::after(c, 0, 100)).await.unwrap();
        let kinds: Vec<_> = stored.iter().map(|e| e.kind.as_str()).collect();
        assert!(kinds.ends_with(&["test.before", "test.kept"]), "{kinds:?}");
        let next = store
            .write(1000, |tx| counters::next(tx, "card"))
            .await
            .unwrap()
            .0;
        assert_eq!(next, 2, "the refused parts' numbers are taken back");
    }

    /// A factory's `forge.db` as this build makes it, closed in the
    /// journal mode given.
    fn database(path: &Path, journal_mode: &str) -> Connection {
        let mut conn = Connection::open(path).unwrap();
        migrations::migrate(&mut conn, &backups::folder(path)).unwrap();
        conn.pragma_update(None, "journal_mode", journal_mode)
            .unwrap();
        conn
    }

    /// A factory's `forge.db` once a newer Forge has upgraded it: this
    /// build's, one schema on, in the journal mode it left it in.
    fn upgraded_by_a_newer_forge(path: &Path, journal_mode: &str) {
        database(path, journal_mode)
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
    }

    /// Going back to an older Forge loses nothing: it says the database is
    /// a newer one's and changes no byte of it.
    #[test]
    fn a_newer_forges_database_is_refused_and_left_as_it_is() {
        // As Forge leaves it today, and as a Forge to come might.
        for journal_mode in ["WAL", "DELETE"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("forge.db");
            upgraded_by_a_newer_forge(&path, journal_mode);
            let before = std::fs::read(&path).unwrap();
            let refused = Store::open(&path).unwrap_err();
            assert!(
                matches!(refused, StoreError::Newer { found, ours }
                    if (found, ours) == (SCHEMA_VERSION + 1, SCHEMA_VERSION)),
                "{refused:?}"
            );
            let after = std::fs::read(&path).unwrap();
            assert!(after == before, "{journal_mode}: it was written to");
            assert!(!dir.path().join("backups").exists(), "nothing to back up");
        }
    }

    /// A file that isn't a database (a download cut short, the wrong file
    /// put back from a backup) is an error to show, and stays as it is for
    /// whoever looks into it.
    #[test]
    fn a_file_that_isnt_a_database_is_refused_and_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forge.db");
        let not_one = "not a database, whatever its name says\n".repeat(200);
        std::fs::write(&path, &not_one).unwrap();
        let refused = Store::open(&path).unwrap_err().to_string();
        assert!(refused.contains("file is not a database"), "{refused}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), not_one);
        assert!(!dir.path().join("backups").exists(), "nothing to back up");
    }

    /// Half a database, as a full disk or a copy cut short leaves it.
    #[test]
    fn a_database_cut_short_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forge.db");
        drop(database(&path, "DELETE"));
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
        let refused = Store::open(&path).unwrap_err().to_string();
        assert!(refused.contains("malformed"), "{refused}");
    }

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
