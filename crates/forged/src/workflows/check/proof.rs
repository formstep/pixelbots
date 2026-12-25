//! The regression proof (spec §16.3, Appendix B's heal-incident, ADR 20):
//! the new test must fail on the commit the run's branch started from and
//! pass on the one it's at. The new test is what the steps the check needs
//! committed. forged runs the team's commands three times in the run's
//! worktree, sandboxed as a `tests` check's are:
//!
//! 1. on the base alone, where they must pass: a base that fails without
//!    the new test would make any test look like a proof;
//! 2. on the base with the new test's files as the head has them, where
//!    they must fail, with an exit code that isn't zero;
//! 3. on the head, where they must pass.
//!
//! The base runs move no ref: the worktree's files are put at the base and
//! the branch stays at the head, so a forged stopped in between finds it
//! there and runs the same attempt again. The worktree is put back to the
//! head after. A run that timed out, was stopped or couldn't start says
//! nothing of the test: the check can't be done, and the run asks you.

use super::{Checked, Job, Pinned, work};
use crate::checks::{Checking, Ran, Reach, Unpassed, end_of};
use crate::daemon::Daemon;
use crate::git::step;
use crate::host::FactoryHost;
use crate::runner::Ending;
use forge_core::workflow::AttemptStatus;
use forge_store::workflow_runs;
use serde_json::json;
use std::collections::{BTreeSet, HashSet};
use std::fmt::Write as _;
use tokio_util::sync::CancellationToken;

pub(super) async fn proved(
    daemon: &Daemon,
    host: &FactoryHost,
    job: &Job,
    at: &Pinned<'_>,
    commands: Option<&[String]>,
    stop: &CancellationToken,
) -> Checked {
    let Some(commands) = commands.filter(|c| !c.is_empty()) else {
        return Checked::Broken("it names no `commands` to run the new test with".into());
    };
    if job.needs.is_empty() {
        return Checked::Broken(
            "it needs no step, so no step's work is its new test: name the step that writes \
             it in `needs`"
                .into(),
        );
    }
    let Some(base) = job.run.base_sha.as_deref() else {
        return Checked::Broken("the run has no commit its branch started at".into());
    };
    let head = at.commit.as_str();
    let test = match new_test(host, job, at, base).await {
        Ok(test) => test,
        Err(broken) => return broken,
    };
    if test.is_empty() {
        let needs = job.needs.join("`, `");
        return Checked::Failed(format!(
            "No new test: the work of `{needs}` changed no file that differs from {base} to \
             {head}. Write the regression test in a file, so the check can run it on the base."
        ));
    }
    let checking = Checking {
        daemon,
        host,
        top: at.top,
        reach: Reach::Worktree,
        env: &[],
        snapshots: &job.snapshots(),
        stop,
    };
    let proved = match three(&checking, commands, at, base, &test).await {
        Ok(proved) => proved,
        Err(planted) => return Checked::Broken(planted),
    };
    if let Err(e) = step::restore(at.top, &at.git_env, head).await {
        return Checked::Broken(format!("its worktree can't be put back to {head}: {e}"));
    }
    proved
}

/// The new test: of the paths that differ from `base` to the head, those
/// the work of each passed attempt of the steps `job` needs changed. Every
/// attempt's, not only the newest's: after a `retry:fix`, the test may be
/// in an earlier one.
async fn new_test(
    host: &FactoryHost,
    job: &Job,
    at: &Pinned<'_>,
    base: &str,
) -> Result<Vec<String>, Checked> {
    let id = job.run.id.clone();
    let attempts = host
        .store
        .read(move |c| workflow_runs::attempts(c, &id))
        .await
        .map_err(|e| Checked::Broken(format!("the run's steps can't be read: {e}")))?;
    let mut touched = BTreeSet::new();
    let needed = attempts
        .iter()
        .filter(|a| a.status == AttemptStatus::Passed && job.needs.contains(&a.step));
    for attempt in needed {
        let Some(work) = work::landed(attempt) else {
            continue;
        };
        let paths = step::changed(at.top, &at.git_env, &work.parent, &work.sha)
            .await
            .map_err(|e| {
                Checked::Broken(format!("step `{}`'s work can't be read: {e}", attempt.step))
            })?;
        touched.extend(paths);
    }
    let differ: HashSet<String> = step::changed(at.top, &at.git_env, base, &at.commit)
        .await
        .map_err(|e| Checked::Broken(format!("the branch's work can't be read: {e}")))?
        .into_iter()
        .collect();
    Ok(touched.into_iter().filter(|p| differ.contains(p)).collect())
}

