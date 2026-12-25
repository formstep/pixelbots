//! A step's work on its workflow run's branch, committed by forged (ADR
//! 14). The commit is written before a look, outside the store's
//! transaction, as git is; the look records it as the step's run's move
//! with the attempt that passed; the branch takes it before the next look,
//! which goes on from there. So the branch never holds a commit Forge
//! doesn't know as a run's, and a forged stopped in between moves it all
//! the same.

use crate::daemon::Daemon;
use crate::git::{step, worktree::Checkout};
use crate::host::FactoryHost;
use crate::{copies, worktrees};
use forge_core::workflow::AttemptStatus;
use forge_store::StoreError;
use forge_store::Tx;
use forge_store::run_moves::{self, Move};
use forge_store::runs::Run;
use forge_store::workflow_runs::{self, Attempt, WorkflowRun, Worktree};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

pub use step::Work;

/// What was done in the worktrees of the running workflow runs before a
/// look, by workflow run.
#[derive(Debug, Default)]
pub struct Prepared {
    /// The commits written for the steps whose runs completed: none if
    /// nothing changed, or why it couldn't be written.
    pub written: HashMap<String, Result<Option<Work>, String>>,
    /// Why the commit of the step that last passed isn't on its branch.
    pub unlanded: HashMap<String, String>,
    /// Why the worktree of a run that has none yet wasn't made.
    pub unmade: HashMap<String, String>,
}

/// Before a look at `running`: make the worktree of each that works in a
/// branch and has none yet, put on its branch the commit of each step that
/// last passed, and write the commit of each step whose run has completed.
pub async fn prepare(
    daemon: &Daemon,
    host: &FactoryHost,
    running: &[WorkflowRun],
) -> Result<Prepared, StoreError> {
    let mut prepared = Prepared::default();
    for run in running {
        let (Some(top), Some(branch)) = (run.worktree_path.as_deref(), run.branch.as_deref())
        else {
            continue;
        };
        if run.base_sha.is_none() {
            match make(daemon, host, run, top, branch).await {
                Ok(begun) => {
                    let id = run.id.clone();
                    let made = move |tx: &mut Tx<'_>| {
                        let Begun { path, branch, base } = &begun;
                        let worktree = Worktree { path, branch };
                        workflow_runs::set_base(tx, &id, worktree, base)
                    };
                    host.write(daemon.now_ms(), made).await?;
                }
                Err(e) => {
                    let why = format!("its worktree wasn't made: {e}");
                    prepared.unmade.insert(run.id.clone(), why);
                }
            }
            continue;
        }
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
        let env = worktrees::wall(daemon, Path::new(top)).await;
        if let Some((attempt, work)) = attempts.last().and_then(|a| Some((a, landed(a)?))) {
            if let Err(e) = step::land(Path::new(top), &env, &work).await {
                let why = format!("step `{}`'s commit isn't on `{branch}`: {e}", attempt.step);
                prepared.unlanded.insert(run.id.clone(), why);
                continue;
            }
            copies::left::step_landed(daemon, host, top, &work.sha).await?;
        }
        let top = Path::new(top);
        let completed = attempts.last().zip(last_run).filter(|(a, r)| {
            a.status == AttemptStatus::Running && r.status == forge_core::run::RunStatus::Completed
        });
        if let Some((attempt, step_run)) = completed {
            let message = message(run, attempt, &step_run);
            let said = step::Said {
                bot: &step_run.bot,
                message: &message,
            };
            let commit = step::commit(top, &env, branch, said, None).await;
            prepared.written.insert(run.id.clone(), commit);
        }
    }
    Ok(prepared)
}

/// Where a workflow run works, and the commit it starts from there.
#[derive(Debug)]
struct Begun {
    path: String,
    branch: String,
    base: String,
}

/// Find or make the copy `run` works in: its card's, at the commit the
/// card's branch is at; or for a run on no card, or one whose card can have
/// none, one of its own, at `top` on `branch`, from the commit it was
/// started from, or the newest in its project's folder. One of its own that
/// a stopped forged made before it was kept is taken as it is: no step has
/// run in it.
async fn make(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &WorkflowRun,
    top: &str,
    branch: &str,
) -> Result<Begun, String> {
    let its_own = |base| Begun {
        path: top.into(),
        branch: branch.into(),
        base,
    };
    let at = Path::new(top);
    if !worktrees::making_ended(at).await {
        return Err("the git a stopped Forge started is still making it".into());
    }
    if at.is_dir() {
        let env = worktrees::wall(daemon, at).await;
        step::on(at, &env, branch).await?;
        let sha = step::tip(at, &env).await?;
        worktrees::made(daemon, at).await;
        return Ok(its_own(sha));
    }
    let place = host.workplaces().find(&run.project)?;
    let why = || format!("the project `{}` has no folder any more", run.project);
    let folder = place.folder.ok_or_else(why)?;
    if let Some(card) = run.card
        && let Some(copy) = copies::for_workflow(daemon, host, card, &folder).await?
    {
        return Ok(Begun {
            path: copy.path,
            branch: copy.branch,
            base: copy.tip,
        });
    }
    let from = run.inputs.get("commit").and_then(Value::as_str);
    let checkout = Checkout::NewBranch {
        name: branch,
        from: from.unwrap_or("HEAD"),
    };
    let made = worktrees::copy(daemon, &folder.path, at, checkout).await;
    made.map(its_own)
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

/// The commit `run`'s branch is at, as far as its attempts say: the newest
/// step's work forged committed, else the commit it started from.
pub fn tip(run: &WorkflowRun, attempts: &[Attempt]) -> Option<String> {
    attempts
        .iter()
        .rev()
        .filter(|a| a.status == AttemptStatus::Passed)
        .find_map(landed)
        .map(|w| w.sha)
        .or_else(|| run.base_sha.clone())
}

/// The commit of a step that passed, as its outputs say.
pub(super) fn landed(attempt: &Attempt) -> Option<Work> {
    let outputs = attempt.outputs.as_ref()?;
    let read = |key: &str| outputs.get("work")?.get(key)?.as_str().map(String::from);
    Some(Work {
        sha: read("commit")?,
        parent: read("parent")?,
        branch: read("branch")?,
    })
}

/// What a step's commit says: which step of which workflow run, and which
/// run and bot did it, for people (never trusted: ADR 13).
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
