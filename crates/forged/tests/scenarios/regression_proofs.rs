//! A regression proof (spec §16.3, ADR 20): forged runs the team's
//! commands on the base without the new test, where they must pass; on the
//! base with it, where they must fail; and on the head, where they must
//! pass. The new test is what the steps the check needs committed; the
//! base runs move no ref.

use crate::automations::{commit, project};
use crate::harness::{self, Daemon, git};
use crate::workflow_checks::run_it;
use crate::workflows::{begin, start, tried, until, workflow};
use forge_llm::FakeTurn;
use forge_proto::{AttemptStatus, WorkflowRunInfo, WorkflowStatus};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The project's code before the fix: `src/lib.rs` as `project()` has it.
const FIXED: &str = "fn one() {} // fixed\n";
const NOT_YET: &str = "fn one() {} // not yet\n";

/// The new test: it passes once `src/lib.rs` is fixed.
const TEST: &str = "grep -q fixed src/lib.rs\n";

/// The team's commands: the regression tests there are, which pass when
/// there's none.
const RUNS: &str = r#"["sh -c 'test ! -f tests/regress/bug.sh || sh tests/regress/bug.sh'"]"#;

/// The developer writes the new file `path`, then says it's done.
fn writes(path: &str, content: &str) -> Vec<FakeTurn> {
    let call = FakeTurn::call(
        "",
        "write_file",
        &serde_json::json!({ "path": path, "content": content }),
    );
    vec![call, FakeTurn::text("Done.")]
}

/// The developer reads `src/lib.rs`, which a bot must before it writes
/// over it, and writes `content` there.
fn fixes(content: &str) -> Vec<FakeTurn> {
    let read = FakeTurn::call(
        "",
        "read_file",
        &serde_json::json!({ "path": "src/lib.rs" }),
    );
    let mut turns = vec![read];
    turns.extend(writes("src/lib.rs", content));
    turns
}

fn says_done() -> FakeTurn {
    FakeTurn::text("Nothing to write.")
}

/// A workflow `w` on a branch: `fix`, then `regression` writes the test,
/// then the check `prove` with `check` (its `commands` and the rest).
fn heal(factory: &Path, check: &str) {
    let text = format!(
        "workspace = \"branch\"\nattempts = 2\n\n\
         [[step]]\nkey = \"fix\"\nkind = \"bot\"\nbot = \"developer\"\n\n\
         [[step]]\nkey = \"regression\"\nkind = \"bot\"\nbot = \"developer\"\nneeds = [\"fix\"]\n\n\
         [[step]]\nkey = \"prove\"\nkind = \"check\"\nrun = \"regression_proof\"\n\
         needs = [\"regression\"]\n{check}"
    );
    workflow(factory, "w", &text);
    harness::file_permissions(factory, "developer", ALL_FILES);
}

/// The developer may read, write and delete files.
const ALL_FILES: &str = "read = \"always\"\nwrite = \"always\"\ndelete = \"always\"";

fn proving(runs: &str) -> String {
    format!("commands = {runs}\non_fail = \"pause\"\n")
}

/// The worktree of the project's only workflow run.
fn worktree(project: &Path) -> PathBuf {
    let listed = git(project, &["worktree", "list", "--porcelain"]);
    let mut at = listed.lines().filter_map(|l| l.strip_prefix("worktree "));
    at.find(|p| p.contains("/worktrees/"))
        .map(Into::into)
        .expect("its worktree")
}

/// Why the check's attempt `n` failed.
fn failed(run: &WorkflowRunInfo, n: usize) -> String {
    run.attempts[n].error.clone().unwrap_or_default()
}

const PASSED: AttemptStatus = AttemptStatus::Passed;
const FAILED: AttemptStatus = AttemptStatus::Failed;