/// The three runs, each on the worktree as its run needs it; the outer
/// error is what the commands planted that couldn't be taken out, after
/// which forged's git mustn't run there.
async fn three(
    checking: &Checking<'_>,
    commands: &[String],
    at: &Pinned<'_>,
    base: &str,
    test: &[String],
) -> Result<Checked, String> {
    let (top, env, head) = (at.top, &at.git_env, at.commit.as_str());
    let shown = named(test);

    if let Err(e) = step::put_files(top, env, base).await {
        return Ok(Checked::Broken(format!(
            "its worktree can't be put to the base {base}: {e}"
        )));
    }
    match checking.ran(commands, "-base").await? {
        Ran::Passed => {}
        Ran::Unrun(why) => return Ok(Checked::Broken(why)),
        Ran::Unpassed(u) => {
            return Ok(Checked::Broken(format!(
                "on the base {base} without the new test, {}: they must pass there, or the new \
                 test failing there shows nothing. Its commands should run the regression \
                 tests, which pass without a new one",
                ended(&u)
            )));
        }
    }

    let with_test = async {
        step::put_files(top, env, base).await?;
        step::bring(top, env, head, test).await
    };
    if let Err(e) = with_test.await {
        return Ok(Checked::Broken(format!(
            "the new test can't be put on the base {base}: {e}"
        )));
    }
    match checking.ran(commands, "-test").await? {
        Ran::Unrun(why) => return Ok(Checked::Broken(why)),
        Ran::Passed => {
            return Ok(Checked::Failed(format!(
                "The new test ({shown}) passes on the base {base}, without the fix: it doesn't \
                 show what the fix mends. If it's in a file the fix also changed, the fix came \
                 with it onto the base: put the regression test in a file of its own."
            )));
        }
        Ran::Unpassed(Unpassed {
            ending: Some(Ending::Exited(code)),
            ..
        }) if code != 0 => {}
        Ran::Unpassed(u) => {
            return Ok(Checked::Broken(format!(
                "on the base {base} with the new test, {}: no exit code says the test failed",
                ended(&u)
            )));
        }
    }

    if let Err(e) = step::restore(top, env, head).await {
        return Ok(Checked::Broken(format!(
            "its worktree can't be put to the head {head}: {e}"
        )));
    }
    Ok(match checking.ran(commands, "-head").await? {
        Ran::Unrun(why) => Checked::Broken(why),
        Ran::Passed => Checked::Passed(json!({
            "summary": format!(
                "The new test ({shown}) fails on the base {base} and passes on the head {head}."
            ),
            "commit": head,
            "base": base,
            "test": shown,
        })),
        Ran::Unpassed(Unpassed {
            ending: Some(Ending::Exited(_) | Ending::Signalled(_)),
            said,
            ..
        }) => Checked::Failed(format!(
            "The new test fails on the head {head}, with the fix; it failed on the base {base} \
             as it should.\n{}",
            end_of(&said)
        )),
        Ran::Unpassed(u) => Checked::Broken(format!("on the head {head}, {}", ended(&u))),
    })
}

/// The most paths of the new test a text names.
const MOST_NAMED: usize = 50;

/// The new test's paths, in a text: at most [`MOST_NAMED`].
fn named(test: &[String]) -> String {
    let mut shown = format!("`{}`", test[..test.len().min(MOST_NAMED)].join("`, `"));
    if let Some(more) = test.len().checked_sub(MOST_NAMED).filter(|n| *n > 0) {
        let _ = write!(shown, " and {more} more");
    }
    shown
}

/// How a command that didn't pass ended, in words: never what it said,
/// which the bots' code wrote.
fn ended(u: &Unpassed) -> String {
    match u.ending {
        Some(Ending::Exited(code)) => format!("a command exited with code {code}"),
        Some(Ending::Signalled(signal)) => format!("a command was killed by signal {signal}"),
        Some(Ending::TimedOut(_)) => {
            "a command ran longer than the factory's `tool_timeout`".into()
        }
        Some(Ending::Stopped) => "the check was stopped".into(),
        None => "a command couldn't start".into(),
    }
}
