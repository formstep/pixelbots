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
use crate::daemon::Daemon;
use crate::git::step;
use crate::host::FactoryHost;
use crate::platform::login_env;
use crate::platform::sandbox::Sandbox;
use crate::runner::{self, Ending};
use crate::tools::{self, CommandArgs};
use crate::workspace::Workspace;
use crate::worktrees;
use forge_core::budget::Limits;
use forge_core::permissions::Hooks;
use forge_core::workflow::{Check, WorkflowStatus};
use forge_store::workflow_runs::{self, Ended, WorkflowRun};
use forge_store::{StoreError, Tx};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// What a check's commands said, kept: the end of it, where a test run
/// says what failed.
const MOST_SAID: usize = 8_000;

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
        job,
        top,
        commands,
        stop,
    };
    let ran = match checking.ran("").await {
        Ok(ran) => ran,
        Err(planted) => return planted,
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

/// A check's commands, to run in its run's worktree.
struct Checking<'a> {
    daemon: &'a Daemon,
    host: &'a FactoryHost,
    job: &'a Job,
    top: &'a Path,
    commands: &'a [String],
    stop: &'a CancellationToken,
}

/// How a check's commands ran on the worktree as it was.
enum Ran {
    /// Each exited 0.
    Passed,
    /// One didn't, and the rest weren't run.
    Unpassed(Unpassed),
    /// They couldn't be run, and why: the check can't be done.
    Unrun(String),
}

/// How the first of a check's commands that didn't pass ended.
struct Unpassed {
    /// How it ended; `None` if it couldn't start.
    ending: Option<Ending>,
    /// What it said, as the model would be told it.
    said: String,
}

impl Checking<'_> {
    /// Run the commands in order, sandboxed, on the worktree as it is, until
    /// one doesn't pass, then take out what they planted. `pass` tells this
    /// run's snapshots from another's of the same attempt.
    ///
    /// The error is what they planted that couldn't be taken out: forged's
    /// git mustn't run in the worktree then, which is left as it is, and
    /// the check can't be done.
    async fn ran(&self, pass: &str) -> Result<Ran, Checked> {
        let (daemon, host) = (self.daemon, self.host);
        let folder = worktrees::folder(daemon, host);
        let ws = match Workspace::worktree(self.top, &folder, &host.path, &daemon.cfg.data_dir) {
            Ok(ws) => ws,
            Err(e) => return Ok(Ran::Unrun(format!("its worktree can't be used: {e}"))),
        };
        let folders: Vec<_> = host.local.folders().into_iter().map(|f| f.path).collect();
        let sandbox = match ws.sandbox(&folders) {
            Ok(sandbox) => sandbox,
            Err(e) => {
                return Ok(Ran::Unrun(format!(
                    "its commands can't run in a sandbox: {e}"
                )));
            }
        };
        // What the commands plant is taken out against what was there
        // before the first, even if a process of one outlived it.
        let plants = sandbox.plants();
        let sandbox = sandbox.keeping(Arc::clone(&plants));
        let ran = self.each(&ws, sandbox, pass).await;
        match runner::take_out(Some(&plants)).await {
            Some(Err(told)) => Err(Checked::Broken(format!(
                "its worktree can't be put back: {told}"
            ))),
            _ => Ok(ran),
        }
    }

    /// Run each command in `ws`, in `sandbox`, until one doesn't pass.
    async fn each(&self, ws: &Workspace, sandbox: Sandbox, pass: &str) -> Ran {
        let (daemon, host, job) = (self.daemon, self.host, self.job);
        let loaded = match host.loaded() {
            Ok(loaded) => loaded,
            Err(e) => return Ran::Unrun(format!("the factory can't be read: {e}")),
        };
        let timeout = Duration::from_millis(Limits::check_timeout_ms(&loaded.factory));
        let secrets = crate::redaction::for_factory(daemon, host).await;
        let env = login_env::for_command(&*daemon.login_env().await, &[]);
        for (i, command) in self.commands.iter().enumerate() {
            let args = CommandArgs {
                command: command.clone(),
                reason: None,
                cwd: None,
            };
            let prepared = match tools::command::prepare(&args, ws, &secrets) {
                Ok((prepared, None)) => prepared,
                Ok((_, Some(_))) => {
                    return Ran::Unrun(format!(
                        "`{command}` drives the browser, which a check can't"
                    ));
                }
                // The line is the team's, from the workflow file.
                Err(said) => return Ran::Unrun(said),
            };
            let cx = tools::command::Context {
                workspace: ws,
                env: env.clone(),
                sandbox: Some(sandbox.clone()),
                timeout,
                stop: self.stop.clone(),
                hooks: Hooks::Off,
                snapshot_prefix: format!("{}-{}-{}{pass}-{i}", job.run.id, job.key, job.attempt),
                secrets: secrets.clone(),
                granted: Vec::new(),
            };
            return Ran::Unpassed(match tools::command::ran(&prepared, cx).await {
                Ok(ran) if ran.ending == Ending::Exited(0) => continue,
                Ok(ran) => Unpassed {
                    ending: Some(ran.ending),
                    said: ran.outcome.text,
                },
                Err(refused) => Unpassed {
                    ending: None,
                    said: refused.text,
                },
            });
        }
        Ran::Passed
    }
}

/// The last [`MOST_SAID`] bytes of `text`, cut where a character starts.
fn end_of(text: &str) -> String {
    let mut from = text.len().saturating_sub(MOST_SAID);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let cut = if from > 0 { "…\n" } else { "" };
    format!("{cut}{}", &text[from..])
}
