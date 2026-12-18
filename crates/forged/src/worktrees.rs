//! The worktrees runs work in (spec §7.1): an automated run gets a snapshot
//! of a commit, in a folder of its own in Forge's data folder, so nothing
//! you do in your checkout changes what it reads, and nothing it does
//! reaches your checkout.
//!
//! Forge's git makes and removes them with the settings it forces on bots'
//! commands: no hook and no filter the project's config names runs.

use crate::daemon::Daemon;
use crate::git;
use crate::host::FactoryHost;
use crate::platform::beneath;
use crate::platform::lock::create_private_dir;
use crate::platform::login_env;
use crate::platform::sandbox::{Plants, planted};
use forge_core::permissions::Hooks;
use forge_store::{StoreError, runs};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// How long a worktree stays that no run works in: one that couldn't be
/// removed as its run ended, or whose run nobody knows of.
const ORPHAN_STAYS_MS: i64 = 7 * 24 * 3600 * 1000;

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

/// Make the snapshot a run works in at `at`: the files of `project` at
/// `commit`, or at its newest commit, on no branch. One that's there
/// already is the run's from before it stopped; one left half made, by a
/// git or a forged that was stopped as it made it, is made again: its run
/// changed nothing in it.
pub async fn snapshot(
    daemon: &Daemon,
    project: &Path,
    commit: Option<&str>,
    at: &Path,
) -> Result<(), String> {
    match plants_of(daemon, at) {
        Some((real, quarantine)) if Plants::were_kept(&real, &quarantine) => return Ok(()),
        Some(_) => remove(daemon, project, at).await,
        None => {}
    }
    let worktrees = at.parent().ok_or("a worktree has a folder")?;
    create_private_dir(worktrees).map_err(|e| format!("{}: {e}", worktrees.display()))?;
    let env = git_env(daemon, project).await;
    git::worktree::add(project, &env, at, commit.unwrap_or("HEAD")).await?;
    // What's in it now is the project's: what a bot's command adds that
    // git would obey is new, in this run and any later one here.
    if let Some((at, quarantine)) = plants_of(daemon, at) {
        let _ = tokio::task::spawn_blocking(move || Plants::made(&at, &quarantine)).await;
    }
    Ok(())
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

/// Remove a run's worktree, if it has one: its run has ended.
pub async fn remove(daemon: &Daemon, project: &Path, at: &Path) {
    if !at.exists() {
        return;
    }
    let kept = plants_of(daemon, at);
    if let Err(e) = git::worktree::remove(project, at).await {
        tracing::warn!(worktree = %at.display(), error = %e, "a worktree wasn't removed");
    }
    forget(at, kept);
}

/// Remove the worktrees of `host`'s runs that have been nobody's for
/// [`ORPHAN_STAYS_MS`].
pub async fn sweep(daemon: &Daemon, host: &FactoryHost) -> Result<(), StoreError> {
    let Ok(entries) = std::fs::read_dir(folder(daemon, host)) else {
        return Ok(()); // none was ever made
    };
    for entry in entries.flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        let run = host.store.read(move |c| runs::get(c, &id)).await?;
        if run.as_ref().is_some_and(|r| !r.status.is_terminal()) {
            continue;
        }
        let ended = run.as_ref().and_then(|r| r.finished_at_ms);
        let since = ended.or_else(|| changed_at(&entry)).unwrap_or(0);
        if daemon.now_ms() - since < ORPHAN_STAYS_MS {
            continue;
        }
        let at = entry.path();
        if let Some(project) = run.and_then(|run| crate::runs::project_of(host, &run)) {
            remove(daemon, &project.path, &at).await;
        }
        // What's no project's worktree any more is only a folder.
        let kept = plants_of(daemon, &at);
        let gone = at.clone();
        let removed = tokio::task::spawn_blocking(move || beneath::remove_at(&gone)).await;
        if let Ok(Err(e)) = removed
            && e != nix::errno::Errno::ENOENT
        {
            tracing::warn!(worktree = %at.display(), error = %beneath::why(e), "a worktree wasn't removed");
        }
        forget(&at, kept);
    }
    Ok(())
}

/// When the folder `entry` last changed, in milliseconds since 1970.
fn changed_at(entry: &std::fs::DirEntry) -> Option<i64> {
    let changed = entry.metadata().ok()?.modified().ok()?;
    let since = changed.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}
