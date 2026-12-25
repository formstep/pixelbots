//! The worktrees runs work in (spec §7.1): an automated run gets a snapshot
//! of a commit, in a folder of its own in Forge's data folder, so nothing
//! you do in your checkout changes what it reads, and nothing it does
//! reaches your checkout. A card gets a copy on a branch of its own, in a
//! folder named by the card ([`copies`]), and so does a workflow run that's
//! on none, in one named by the workflow run, which its steps share.
//!
//! Forge's git makes and removes them with the settings it forces on bots'
//! commands: no hook and no filter the project's config names runs.

use crate::copies;
use crate::daemon::Daemon;
use crate::git::{self, worktree::Checkout};
use crate::host::FactoryHost;
use crate::platform::lock::create_private_dir;
use crate::platform::login_env;
use crate::platform::sandbox::{Plants, planted, walled};
use forge_core::permissions::Hooks;
use forge_store::{StoreError, runs, workflow_runs};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

/// How long a worktree stays that no run works in: one that couldn't be
/// removed as its run ended, or whose run nobody knows of.
const ORPHAN_STAYS_MS: i64 = 7 * 24 * 3600 * 1000;

/// How long [`making_ended`] waits, as long as Forge's own git may take, and
/// how often it looks.
const ENDS_WITHIN: Duration = Duration::from_secs(120);
const LOOK_AGAIN: Duration = Duration::from_millis(100);

/// The folder the worktrees of `host`'s runs are in.
pub fn folder(daemon: &Daemon, host: &FactoryHost) -> PathBuf {
    daemon.factory_dir(&host.id).join("worktrees")
}

/// Where the worktree of the run `run_id` is, or will be.
pub fn of_run(daemon: &Daemon, host: &FactoryHost, run_id: &str) -> PathBuf {
    folder(daemon, host).join(run_id)
}

/// The environment of Forge's own git commands in `dir`.
pub async fn git_env(daemon: &Daemon, dir: &Path) -> Vec<(String, String)> {
    let base = login_env::for_command(&*daemon.login_env().await, &[]);
    git::safe_env(dir, &base, Hooks::Off).await
}

/// The environment of Forge's git in the worktree `top`, walled (ADR 11): a
/// bot's commands wrote there.
pub async fn wall(daemon: &Daemon, top: &Path) -> Vec<(String, String)> {
    let mut base = login_env::for_command(&*daemon.login_env().await, &[]);
    base.push(walled::mark(top, &daemon.cfg.data_dir));
    git::safe_env(top, &base, Hooks::Off).await
}

/// Make the snapshot a run works in at `at`: the files of `project` at
/// `commit`, or at its newest commit, on no branch. One that's there
/// already is the run's from before it stopped; one left half made, by a
/// git or a forged that was stopped as it made it, is made again: its run
/// changed nothing in it.
pub async fn snapshot(
    daemon: &Daemon,
    host: &FactoryHost,
    project: &Path,
    commit: Option<&str>,
    at: &Path,
) -> Result<(), String> {
    if plants_of(daemon, at).is_some_and(|(real, quarantine)| Plants::were_kept(&real, &quarantine))
    {
        return Ok(());
    }
    clear(daemon, host, at).await;
    let worktrees = at.parent().ok_or("a worktree has a folder")?;
    create_private_dir(worktrees).map_err(|e| format!("{}: {e}", worktrees.display()))?;
    let env = git_env(daemon, project).await;
    let commit = Checkout::Commit(commit.unwrap_or("HEAD"));
    git::worktree::add(project, &env, at, commit).await?;
    made(daemon, at).await;
    Ok(())
}

/// Make a copy of `project` at `at` on a branch of its own, for a card or a
/// workflow run without one, whose runs share it (spec §7.1); the sha of
/// the commit it's at.
pub async fn copy(
    daemon: &Daemon,
    project: &Path,
    at: &Path,
    checkout: Checkout<'_>,
) -> Result<String, String> {
    let worktrees = at.parent().ok_or("a worktree has a folder")?;
    create_private_dir(worktrees).map_err(|e| format!("{}: {e}", worktrees.display()))?;
    let env = git_env(daemon, project).await;
    let sha = git::worktree::add(project, &env, at, checkout).await?;
    made(daemon, at).await;
    Ok(sha)
}