/// The proof: the new test fails on the base and passes on the head. The
/// worktree is the head's after, and the branch never left it.
#[tokio::test(flavor = "multi_thread")]
async fn a_test_that_fails_on_the_base_and_passes_on_the_head_is_a_proof() {
    let turns: Vec<FakeTurn> = [fixes(FIXED), writes("tests/regress/bug.sh", TEST)].concat();
    let d = Daemon::start_with(turns, |f| heal(f, &proving(RUNS))).await;
    let dir = project();
    let done = run_it(&d, dir.path(), WorkflowStatus::Completed).await;
    assert_eq!(
        tried(&done),
        [
            ("fix", 1, PASSED),
            ("regression", 1, PASSED),
            ("prove", 1, PASSED)
        ]
    );
    let at = worktree(dir.path());
    assert_eq!(git(&at, &["status", "--porcelain"]), "", "the head's files");
    assert_eq!(
        std::fs::read_to_string(at.join("src/lib.rs")).unwrap(),
        FIXED
    );
    assert_eq!(
        git(&at, &["log", "-1", "--format=%s"]),
        "w #1: regression",
        "the branch is at the head"
    );
}

/// A test that passes on the base without the fix shows nothing: the
/// proof fails, and says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_test_that_passes_on_the_base_proves_nothing() {
    let turns: Vec<FakeTurn> = [fixes(FIXED), writes("tests/regress/bug.sh", "true\n")].concat();
    let d = Daemon::start_with(turns, |f| heal(f, &proving(RUNS))).await;
    let dir = project();
    let paused = run_it(&d, dir.path(), WorkflowStatus::Paused).await;
    assert_eq!(tried(&paused)[2], ("prove", 1, FAILED));
    let why = failed(&paused, 2);
    assert!(
        why.contains("The new test (`tests/regress/bug.sh`) passes on the base"),
        "{why}"
    );
    assert!(
        why.contains("put the regression test in a file of its own"),
        "{why}"
    );
}

/// A test that fails on the head, with the fix, fails the proof: the fix
/// doesn't mend what the test shows.
#[tokio::test(flavor = "multi_thread")]
async fn a_test_that_fails_on_the_head_fails_the_proof() {
    let turns: Vec<FakeTurn> = [fixes(NOT_YET), writes("tests/regress/bug.sh", TEST)].concat();
    let d = Daemon::start_with(turns, |f| heal(f, &proving(RUNS))).await;
    let dir = project();
    let paused = run_it(&d, dir.path(), WorkflowStatus::Paused).await;
    assert_eq!(tried(&paused)[2], ("prove", 1, FAILED));
    let why = failed(&paused, 2);
    assert!(why.contains("The new test fails on the head"), "{why}");
    assert!(why.contains("[exit code 1]"), "what it said: {why}");
}

/// Steps that wrote no test leave nothing to prove: it fails.
#[tokio::test(flavor = "multi_thread")]
async fn no_new_test_is_no_proof() {
    let mut turns = fixes(FIXED);
    turns.push(says_done());
    let d = Daemon::start_with(turns, |f| heal(f, &proving(RUNS))).await;
    let dir = project();
    let paused = run_it(&d, dir.path(), WorkflowStatus::Paused).await;
    assert_eq!(tried(&paused)[2], ("prove", 1, FAILED));
    let why = failed(&paused, 2);
    assert!(
        why.starts_with("No new test: the work of `regression`"),
        "{why}"
    );
}

