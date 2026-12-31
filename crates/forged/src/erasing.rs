//! What's left on this Mac of a project you deleted (ADR 71): the folders
//! of its runs' sessions and copies, and what the database's file and the
//! older copies of it still hold. Its rows are gone by then, and a forged
//! that stopped before the rest was goes on when it's started.
//!
//! The file and its copies are erased once for each delete. A folder that
//! stays is tried again on its own, as each time would cost the copies made
//! since, which never had the project.
//!
//! Its branches, and what's in your folder, aren't Forge's to remove.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::beneath;
use crate::worktrees;
use forge_store::projects::deleting::{self, Unfinished};
use forge_store::{StoreError, Tx};
use nix::errno::Errno;
use std::os::fd::AsFd;
use std::path::Path;

/// Remove what's left of the projects deleted in `host`; the copy of the
/// database made then is `day`'s. What can't be removed now stays known, for
/// the next time.
pub async fn finish(daemon: &Daemon, host: &FactoryHost, day: &str) -> Result<(), StoreError> {
    let left = host.store.read(deleting::unfinished).await?;
    // First, whatever becomes of the folders: most of its words are here.
    let erased = erase(daemon, host, &left, day).await;
    // And these whatever came of that: on a full disk they make room for it.
    for deleted in left.iter().filter(|deleted| !deleted.folders.is_empty()) {
        if folders(daemon, host, deleted).await {
            let id = deleted.id;
            let gone = move |tx: &mut Tx<'_>| deleting::folders_gone(tx, id);
            host.write(daemon.now_ms(), gone).await?;
            tracing::info!(factory = %host.id, "a deleted project's folders are gone");
        }
    }
    erased
}