/// The worktree at `at` was just made: what's in it now is the project's,
/// and what a bot's command adds that git would obey is new, in this run
/// and any later one here.
pub async fn made(daemon: &Daemon, at: &Path) {
    if let Some((at, quarantine)) = plants_of(daemon, at) {
        let _ = tokio::task::spawn_blocking(move || Plants::made(&at, &quarantine)).await;
    }
}

/// The real path of the worktree `at` and Forge's quarantine folder, as
/// the sandbox names them ([`Plants`]).
fn plants_of(daemon: &Daemon, at: &Path) -> Option<(PathBuf, PathBuf)> {
    // Both already real paths, found as forged started: not again, through
    // links a bot may have put above them.
    let _ = at.symlink_metadata().ok()?;
    Some((at.to_path_buf(), planted::folder(&daemon.cfg.data_dir)))
}

/// The worktree `at`, whose real path and quarantine folder are `kept`, is
/// gone: what Forge kept of it goes too.
fn forget(at: &Path, kept: Option<(PathBuf, PathBuf)>) {
    if let Some((real, quarantine)) = kept
        && !at.exists()
    {
        Plants::forget(&real, &quarantine);
    }
}

/// Remove the worktree at `at`, if it's there: its run has ended. What the
/// repository keeps of it goes too, its folder linked still or not.
pub async fn remove(daemon: &Daemon, host: &FactoryHost, at: &Path) {
    if at.symlink_metadata().is_err() {
        return;
    }
    let kept = plants_of(daemon, at);
    if let Err(e) = git::worktree::remove(host.local.once_worked_in(), at).await {
        tracing::warn!(worktree = %at.display(), error = %e, "a worktree wasn't removed");
    }
    forget(at, kept);
}

/// Remove what a stopped forged left at `at` of a worktree it made or
/// removed; whether it's gone.
pub async fn clear(daemon: &Daemon, host: &FactoryHost, at: &Path) -> bool {
    if !making_ended(at).await {
        return false;
    }
    remove(daemon, host, at).await;
    at.symlink_metadata().is_err()
}

/// Wait for the git a stopped forged had started to make a worktree at `at`,
/// if it still runs: it writes there, and would remove what's made there
/// next. Whether it ended.
pub async fn making_ended(at: &Path) -> bool {
    let ended = async {
        while git::worktree::is_made_now(at) {
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    };
    tokio::time::timeout(ENDS_WITHIN, ended).await.is_ok()
}

/// Remove the worktrees of `host`'s runs that have been nobody's for
/// [`ORPHAN_STAYS_MS`], and the copies of its cards that nothing ran in for
/// as long.
pub async fn sweep(daemon: &Daemon, host: &FactoryHost) -> Result<(), StoreError> {
    copies::gone::sweep(daemon, host, ORPHAN_STAYS_MS).await?;
    let Ok(entries) = std::fs::read_dir(folder(daemon, host)) else {
        return Ok(()); // none was ever made
    };
    for entry in entries.flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        // A card's copy is no run's.
        if id.starts_with(copies::gone::NAMED) {
            continue;
        }
        let (run, workflow) = host
            .store
            .read(move |c| Ok((runs::get(c, &id)?, workflow_runs::get(c, &id)?)))
            .await?;
        if run.as_ref().is_some_and(|r| !r.status.is_terminal())
            || workflow.as_ref().is_some_and(|w| !w.status.is_over())
        {
            continue;
        }
        let ended = run.and_then(|r| r.finished_at_ms);
        let ended = ended.or_else(|| workflow.and_then(|w| w.ended_at_ms));
        let since = ended.or_else(|| changed_at(&entry)).unwrap_or(0);
        if daemon.now_ms() - since < ORPHAN_STAYS_MS {
            continue;
        }
        remove(daemon, host, &entry.path()).await;
    }
    Ok(())
}

/// When the folder `entry` last changed, in milliseconds since 1970.
fn changed_at(entry: &std::fs::DirEntry) -> Option<i64> {
    let changed = entry.metadata().ok()?.modified().ok()?;
    let since = changed.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}
