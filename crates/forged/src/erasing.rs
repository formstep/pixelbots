//! What's left on this Mac of a project you deleted (ADR 71): the folders
//! of its runs' sessions and copies, and what the database's file and the
//! older copies of it still hold. Its rows are gone by then, and a forged
//! that stopped before the rest was goes on when it's started.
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
    if left.is_empty() {
        return Ok(());
    }
    // First, whatever becomes of the folders: most of its words are here.
    host.store.erase_deleted(day).await?;
    for deleted in left {
        if folders(daemon, host, &deleted).await {
            let finished = move |tx: &mut Tx<'_>| deleting::finished(tx, deleted.id);
            host.write(daemon.now_ms(), finished).await?;
            tracing::info!(factory = %host.id, "nothing is left of a deleted project");
        }
    }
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
