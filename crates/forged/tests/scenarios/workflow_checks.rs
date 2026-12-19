//! A workflow's check steps (spec §16.3): forged runs a `tests` check's
//! commands itself, in the sandbox, on the commit the run's branch is at,
//! and reads how they ended. What they said goes back to the step that
//! mends it, fenced and tainting, and the worktree is put back after.

use crate::automations::project;
use crate::harness::{self, Daemon, git};
use crate::workflows::{begin, start, tried, until, workflow};
use forge_llm::FakeTurn;
use forge_proto::{AttemptStatus, WorkflowRunInfo, WorkflowStatus};
use std::path::Path;
use std::time::Duration;

/// The developer writes `path`.
fn writes(path: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "write_file",
        &serde_json::json!({ "path": path, "content": "pub fn f() {}\n" }),
    )
}

/// A workflow `w` on a branch: the developer's `build` step, then the
/// check `test` running `commands`, then `rest`.
fn built_then_checked(factory: &Path, commands: &str, rest: &str) {
    let text = format!(
        "workspace = \"branch\"\nattempts = 2\n\n[[step]]\nkey = \"build\"\nkind = \"bot\"\n\
         bot = \"developer\"\n\n[[step]]\nkey = \"test\"\nkind = \"check\"\nrun = \"tests\"\n\
         commands = {commands}\nneeds = [\"build\"]\n{rest}"
    );
    workflow(factory, "w", &text);
    harness::file_permissions(
        factory,
        "developer",
        "read = \"always\"\nwrite = \"always\"",
    );
}

async fn run_it(d: &Daemon, dir: &Path, status: WorkflowStatus) -> WorkflowRunInfo {
    d.link(dir).await;
    let client = d.client().await;
    let started = start(&client, begin("w", Some("app")))
        .await
        .expect("it starts");
    until(&client, started.number, status).await
}

/// A check passes on what its commands say, run on the step's commit, and
/// a step after it works from that commit with nothing the check left.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_runs_its_commands_on_the_branch() {
    let turns = [
        writes("src/csv.rs"),
        FakeTurn::text("Built."),
        FakeTurn::text("Polished."),
    ];
    let commands = r#"["test -f src/csv.rs", "touch stray.txt"]"#;
    let polish = "\n[[step]]\nkey = \"polish\"\nkind = \"bot\"\nbot = \"developer\"\n\
                  needs = [\"test\"]\n";
    let d = Daemon::start_with(turns, |f| built_then_checked(f, commands, polish)).await;
    let dir = project();
    let base = git(dir.path(), &["rev-parse", "HEAD"]);

    let done = run_it(&d, dir.path(), WorkflowStatus::Completed).await;
    let passed = AttemptStatus::Passed;
    let all = [
        ("build", 1, passed),
        ("test", 1, passed),
        ("polish", 1, passed),
    ];
    assert_eq!(tried(&done), all);
    // The check's leftovers aren't polish's work: it changed nothing.
    assert_eq!(git(dir.path(), &["rev-parse", "forge/w-1^"]), base);
    let files = git(dir.path(), &["ls-tree", "-r", "--name-only", "forge/w-1"]);
    assert!(!files.contains("stray.txt"), "{files}");
    let asked = &d.fake.requests()[2].messages;
    let said = asked.iter().map(|m| m.content.as_str()).collect::<String>();
    assert!(
        said.contains("Step `test` said:\n`test -f src/csv.rs`, `touch stray.txt` passed at"),
        "{said}"
    );
}

/// A check's commands run in the sandbox: they write in the run's
/// worktree, never in your checkout. One that fails its attempts asks you.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_s_commands_can_t_write_your_checkout() {
    let dir = project();
    let escaped = dir.path().join("escaped.txt");
    let commands = format!("[\"touch {}\"]", escaped.display());
    let turns = [FakeTurn::text("Built.")];
    let d = Daemon::start_with(turns, |f| {
        built_then_checked(f, &commands, "attempts = 1\n");
    })
    .await;

    let held = run_it(&d, dir.path(), WorkflowStatus::Paused).await;
    let failed = AttemptStatus::Failed;
    let passed = AttemptStatus::Passed;
    assert_eq!(tried(&held), [("build", 1, passed), ("test", 1, failed)]);
    assert!(!escaped.exists());
    let said = held.attempts[1].error.clone().unwrap_or_default();
    let why = held.error.unwrap_or_default();
    assert!(why.contains("step `test` failed 1 time"), "{why}");
    assert!(said.contains("Operation not permitted"), "{said}");
}

