//! Copies of a factory's database, in `backups/` beside it (spec §14.4):
//! one from before each upgrade, and one a day.
//!
//! Each is a whole database that Forge opens once it's put in place of
//! `forge.db`. The daily ones are few; one from before an upgrade stays,
//! until you delete a project (ADR 71), which each of them would bring back.

use crate::{Connection, Result, Store, StoreError};
use rusqlite::OpenFlags;
use std::fs::File;
use std::path::{Path, PathBuf};

/// How many daily copies are kept.
const DAYS_KEPT: usize = 7;

/// The folder the copies of the database at `path` are in.
pub(crate) fn folder(path: &Path) -> PathBuf {
    path.with_file_name("backups")
}

impl Store {
    /// Copy the database as it is now, as `day`'s (`2026-12-22`), and let
    /// the oldest daily copies go. Whether it did: a day has one copy.
    ///
    /// It blocks, for about a second per few hundred MB. The store goes on
    /// meanwhile: this reads over a connection of its own.
    pub fn copy_of_day(&self, day: &str) -> Result<bool> {
        let folder = folder(&self.path);
        let copy = folder.join(format!("daily-{day}.db"));
        if copy.try_exists()? {
            return Ok(false);
        }
        let conn = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        write(&conn, &copy)?;
        // Only now: a copy that can't be made costs no older one.
        for old in daily(&folder)?.iter().rev().skip(DAYS_KEPT) {
            std::fs::remove_file(old)?;
        }
        Ok(true)
    }

    /// Leave nothing of what was deleted (ADR 71) in the database's file: not
    /// in its free pages or its write-ahead log. A copy is made of it as it
    /// is now, as `day`'s. The names of the older ones Forge made, which
    /// still have it and are to go ([`Store::remove_copy`]).
    ///
    /// Doing it twice does no harm, so one that's cut short is done again.
    /// The store does nothing else until its file is written anew, which
    /// takes about a second per few hundred MB.
    pub async fn erase_deleted(&self, day: &str) -> Result<Vec<String>> {
        let folder = folder(&self.path);
        let copy = folder.join(format!("daily-{day}.db"));
        self.run(move |conn| {
            conn.execute_batch("VACUUM")?;
            let busy: bool = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
            if busy {
                return Err(StoreError::Conflict(
                    "something else reads the database, so its log still has what was deleted"
                        .into(),
                ));
            }
            write(conn, &copy)?;
            // Only now: what can't be copied anew costs no older one.
            let mut older = made_by_forge(&folder)?;
            older.retain(|old| *old != copy);
            let name = |old: PathBuf| Some(old.file_name()?.to_str()?.to_string());
            Ok(older.into_iter().filter_map(name).collect())
        })
        .await
    }

