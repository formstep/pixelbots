//! Worktrees left behind (spec §7.1): forged's sweep, as it starts and
//! once a day, removes a worktree nobody works in once it's been so for
//! a week. A workflow run's worktree stays while the run goes on or
//! waits, however old, and a week after it ends; the run's branch stays.
//! A folder no run knows of goes a week after it last changed.

use crate::automations::MANY_LOOKS;
use crate::gates::at_the_gate;
use crate::harness::{Daemon, git};
use crate::workflows::until;
use forge_proto::{WorkflowRunParams, WorkflowStatus, method};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const WEEK_AND_A_DAY_MS: i64 = 8 * 24 * 3600 * 1000;

/// The worktree of the project's workflow run.
fn worktree(project: &Path) -> PathBuf {
    let listed = git(project, &["worktree", "list", "--porcelain"]);
    let mut at = listed.lines().filter_map(|l| l.strip_prefix("worktree "));
    at.find(|p| p.contains("/worktrees/"))
        .expect("its worktree")
        .into()
}

/// Make `folder`'s last change a year ago.
fn aged(folder: &Path) {
    let touched = std::process::Command::new("touch")
        .args(["-t", "202501010000"])
        .arg(folder)
        .status()
        .expect("touch");
    assert!(touched.success());
}

/// Wait until `folder` is gone; whether it went.
async fn goes(folder: &Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while folder.exists() {
        if Instant::now() > deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    true
}

/// The run's end, moved `ms` back.
async fn ended_before(d: &Daemon, ms: i64) {
    let back = move |tx: &mut forge_store::Tx<'_>| {
        let sql = "UPDATE workflow_runs SET ended_at = ended_at - ?1";
        tx.conn().execute(sql, [ms])?;
        Ok(())
    };
    d.store().write(0, back).await.expect("moved back");
}

/// Waiting at a gate, its worktree stays however old; cancelled, it stays
/// a week; a week after, the sweep a start runs takes it, and a stray
/// folder unchanged for a week, but not the run's branch or a new folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_runs_worktree_goes_a_week_after_the_run_ends() {
    let turns = vec![forge_llm::FakeTurn::text("Built.")];
    let (mut d, dir, _) = at_the_gate(turns).await;
    let at = worktree(dir.path());
    let folder = at.parent().expect("the worktrees' folder").to_path_buf();

    // Waiting, however old: it stays.
    d.stop().await;
    aged(&at);
    d.restart().await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(at.is_dir(), "a waiting run's worktree stays");

    let client = d.client().await;
    let params = WorkflowRunParams {
        factory: None,
        number: 1,
    };
    let _: forge_proto::WorkflowRunInfo = client
        .call(method::WORKFLOW_CANCEL, params)
        .await
        .expect("cancelled");
    until(&client, 1, WorkflowStatus::Cancelled).await;
    d.restart().await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(at.is_dir(), "it stays a week after the run ends");

    let (stray, fresh) = (folder.join("stray"), folder.join("fresh"));
    for made in [&stray, &fresh] {
        std::fs::create_dir(made).expect("a folder");
    }
    aged(&stray);
    d.stop().await;
    ended_before(&d, WEEK_AND_A_DAY_MS).await;
    d.restart().await;
    assert!(goes(&at).await, "a week after, it goes");
    assert!(goes(&stray).await, "no run's, unchanged for a week");
    assert!(fresh.is_dir(), "no run's, but changed today");
    let listed = git(dir.path(), &["worktree", "list", "--porcelain"]);
    assert!(!listed.contains("/worktrees/"), "{listed}");
    let branch = git(dir.path(), &["branch", "--list", "forge/gated-1"]);
    assert!(
        branch.contains("forge/gated-1"),
        "its branch stays: {branch}"
    );
}