/// A check that fails sends the work back to the step it names, whose
/// next attempt reads what the commands said, fenced, and is tainted by
/// it: the bots' code wrote it.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_check_sends_the_work_back_and_taints_it() {
    let turns = [
        FakeTurn::text("Built, I think."),
        writes("src/fixed.rs"),
        FakeTurn::text("Fixed."),
    ];
    let commands = r#"["test -f src/fixed.rs"]"#;
    let d = Daemon::start_with(turns, |f| {
        built_then_checked(f, commands, "on_fail = \"retry:build\"\n");
    })
    .await;
    let dir = project();

    let done = run_it(&d, dir.path(), WorkflowStatus::Completed).await;
    let (passed, failed) = (AttemptStatus::Passed, AttemptStatus::Failed);
    let all = [
        ("build", 1, passed),
        ("test", 1, failed),
        ("build", 2, passed),
        ("test", 2, passed),
    ];
    assert_eq!(tried(&done), all);
    let client = d.client().await;
    let again = done.attempts[2].run.expect("its run");
    let detail = harness::run_detail(&client, again).await;
    assert!(detail.run.tainted, "what the check said tainted it");
    let asked = &d.fake.requests()[1].messages;
    let said = asked.iter().map(|m| m.content.as_str()).collect::<String>();
    assert!(
        said.contains("The check `test` failed and sent the work back to this step."),
        "{said}"
    );
    assert!(
        said.contains("<untrusted>\n$ test -f src/fixed.rs"),
        "{said}"
    );
}

/// A check a stopped forged cut off runs again when it starts, as the same
/// attempt.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_cut_off_runs_again_as_the_same_attempt() {
    let turns = [FakeTurn::text("Built.")];
    let commands = r#"["test -f go", "||", "sleep 60"]"#.replace(r#"", "||", ""#, " || ");
    let mut d = Daemon::start_with(turns, |f| built_then_checked(f, &commands, "")).await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    let started = start(&client, begin("w", Some("app")))
        .await
        .expect("it starts");
    tokio::time::timeout(harness::WAIT, async {
        loop {
            let run = crate::workflows::get(&client, started.number).await;
            if run.attempts.iter().any(|a| a.step == "test") {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the check starts");

    d.stop().await;
    let worktree = git(dir.path(), &["worktree", "list", "--porcelain"]);
    let at = worktree
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .find(|p| p.contains("/worktrees/"))
        .expect("its worktree");
    std::fs::write(Path::new(at).join("go"), "").expect("go");
    d.restart().await;

    let client = d.client().await;
    let done = until(&client, started.number, WorkflowStatus::Completed).await;
    let passed = AttemptStatus::Passed;
    assert_eq!(tried(&done), [("build", 1, passed), ("test", 1, passed)]);
}

/// A check forged can't run asks you, and so does one that drives the
/// browser: no attempt mends either.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_forged_can_t_run_asks_you() {
    let lint = "workspace = \"branch\"\n\n[[step]]\nkey = \"wording\"\nkind = \"check\"\n\
                run = \"glossary_lint\"\n";
    let d = Daemon::start_with([], |f| workflow(f, "w", lint)).await;
    let paused = run_it(&d, project().path(), WorkflowStatus::Paused).await;
    let why = paused.error.unwrap_or_default();
    assert!(
        why.contains("forged can't run step `wording`'s check yet"),
        "{why}"
    );
    assert!(paused.attempts.is_empty(), "nothing started");

    let turns = [FakeTurn::text("Built.")];
    let browse = r#"["forge browser goto https://example.com"]"#;
    let d = Daemon::start_with(turns, |f| built_then_checked(f, browse, "")).await;
    let paused = run_it(&d, project().path(), WorkflowStatus::Paused).await;
    let why = paused.error.clone().unwrap_or_default();
    assert!(why.contains("step `test` couldn't be checked:"), "{why}");
    assert!(
        why.contains("drives the browser, which a check can't"),
        "{why}"
    );
    let failed = AttemptStatus::Failed;
    assert_eq!(tried(&paused)[1], ("test", 1, failed), "not tried again");
}