/// A proof forged can't do asks you, and no attempt mends it: commands
/// that fail on the base without the new test, a step with no commands,
/// and a command that runs longer than the factory allows.
#[tokio::test(flavor = "multi_thread")]
async fn a_proof_that_can_t_be_done_asks_you() {
    for (check, budgets, test, said) in [
        (proving(r#"["test -f base-ok"]"#), "", TEST, "on the base"),
        (
            "on_fail = \"pause\"\n".to_string(),
            "",
            TEST,
            "it names no `commands`",
        ),
        (
            proving(RUNS),
            "\n[budgets]\ntool_timeout = \"1s\"\n",
            // On the head it passes: a timeout on the base isn't a fail.
            "grep -q fixed src/lib.rs || sleep 30\n",
            "ran longer than the factory's `tool_timeout`",
        ),
    ] {
        let turns: Vec<FakeTurn> = [fixes(FIXED), writes("tests/regress/bug.sh", test)].concat();
        let d = Daemon::start_with(turns, |f| {
            heal(f, &check);
            let toml = std::fs::read_to_string(f.join("forge.toml")).unwrap();
            std::fs::write(f.join("forge.toml"), format!("{toml}{budgets}")).unwrap();
        })
        .await;
        let dir = project();
        let paused = run_it(&d, dir.path(), WorkflowStatus::Paused).await;
        let why = paused.error.clone().unwrap_or_default();
        assert!(why.contains("step `prove` couldn't be checked:"), "{why}");
        assert!(why.contains(said), "{said}: {why}");
        assert_eq!(tried(&paused).len(), 3, "not tried again: {said}");
        let at = worktree(dir.path());
        assert_eq!(git(&at, &["status", "--porcelain"]), "", "{said}");
    }
}

/// A file the head deleted is deleted from the base with the new test: a
/// test may be a file taken out.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_the_test_deleted_is_deleted_on_the_base() {
    let mut turns = fixes(FIXED);
    let skip = serde_json::json!({ "path": "tests/skip" });
    let read = FakeTurn::call("", "read_file", &skip);
    let delete = FakeTurn::call("", "delete_file", &skip);
    turns.extend([read, delete, FakeTurn::text("Unskipped.")]);
    let runs = r#"["sh -c 'test -f tests/skip || grep -q fixed src/lib.rs'"]"#;
    let d = Daemon::start_with(turns, |f| heal(f, &proving(runs))).await;
    let dir = project();
    commit(dir.path(), "tests/skip", "");
    let done = run_it(&d, dir.path(), WorkflowStatus::Completed).await;
    assert_eq!(tried(&done)[2], ("prove", 1, PASSED));
}

/// A proof that needs no step has no step whose work is its new test: the
/// file is wrong, and it asks you.
#[tokio::test(flavor = "multi_thread")]
async fn a_proof_that_needs_no_step_asks_you() {
    let text = "workspace = \"branch\"\n\n[[step]]\nkey = \"prove\"\nkind = \"check\"\n\
                run = \"regression_proof\"\ncommands = [\"true\"]\n";
    let d = Daemon::start_with([], |f| workflow(f, "w", text)).await;
    let paused = run_it(&d, project().path(), WorkflowStatus::Paused).await;
    let why = paused.error.clone().unwrap_or_default();
    assert!(
        why.contains("step `prove` couldn't be checked: it needs no step"),
        "{why}"
    );
}

/// After `retry:fix`, the test written before the fix was redone is still
/// the new test: every passed attempt's work counts.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_fix_is_redone_its_first_test_still_proves_it() {
    let mut turns: Vec<FakeTurn> = [
        fixes(NOT_YET),
        writes("tests/regress/bug.sh", TEST),
        fixes(FIXED),
    ]
    .concat();
    turns.push(says_done());
    let d = Daemon::start_with(turns, |f| {
        heal(f, &format!("commands = {RUNS}\non_fail = \"retry:fix\"\n"));
    })
    .await;
    let dir = project();
    let done = run_it(&d, dir.path(), WorkflowStatus::Completed).await;
    assert_eq!(
        tried(&done),
        [
            ("fix", 1, PASSED),
            ("regression", 1, PASSED),
            ("prove", 1, FAILED),
            ("fix", 2, PASSED),
            ("regression", 2, PASSED),
            ("prove", 2, PASSED),
        ]
    );
}