    /// Remove the copy called `name`; nothing if it's gone already. It
    /// blocks.
    pub fn remove_copy(&self, name: &str) -> Result<()> {
        match std::fs::remove_file(folder(&self.path).join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// The daily copies in `folder`, the oldest first.
fn daily(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut copies = named(folder, is_daily)?;
    copies.sort();
    Ok(copies)
}

/// Every copy in `folder` that Forge made, and what's left of one that was
/// cut short.
fn made_by_forge(folder: &Path) -> Result<Vec<PathBuf>> {
    named(folder, |name| {
        let name = name.strip_suffix(".new").unwrap_or(name);
        is_daily(name) || is_before_upgrade(name)
    })
}

fn named(folder: &Path, is: impl Fn(&str) -> bool) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(&is) {
            found.push(entry.path());
        }
    }
    Ok(found)
}

/// Whether Forge gave a file this name for its copy from before an upgrade.
fn is_before_upgrade(name: &str) -> bool {
    name.strip_prefix("before-schema-")
        .and_then(|name| name.strip_suffix(".db"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether Forge gave a file this name for a day's copy: one you named
/// yourself beside them stays.
fn is_daily(name: &str) -> bool {
    name.strip_prefix("daily-")
        .and_then(|name| name.strip_suffix(".db"))
        .is_some_and(|day| {
            day.len() == 10
                && day.bytes().enumerate().all(|(at, b)| match at {
                    4 | 7 => b == b'-',
                    _ => b.is_ascii_digit(),
                })
        })
}

/// Copy the database to `backup`, whole or not at all.
///
/// One that's there is replaced: it's from an earlier upgrade you went back
/// from, and lacks what you did since.
pub(crate) fn write(conn: &Connection, backup: &Path) -> Result<()> {
    if let Some(dir) = backup.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = backup.with_extension("db.new");
    // SQLite writes over no file, such as one a crash cut short.
    if let Err(e) = std::fs::remove_file(&new)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e.into());
    }
    conn.execute("VACUUM INTO ?1", [new.to_string_lossy()])?;
    // On the disk before it has its name, which says it's whole.
    File::open(&new)?.sync_all()?;
    std::fs::rename(&new, backup)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("forge.db")).unwrap();
        (dir, store)
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    async fn note(store: &Store, text: &'static str) {
        store
            .write(0, move |tx| {
                tx.inner.execute_batch(&format!(
                    "CREATE TABLE IF NOT EXISTS kept (text); INSERT INTO kept VALUES ('{text}')"
                ))?;
                Ok(())
            })
            .await
            .unwrap();
    }

    /// What was just written is in it, though SQLite still has that in its
    /// write-ahead log; and Forge opens it as it is.
    #[tokio::test]
    async fn a_day_has_one_copy_with_all_there_was() {
        let (dir, store) = store();
        note(&store, "before").await;
        assert!(store.copy_of_day("2026-12-22").unwrap());
        note(&store, "after").await;
        assert!(!store.copy_of_day("2026-12-22").unwrap(), "the day has one");
        let copy = dir.path().join("backups/daily-2026-12-22.db");
        let put_back = Store::open(&copy).unwrap();
        let kept: String = put_back
            .read(|c| Ok(c.query_row("SELECT group_concat(text) FROM kept", [], |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(kept, "before");
    }

    #[test]
    fn the_newest_seven_days_stay_and_what_isnt_a_days_copy() {
        let (dir, store) = store();
        let folder = dir.path().join("backups");
        std::fs::create_dir(&folder).unwrap();
        let others = [
            "before-schema-28.db",
            "daily-2026-01-01.db.new",
            "daily-2026-01-0x.db",
            "daily-2026-01-01-mine.db",
            "daily-.db",
        ];
        for other in others {
            std::fs::write(folder.join(other), "").unwrap();
        }
        for day in 1..=9 {
            assert!(store.copy_of_day(&format!("2026-02-{day:02}")).unwrap());
        }
        let mut left = names(&folder);
        left.retain(|name| !others.contains(&name.as_str()));
        let days: Vec<_> = (3..=9)
            .map(|d| format!("daily-2026-02-{d:02}.db"))
            .collect();
        assert_eq!(left, days);
        assert_eq!(names(&folder).len(), 7 + others.len());
    }

    /// Whether `word` is in one of the files in `folder`, or below.
    fn on_disk(folder: &Path, word: &str) -> bool {
        std::fs::read_dir(folder).unwrap().any(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                return on_disk(&path, word);
            }
            let bytes = std::fs::read(&path).unwrap();
            bytes.windows(word.len()).any(|at| at == word.as_bytes())
        })
    }

    #[tokio::test]
    async fn what_was_deleted_is_nowhere_on_the_disk() {
        let (dir, store) = store();
        let folder = dir.path().join("backups");
        std::fs::create_dir(&folder).unwrap();
        for forges in ["before-schema-28.db", "daily-2026-01-01.db.new"] {
            std::fs::write(folder.join(forges), "zebra").unwrap();
        }
        let yours = ["before-schema-x.db", "daily-2026-01-01-mine.db"];
        for yours in yours {
            std::fs::write(folder.join(yours), "").unwrap();
        }
        note(&store, "a zebra").await;
        note(&store, "stays").await;
        for day in ["2026-02-01", "2026-02-02"] {
            assert!(store.copy_of_day(day).unwrap());
        }
        let gone = store.write(1, |tx| {
            tx.conn()
                .execute("DELETE FROM kept WHERE text = 'a zebra'", [])?;
            Ok(())
        });
        gone.await.unwrap();
        assert!(on_disk(dir.path(), "zebra"), "SQLite still has it");

        for _again in 0..2 {
            for older in store.erase_deleted("2026-02-02").await.unwrap() {
                store.remove_copy(&older).unwrap();
                store.remove_copy(&older).unwrap(); // gone already
            }
            assert!(!on_disk(dir.path(), "zebra"));
            assert_eq!(
                names(&folder),
                [
                    "before-schema-x.db",
                    "daily-2026-01-01-mine.db",
                    "daily-2026-02-02.db"
                ]
            );
        }
        let put_back = Store::open(&folder.join("daily-2026-02-02.db")).unwrap();
        let kept: String = put_back
            .read(|c| Ok(c.query_row("SELECT group_concat(text) FROM kept", [], |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(kept, "stays");
    }

    /// A full disk, or a folder that can't be written to.
    #[test]
    fn a_copy_that_cant_be_made_costs_no_older_one() {
        let (dir, store) = store();
        for day in 1..=7 {
            assert!(store.copy_of_day(&format!("2026-02-{day:02}")).unwrap());
        }
        let folder = dir.path().join("backups");
        let before = names(&folder);
        // What it's written to first can't be replaced.
        std::fs::create_dir_all(folder.join("daily-2026-02-08.db.new/in the way")).unwrap();
        store.copy_of_day("2026-02-08").unwrap_err();
        let mut after = names(&folder);
        after.retain(|name| name != "daily-2026-02-08.db.new");
        assert_eq!(after, before);
    }
}
