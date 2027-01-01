//! A workflow's check steps (spec §16.3): forged runs them itself and reads
//! how they ended, never a bot's word. A check runs on the commit its run's
//! branch is at. Its commands are the team's, from the workflow file, but
//! what they run is the bots' code, so they run as a sandboxed bot's
//! commands do, with no secret and no bot's environment, each within the
//! factory's `tool_timeout`. The commit checked is kept with the attempt,
//! and the worktree is put back to it after, so what the commands left
//! behind is nobody's work.
//!
//! The wording check runs nothing: it reads the branch's diff and the
//! factory's glossary ([`wording`]). A regression proof runs its commands
//! three times, on the base without the new test and with it, then on the
//! head ([`proof`]).
//!
//! A check is no run: it runs beside the looks, and forged keeps which
//! workflow runs have one under way ([`Daemon::checks`]). One a stopped
//! forged cut off runs again, as the same attempt.

mod proof;
mod wording;

use super::work;
use crate::checks::{Checking, Ran, Reach, end_of};
use crate::daemon::Daemon;
use crate::git::step;
use crate::host::FactoryHost;
use crate::worktrees;
use forge_core::workflow::{Check, WorkflowStatus};
use forge_store::workflow_runs::{self, Ended, WorkflowRun};
use forge_store::{StoreError, Tx};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, MutexGuard, PoisonError};
use tokio_util::sync::CancellationToken;

/// A check to run: attempt `attempt` at the step `key` of `run`.
#[derive(Debug, Clone)]
pub struct Job {
    pub run: WorkflowRun,
    pub key: String,
    pub attempt: u32,
    pub check: Check,
    /// The steps it needs: a regression proof's new test is their work.
    pub needs: Vec<String>,
}

/// How a check ended.
enum Checked {
    Passed(Value),
    /// What its commands said: the bots' code wrote it.
    Failed(String),
    /// Forged couldn't run it, which no attempt mends: the run asks you.
    Broken(String),
}

/// The workflow runs with a check under way, and what stops each.
pub fn under_way(daemon: &Daemon) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
    daemon.checks.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Stop the check under way in the workflow run `id`, if one is: you
/// cancelled the run, which ended its attempt.
pub fn stop(daemon: &Daemon, id: &str) {
    if let Some(stop) = under_way(daemon).get(id) {
        stop.cancel();
    }
}

/// A check under way, until it's dropped: when its end is kept, or it's
/// given up.
struct UnderWay {
    daemon: Arc<Daemon>,
    id: String,
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        under_way(&self.daemon).remove(&self.id);
        self.daemon.workflows.notify_one();
    }
}

/// Run `job` beside the looks; its attempt ends when it does, and the run
/// goes on. A check that was stopped ends nothing: its run was cancelled,
/// which ended the attempt, or forged is stopping, and runs it again when
/// it starts.
pub fn spawn(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, job: Job) {
    let (stop, id) = (CancellationToken::new(), job.run.id.clone());
    under_way(daemon).insert(id.clone(), stop.clone());
    let (d, host) = (Arc::clone(daemon), Arc::clone(host));
    daemon.in_background(async move {
        // A look in between sees it under way until its end is kept.
        let _under_way = UnderWay {
            daemon: Arc::clone(&d),
            id: id.clone(),
        };
        // It may have been claimed just before a pause and handed to us
        // after the pause's suspension scan. Leave its attempt unfinished,
        // as on shutdown; the next unpaused look takes it up.
        match host
            .store
            .read({
                let project = job.run.project.clone();
                move |c| forge_store::pause::may_start(c, &project)
            })
            .await
        {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => {
                tracing::error!(workflow_run = %id, error = %e, "check admission couldn't be read");
                return;
            }
        }
        let checked = run(&d, &host, &job, &stop).await;
        if stop.is_cancelled() {
            return;
        }
        let ids = Arc::clone(&d.ids);
        let ended = host
            .write(d.now_ms(), move |tx| end(tx, &*ids, &job, &checked))
            .await;
        if let Err(e) = ended {
            tracing::error!(workflow_run = %id, error = %e, "a check's end wasn't kept");
        }
    });
}