/// Erase from the database's file and its older copies those of `left` that
/// may still be in them.
async fn erase(
    daemon: &Daemon,
    host: &FactoryHost,
    left: &[Unfinished],
    day: &str,
) -> Result<(), StoreError> {
    let still_there = left.iter().filter(|deleted| !deleted.erased);
    let ids: Vec<i64> = still_there.map(|deleted| deleted.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    host.store.erase_deleted(day).await?;
    let erased = move |tx: &mut Tx<'_>| deleting::erased(tx, &ids);
    host.write(daemon.now_ms(), erased).await?;
    tracing::info!(factory = %host.id, "a deleted project is erased from the database");
    Ok(())
}

/// Remove the folders of `deleted`; whether all are gone.
async fn folders(daemon: &Daemon, host: &FactoryHost, deleted: &Unfinished) -> bool {
    let copies = worktrees::folder(daemon, host);
    let mut gone = true;
    // None was ever made, else.
    if copies.is_dir() {
        for name in &deleted.folders {
            // The sweep of copies may be at the same one.
            let _one_at_a_time = host.copies.lock().await;
            gone &= worktrees::erase(daemon, host, &copies.join(name)).await;
        }
    }
    let (sessions, names) = (
        daemon.cfg.data_dir.join("sessions"),
        deleted.folders.clone(),
    );
    let removed = tokio::task::spawn_blocking(move || remove_from(&sessions, &names)).await;
    gone & removed.unwrap_or(false)
}

/// Remove `names` from the folder `from`; whether all are gone.
fn remove_from(from: &Path, names: &[String]) -> bool {
    let folder = match beneath::folder(from) {
        Ok(folder) => folder,
        // No run ever had a session.
        Err(Errno::ENOENT) => return true,
        Err(e) => {
            tracing::warn!(folder = %from.display(), error = %beneath::why(e), "it can't be opened");
            return false;
        }
    };
    let mut gone = true;
    for name in names {
        if let Err(e) = beneath::remove(folder.as_fd(), name.as_ref())
            && e != Errno::ENOENT
        {
            tracing::warn!(session = %name, error = %beneath::why(e), "a session's folder stays");
            gone = false;
        }
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{card, forged_with_factory, project};
    use forge_core::Slug;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// A forged in which the project `zoo` was just deleted, with one card
    /// whose session's folder is still there, and the factory's `backups`.
    struct Deleted {
        home: tempfile::TempDir,
        daemon: Arc<Daemon>,
        host: Arc<FactoryHost>,
        backups: PathBuf,
    }

    impl Deleted {
        async fn new() -> Self {
            let (home, daemon, host) = forged_with_factory().await;
            let deleted = host.write(daemon.now_ms(), |tx| {
                project(tx, "zoo")?;
                let number = card(tx)?.number;
                tx.conn().execute(
                    "UPDATE cards SET project = 'zoo', title = 'zebra' WHERE number = ?1",
                    [number],
                )?;
                let zoo = Slug::new("zoo").expect("a name");
                deleting::delete(tx, &zoo)?.expect("nothing is in the way");
                Ok(())
            });
            deleted.await.expect("deleted");
            let backups = daemon.factory_dir(&host.id).join("backups");
            let of = Self {
                home,
                daemon,
                host,
                backups,
            };
            forge_testkit::write(&of.sessions(), "card-1/said.txt", "zebra\n");
            of
        }

        fn sessions(&self) -> PathBuf {
            self.daemon.cfg.data_dir.join("sessions")
        }

        async fn finish(&self, day: &str) -> Result<(), StoreError> {
            finish(&self.daemon, &self.host, day).await
        }

        async fn left(&self) -> Vec<Unfinished> {
            let left = self.host.store.read(deleting::unfinished);
            left.await.expect("read")
        }

        fn copies(&self) -> Vec<String> {
            let there = std::fs::read_dir(&self.backups).expect("the copies");
            let name = |entry: std::io::Result<std::fs::DirEntry>| {
                let name = entry.expect("a copy").file_name();
                name.into_string().expect("a name")
            };
            let mut names: Vec<_> = there.map(name).collect();
            names.sort();
            names
        }
    }

    /// Your yes was for the copies that hold the project, not for those made
    /// after it.
    #[tokio::test]
    async fn a_folder_that_stays_costs_no_copy_made_since() {
        let of = Deleted::new().await;
        forge_testkit::write(&of.backups, "before-schema-7.db", "zebra");
        // In place of the sessions' folder is what can't be opened as one.
        let aside = of.home.path().join("aside");
        std::fs::rename(of.sessions(), &aside).expect("put aside");
        std::fs::write(of.sessions(), "").expect("in the way");

        of.finish("2026-02-01").await.expect("erased");
        assert_eq!(of.copies(), ["daily-2026-02-01.db"]);
        let left = of.left().await;
        assert!(matches!(&*left, [one] if one.erased), "{left:?}");

        let copied = of.host.store.copy_of_day("2026-02-02");
        assert!(copied.expect("copied"));
        forge_testkit::write(&of.backups, "before-schema-99.db", "a later upgrade's");
        let kept = [
            "before-schema-99.db",
            "daily-2026-02-01.db",
            "daily-2026-02-02.db",
        ];
        of.finish("2026-02-03").await.expect("nothing to erase");
        assert_eq!(of.copies(), kept);

        std::fs::remove_file(of.sessions()).expect("out of the way");
        std::fs::rename(&aside, of.sessions()).expect("put back");
        of.finish("2026-02-03").await.expect("finished");
        assert!(!of.sessions().join("card-1").exists());
        assert_eq!(of.left().await, []);
        assert_eq!(of.copies(), kept);
    }

    /// As on a full disk, where they make room for the next try.
    #[tokio::test]
    async fn the_folders_go_though_the_database_cant_be_erased() {
        let of = Deleted::new().await;
        forge_testkit::write(&of.backups, "before-schema-7.db", "zebra");
        // What the new copy is written to first can't be replaced.
        let in_the_way = of.backups.join("daily-2026-02-01.db.new");
        forge_testkit::write(&in_the_way, "a.txt", "");

        of.finish("2026-02-01").await.expect_err("no copy is made");
        assert!(!of.sessions().join("card-1").exists());
        let left = of.left().await;
        assert!(
            matches!(&*left, [one] if !one.erased && one.folders.is_empty()),
            "{left:?}"
        );
        assert!(of.backups.join("before-schema-7.db").exists());

        std::fs::remove_dir_all(&in_the_way).expect("out of the way");
        of.finish("2026-02-01").await.expect("erased");
        assert_eq!(of.copies(), ["daily-2026-02-01.db"]);
        assert_eq!(of.left().await, []);
    }
}
