//! A workflow step's work on its run's branch (ADR 14): its bot moves no
//! ref there; forged commits the work when the step's run completes, as
//! that run's (ADR 13), and the branch takes the commit before the run
//! goes on. What can't be committed or put on the branch asks you.

use crate::automation_lineage::lineage;
use crate::automations::{self, project};
use crate::harness::{self, Daemon, git};
use crate::workflows::{ONE, begin, start, tried, until, workflow};
use forge_llm::FakeTurn;
use forge_proto::{AttemptStatus, GrantScope, WorkflowStatus};
use forge_store::workflow_runs;
use std::path::Path;

/// The developer writes `src/csv.rs`.
fn writes_csv() -> FakeTurn {
    FakeTurn::call(
        "",
        "write_file",
        &serde_json::json!({ "path": "src/csv.rs", "content": "pub fn csv() {}\n" }),
    )
}

fn may_write(factory: &Path) {
    harness::file_permissions(
        factory,
        "developer",
        "read = \"always\"\nwrite = \"always\"",
    );
}

/// A step's bot changes files on the run's branch and moves no ref there:
/// forged commits its work when its run completes, as the step's run's
/// (ADR 14), and your checkout stays as it was.
#[tokio::test(flavor = "multi_thread")]
async fn forged_commits_a_step_s_work_on_its_branch() {
    let turns = [
        harness::command("git commit -am mine"),
        writes_csv(),
        FakeTurn::text("Built a CSV button."),
    ];
    let d = Daemon::start_with(turns, |f| {
        workflow(f, "one", ONE);
        let commit = "[permissions]\ncommands = [{ rule = \"git commit …\", mode = \"always\" }]";
        harness::bot_toml(f, "developer", commit);
        may_write(f);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    let client = d.client().await;

    let started = start(&client, begin("one", Some("app")))
        .await
        .expect("it starts");
    let done = until(&client, started.number, WorkflowStatus::Completed).await;

    let refused = &harness::tool_results(&d.fake.requests()[1].messages)[0];
    assert!(
        refused.contains("forged commits each step's work"),
        "{refused}"
    );
    let tip = git(dir.path(), &["rev-parse", "forge/one-1"]);
    assert_ne!(tip, head);
    assert_eq!(git(dir.path(), &["rev-parse", "forge/one-1^"]), head);
    let shown = git(dir.path(), &["show", "forge/one-1:src/csv.rs"]);
    assert_eq!(shown, "pub fn csv() {}");
    let by = git(dir.path(), &["log", "-1", "--format=%an", "forge/one-1"]);
    assert_eq!(by, "developer");
    let work = done.attempts[0].run.expect("its run");
    let name = "refs/heads/forge/one-1";
    let store = d.store();
    let moved = store
        .read(move |c| forge_store::run_moves::left(c, name, &tip))
        .await
        .expect("read")
        .expect("the move is the step's run's");
    assert_eq!(moved.number, i64::try_from(work).unwrap());
    // Yours is as it was.
    assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head);
    assert!(!dir.path().join("src/csv.rs").exists());
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
}

/// A commit forged makes for a step is the step's run's (ADR 13): a run an
/// automation starts on it is that run's child, one deeper, so the cap on
/// automations starting each other counts a workflow's commits too.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_s_commit_leads_on_from_its_run() {
    let on_commit = "[trigger]\non = \"commit\"\n\n[action]\nbot = \"product-owner\"\n\
                     instruction = \"Review it.\"\n";
    let turns = [
        writes_csv(),
        FakeTurn::text("Built."),
        FakeTurn::text("Reviewed."),
    ];
    let d = Daemon::start_with(turns, |f| {
        automations::with(harness::MAC, &[("po-review", on_commit)])(f);
        workflow(f, "one", ONE);
        may_write(f);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    automations::seen(&d).await;
    let (client, mut notes) = d.watcher().await;

    start(&client, begin("one", Some("app")))
        .await
        .expect("it starts");
    let review = automations::started(&client, &mut notes, "po-review").await;
    let all = automations::runs(&client).await;
    let step = all
        .iter()
        .find(|r| r.bot == "developer")
        .expect("the step's");
    let (depth, parent) = lineage(&d, review.number).await;
    assert_eq!((depth, parent.as_deref()), (1, Some(step.id.as_str())));
}

/// A step whose work can't be committed failed, and its run asks you: an
/// attempt more wouldn't mend it. Here its worktree left its branch while
/// the step's run waited for you.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_s_work_that_can_t_be_committed_asks_you() {
    let turns = [
        writes_csv(),
        harness::command("ls"),
        FakeTurn::text("Built."),
    ];
    let d = Daemon::start_with(turns, |f| {
        workflow(f, "one", ONE);
        may_write(f);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let started = start(&client, begin("one", Some("app")))
        .await
        .expect("it starts");

    let asked = harness::next_ask(&mut notes).await;
    git(&worktree(dir.path()), &["checkout", "-q", "--detach"]);
    harness::resolve(&client, asked, GrantScope::Once, None)
        .await
        .expect("allowed once");

    let paused = until(&client, started.number, WorkflowStatus::Paused).await;
    let why = paused.error.clone().unwrap_or_default();
    assert!(
        why.contains("forged couldn't commit step `build`'s work: the worktree isn't on"),
        "{why}"
    );
    assert_eq!(tried(&paused), [("build", 1, AttemptStatus::Failed)]);
}

/// Two steps: the developer's work is committed, then the product owner,
/// who runs its commands unsandboxed, can't start, so the run asks you.
const HELD: &str = r#"workspace = "branch"

[[step]]
key = "build"
kind = "bot"
bot = "developer"

[[step]]
key = "plan"
kind = "bot"
bot = "product-owner"
needs = ["build"]
"#;

/// A forged with `held` run #1 paused after its first step's commit,
/// stopped, `move_to` made the branch's tip, and the run set going again;
/// returns the step's commit.
async fn after_a_stop(d: &mut Daemon, dir: &Path, move_to: &str) -> String {
    let client = d.client().await;
    let started = start(&client, begin("held", Some("app")))
        .await
        .expect("it starts");
    let paused = until(&client, started.number, WorkflowStatus::Paused).await;
    assert!(
        paused.error.unwrap_or_default().contains("unsandboxed"),
        "held at the second step"
    );
    let made = git(dir, &["rev-parse", "forge/held-1"]);
    assert_eq!(
        git(dir, &["rev-parse", "forge/held-1^"]),
        git(dir, &["rev-parse", "HEAD"])
    );
    d.stop().await;
    git(dir, &["update-ref", "refs/heads/forge/held-1", move_to]);
    let going = |tx: &mut forge_store::Tx<'_>| {
        let run = workflow_runs::by_number(tx.conn(), 1)?.expect("run #1");
        let going = forge_core::workflow::WorkflowStatus::Running;
        workflow_runs::set_status(tx, &run.id, going, None)
    };
    d.store().write(0, going).await.expect("set going");
    d.restart().await;
    made
}

async fn held() -> (Daemon, tempfile::TempDir, String) {
    let turns = [writes_csv(), FakeTurn::text("Built.")];
    let d = Daemon::start_with(turns, |f| {
        workflow(f, "held", HELD);
        may_write(f);
        harness::bot_toml(f, "product-owner", "[permissions]\nsandbox = \"never\"");
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let base = git(dir.path(), &["rev-parse", "HEAD"]);
    (d, dir, base)
}

/// A forged stopped after a step's commit was recorded and before its
/// branch took it puts it there when it starts again, before anything
/// else happens in the run.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_forged_puts_a_step_s_commit_on_its_branch() {
    let (mut d, dir, base) = held().await;
    let made = after_a_stop(&mut d, dir.path(), &base).await;
    let client = d.client().await;
    let paused = until(&client, 1, WorkflowStatus::Paused).await;
    assert!(paused.error.unwrap_or_default().contains("unsandboxed"));
    assert_eq!(git(dir.path(), &["rev-parse", "forge/held-1"]), made);
}

/// A step's commit that can't go on its branch, as someone moved it, asks
/// you; the branch stays where they left it.
#[tokio::test(flavor = "multi_thread")]
async fn a_branch_moved_under_a_step_s_commit_asks_you() {
    let (mut d, dir, base) = held().await;
    let tree = format!("{base}^{{tree}}");
    let yours = git(
        dir.path(),
        &["commit-tree", &tree, "-p", &base, "-m", "yours"],
    );
    after_a_stop(&mut d, dir.path(), &yours).await;
    let client = d.client().await;
    let paused = until(&client, 1, WorkflowStatus::Paused).await;
    let why = paused.error.unwrap_or_default();
    assert!(
        why.contains(&format!(
            "step `build`'s commit isn't on `forge/held-1`: it moved to {yours}"
        )),
        "{why}"
    );
    assert_eq!(git(dir.path(), &["rev-parse", "forge/held-1"]), yours);
}

/// The worktree of the project's only workflow run.
fn worktree(project: &Path) -> std::path::PathBuf {
    let listed = git(project, &["worktree", "list", "--porcelain"]);
    let path = listed
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .find(|p| p.contains("/worktrees/"))
        .expect("a workflow's worktree");
    std::path::PathBuf::from(path)
}