fn end(
    tx: &mut Tx<'_>,
    ids: &dyn forge_core::IdGen,
    job: &Job,
    checked: &Checked,
) -> Result<(), StoreError> {
    let (run, key, attempt) = (&job.run, job.key.as_str(), job.attempt);
    match checked {
        Checked::Passed(outputs) => {
            workflow_runs::end_attempt(tx, run, key, attempt, Ended::Passed(outputs))
        }
        Checked::Failed(said) => {
            workflow_runs::end_attempt(tx, run, key, attempt, Ended::Failed(said))
        }
        Checked::Broken(why) => {
            workflow_runs::end_attempt(tx, run, key, attempt, Ended::Failed(why))?;
            let now = workflow_runs::get(tx.conn(), &run.id)?;
            if now.is_some_and(|r| r.status == WorkflowStatus::Running) {
                super::pause(
                    tx,
                    ids,
                    run,
                    &format!("step `{key}` couldn't be checked: {why}"),
                )?;
            }
            Ok(())
        }
    }
}

async fn run(daemon: &Daemon, host: &FactoryHost, job: &Job, stop: &CancellationToken) -> Checked {
    let at = match pinned(daemon, job).await {
        Ok(at) => at,
        Err(broken) => return broken,
    };
    match &job.check {
        Check::Tests { commands } => tested(daemon, host, job, &at, commands, stop).await,
        Check::GlossaryLint => wording::check(&host.path, &at, job.run.base_sha.as_deref()).await,
        Check::RegressionProof { commands } => {
            proof::proved(daemon, host, job, &at, commands.as_deref(), stop).await
        }
        Check::PermissionFixtures => Checked::Broken("forged can't run this check yet".into()),
    }
}

/// The run's worktree, on its branch, and the commit it's at: what a check
/// checks.
struct Pinned<'a> {
    top: &'a Path,
    git_env: Vec<(String, String)>,
    commit: String,
}

async fn pinned<'a>(daemon: &Daemon, job: &'a Job) -> Result<Pinned<'a>, Checked> {
    let (Some(top), Some(branch)) = (job.run.worktree_path.as_deref(), job.run.branch.as_deref())
    else {
        return Err(Checked::Broken("the run has no worktree".into()));
    };
    let top = Path::new(top);
    if !top.is_dir() {
        let why = format!("its worktree `{}` is gone", top.display());
        return Err(Checked::Broken(why));
    }
    let git_env = worktrees::wall(daemon, top).await;
    step::on(top, &git_env, branch)
        .await
        .map_err(Checked::Broken)?;
    let commit = step::tip(top, &git_env)
        .await
        .map_err(|e| Checked::Broken(format!("its worktree's commit can't be read: {e}")))?;
    Ok(Pinned {
        top,
        git_env,
        commit,
    })
}

/// Run a `tests` check's commands on the pinned commit, and put the
/// worktree back to it after.
async fn tested(
    daemon: &Daemon,
    host: &FactoryHost,
    job: &Job,
    at: &Pinned<'_>,
    commands: &[String],
    stop: &CancellationToken,
) -> Checked {
    let (top, git_env, pin) = (at.top, &at.git_env, &at.commit);
    // It runs on the commit and nothing else: a check cut off left what
    // it wrote.
    if let Err(e) = step::restore(top, git_env, pin).await {
        return Checked::Broken(format!("its worktree can't be put to {pin}: {e}"));
    }
    let checking = Checking {
        daemon,
        host,
        top,
        reach: Reach::Worktree,
        env: &[],
        snapshots: &job.snapshots(),
        stop,
    };
    let ran = match checking.ran(commands, "").await {
        Ok(ran) => ran,
        Err(planted) => return Checked::Broken(planted),
    };
    if let Err(e) = step::restore(top, git_env, pin).await {
        return Checked::Broken(format!("its worktree can't be put back to {pin}: {e}"));
    }
    match ran {
        Ran::Unrun(why) => Checked::Broken(why),
        Ran::Unpassed(failed) => Checked::Failed(end_of(&failed.said)),
        Ran::Passed => Checked::Passed(json!({
            "summary": format!("`{}` passed at {pin}.", commands.join("`, `")),
            "commit": pin,
        })),
    }
}

impl Job {
    /// What the names of its commands' snapshots start with.
    fn snapshots(&self) -> String {
        format!("{}-{}-{}", self.run.id, self.key, self.attempt)
    }
}
