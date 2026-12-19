//! A step's work on its workflow run's branch, committed by forged (ADR
//! 14). The commit is written before a look, outside the store's
//! transaction, as git is; the look records it as the step's run's move
//! with the attempt that passed; then the branch moves. A forged stopped
//! before the branch moved moves it on its next look.

use crate::daemon::Daemon;
use crate::git::{self, step};
use crate::host::FactoryHost;
use crate::platform::login_env;
use crate::platform::sandbox::walled;
use forge_core::permissions::Hooks;
use forge_core::workflow::AttemptStatus;
use forge_store::StoreError;
use forge_store::Tx;
use forge_store::run_moves::{self, Move};
use forge_store::runs::Run;
use forge_store::workflow_runs::{self, Attempt, WorkflowRun};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub use step::Work;

/// The commits written for the steps whose runs completed, by workflow
/// run: none if nothing changed, or why it couldn't be written.
pub type Written = HashMap<String, Result<Option<Work>, String>>;

/// Before a look at `running`: move each branch a stopped forged left
/// behind the step that last passed, and write the commit of each step
/// whose run has completed.
pub async fn prepare(
    daemon: &Daemon,
    host: &FactoryHost,
    running: &[WorkflowRun],
) -> Result<Written, StoreError> {
    let mut written = Written::new();
    for run in running {
        let (Some(top), Some(branch)) = (run.worktree_path.as_deref(), run.branch.as_deref())
        else {
            continue;
        };
        let id = run.id.clone();
        let (attempts, last_run) = host
            .store
            .read(move |c| {
                let attempts = workflow_runs::attempts(c, &id)?;
                let last = attempts.last().and_then(|a| a.run_id.clone());
                let last = last.map(|id| forge_store::runs::get(c, &id)).transpose()?;
                Ok((attempts, last.flatten()))
            })
            .await?;
        let (top, env) = (Path::new(top), wall(daemon, Path::new(top)).await);
        if let Some(work) = attempts.last().and_then(landed) {
            land(top, &env, &work).await;
        }
        let completed = attempts.last().zip(last_run).filter(|(a, r)| {
            a.status == AttemptStatus::Running && r.status == forge_core::run::RunStatus::Completed
        });
        if let Some((attempt, step_run)) = completed {
            let message = message(run, attempt, &step_run);
            let said = step::Said {
                bot: &step_run.bot,
                message: &message,
            };
            written.insert(run.id.clone(), step::commit(top, &env, branch, said).await);
        }
    }
    Ok(written)
}

/// Record `work` as the move of `step_run`, the step whose work it is: the
/// outputs of its attempt.
pub fn record(tx: &mut Tx<'_>, step_run: &Run, work: Option<&Work>) -> Result<Value, StoreError> {
    let Some(work) = work else {
        return Ok(Value::Null);
    };
    let moved = Move {
        name: work.branch.clone(),
        sha: work.sha.clone(),
    };
    run_moves::put(tx, &step_run.id, &[moved])?;
    Ok(json!({ "commit": work.sha, "parent": work.parent, "branch": work.branch }))
}

/// Move the branches of what a look recorded.
pub async fn land_all(daemon: &Daemon, landing: Vec<(PathBuf, Work)>) {
    for (top, work) in landing {
        let env = wall(daemon, &top).await;
        land(&top, &env, &work).await;
    }
}

async fn land(top: &Path, env: &[(String, String)], work: &Work) {
    if let Err(e) = step::land(top, env, work).await {
        tracing::error!(worktree = %top.display(), commit = %work.sha, error = %e, "a step's commit isn't on its branch");
    }
}

/// The commit of a step that passed, as its outputs say.
fn landed(attempt: &Attempt) -> Option<Work> {
    let outputs = attempt.outputs.as_ref()?;
    let read = |key: &str| outputs.get("work")?.get(key)?.as_str().map(String::from);
    Some(Work {
        sha: read("commit")?,
        parent: read("parent")?,
        branch: read("branch")?,
    })
}

/// What a step's commit says: which step of which run, and what its bot
/// said last, for people (never trusted: ADR 13).
fn message(run: &WorkflowRun, attempt: &Attempt, step_run: &Run) -> String {
    format!(
        "{} #{}: {}\n\nForge-Workflow: {} #{}\nForge-Step: {} (attempt {})\nForge-Run: {}\nForge-Bot: {}",
        run.workflow,
        run.number,
        attempt.step,
        run.workflow,
        run.number,
        attempt.step,
        attempt.attempt,
        step_run.number,
        step_run.bot
    )
}

/// The environment of Forge's git in the worktree `top`, walled (ADR 11):
/// a bot's commands wrote there.
async fn wall(daemon: &Daemon, top: &Path) -> Vec<(String, String)> {
    let mut base = login_env::for_command(&*daemon.login_env().await, &[]);
    base.push(walled::mark(top, &daemon.cfg.data_dir));
    git::safe_env(top, &base, Hooks::Off).await
}
