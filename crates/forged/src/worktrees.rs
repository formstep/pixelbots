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
use crate::platform::lock::create_private_dir;
use crate::platform::login_env;
use forge_core::permissions::Hooks;
use std::path::{Path, PathBuf};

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
/// already is the run's from before it stopped.
pub async fn snapshot(
    daemon: &Daemon,
    project: &Path,
    commit: Option<&str>,
    at: &Path,
) -> Result<(), String> {
    if at.join(".git").exists() {
        return Ok(());
    }
    let worktrees = at.parent().ok_or("a worktree has a folder")?;
    create_private_dir(worktrees).map_err(|e| format!("{}: {e}", worktrees.display()))?;
    let env = git_env(daemon, project).await;
    git::worktree::add(project, &env, at, commit.unwrap_or("HEAD")).await
}

/// Remove a run's worktree, if it has one: its run has ended.
pub async fn remove(daemon: &Daemon, project: &Path, at: &Path) {
    if !at.exists() {
        return;
    }
    let env = git_env(daemon, project).await;
    if let Err(e) = git::worktree::remove(project, &env, at).await {
        tracing::warn!(worktree = %at.display(), error = %e, "a worktree wasn't removed");
    }
}