/// A forged stopped while the commands run on the base finds the branch
/// at the head, never moved, and runs the same attempt again on the
/// worktree put right: a file left there is gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_proof_cut_off_on_the_base_runs_again_from_the_head() {
    // On the base with the test, it waits until `ignored/go` is there.
    let waits = "test -f ignored/go || { mkdir -p ignored; sleep 60 & echo $! > ignored/pid; \
                 wait; }\ngrep -q fixed src/lib.rs\n";
    let turns: Vec<FakeTurn> = [fixes(FIXED), writes("tests/regress/bug.sh", waits)].concat();
    let mut d = Daemon::start_with(turns, |f| heal(f, &proving(RUNS))).await;
    let dir = project();
    commit(dir.path(), ".gitignore", "ignored/\n");
    d.link(dir.path()).await;
    let client = d.client().await;
    let n = start(&client, begin("w", Some("app")))
        .await
        .expect("it starts")
        .number;
    let at = tokio::time::timeout(harness::WAIT, async {
        loop {
            if let Some(at) = made(dir.path())
                && std::fs::read_to_string(at.join("ignored/pid"))
                    .is_ok_and(|pid| !pid.trim().is_empty())
            {
                return at;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the test waits on the base");
    let branch = git(&at, &["symbolic-ref", "HEAD"]);
    assert_eq!(
        git(&at, &["log", "-1", "--format=%s", &branch]),
        "w #1: regression",
        "the branch stays at the head while the base runs"
    );
    assert_eq!(
        std::fs::read_to_string(at.join("src/lib.rs")).unwrap(),
        "fn one() {}\n",
        "the files are the base's"
    );

    d.stop().await;
    std::fs::write(at.join("stray.txt"), "").expect("a stray file");
    std::fs::write(at.join("ignored/go"), "").expect("go");
    d.restart().await;
    let client = d.client().await;
    let done = until(&client, n, WorkflowStatus::Completed).await;
    assert_eq!(tried(&done)[2], ("prove", 1, PASSED), "the same attempt");
    assert!(!at.join("stray.txt").exists());
    assert_eq!(
        std::fs::read_to_string(at.join("src/lib.rs")).unwrap(),
        FIXED
    );
    assert_eq!(git(&at, &["symbolic-ref", "HEAD"]), branch);
}

/// A file the test's step wrote and a later step deleted is in neither
/// commit: it's not part of the new test, which is the rest.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_a_later_step_deleted_is_not_the_new_test() {
    let mut turns = fixes(FIXED);
    let notes = serde_json::json!({ "path": "scratch.txt", "content": "notes\n" });
    turns.push(FakeTurn::call("", "write_file", &notes));
    turns.extend(writes("tests/regress/bug.sh", TEST));
    let scratch = serde_json::json!({ "path": "scratch.txt" });
    let read = FakeTurn::call("", "read_file", &scratch);
    let delete = FakeTurn::call("", "delete_file", &scratch);
    turns.extend([read, delete, FakeTurn::text("Tidied.")]);
    let d = Daemon::start_with(turns, |f| {
        let text = format!(
            "workspace = \"branch\"\n\n\
             [[step]]\nkey = \"fix\"\nkind = \"bot\"\nbot = \"developer\"\n\n\
             [[step]]\nkey = \"regression\"\nkind = \"bot\"\nbot = \"developer\"\n\n\
             [[step]]\nkey = \"tidy\"\nkind = \"bot\"\nbot = \"developer\"\n\n\
             [[step]]\nkey = \"prove\"\nkind = \"check\"\nrun = \"regression_proof\"\n\
             needs = [\"regression\"]\n{}",
            proving(RUNS)
        );
        workflow(f, "w", &text);
        harness::file_permissions(f, "developer", ALL_FILES);
    })
    .await;
    let dir = project();
    let done = run_it(&d, dir.path(), WorkflowStatus::Completed).await;
    assert_eq!(tried(&done)[3], ("prove", 1, PASSED));
    let at = worktree(dir.path());
    let log = git(&at, &["log", "--format=%s", "--name-status", "-4"]);
    assert!(!at.join("scratch.txt").exists(), "tidied: {log}");
    assert!(log.contains("A\tscratch.txt"), "{log}");
}

fn made(project: &Path) -> Option<PathBuf> {
    let listed = git(project, &["worktree", "list", "--porcelain"]);
    let mut at = listed.lines().filter_map(|l| l.strip_prefix("worktree "));
    at.find(|p| p.contains("/worktrees/")).map(Into::into)
}
