//! Workflow runs (spec §9.2): forged starts each step in turn, in a
//! worktree on a branch of its own, decides what comes next from the run's
//! attempts, and asks you in its channel when a step can't go on.

use crate::harness::{self, Daemon, MAIN, git, history};
use crate::routines::project;
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    AttemptStatus, GrantScope, WorkflowRunInfo, WorkflowRunParams, WorkflowStartParams,
    WorkflowStatus, method,
};
use std::path::Path;
use std::time::Duration;

/// Write `workflows/<id>.toml`: `rest` after its id and version.
pub fn workflow(factory: &Path, id: &str, rest: &str) {
    let text = format!("[workflow]\nid = \"{id}\"\nversion = 1\n{rest}");
    forge_testkit::write(factory, &format!("workflows/{id}.toml"), &text);
}

/// Two bot steps on a branch: lead plans, developer builds.
pub const TWO: &str = r#"workspace = "branch"

[[step]]
key = "plan"
kind = "bot"
bot = "lead"
instruction = "Plan it."

[[step]]
key = "build"
kind = "bot"
bot = "developer"
needs = ["plan"]
instruction = "Build it."
"#;

/// One bot step on a branch that may fail twice.
pub const ONE: &str = r#"workspace = "branch"
attempts = 2

[[step]]
key = "build"
kind = "bot"
bot = "developer"
instruction = "Build it."
"#;

pub fn begin(workflow: &str, project: Option<&str>) -> WorkflowStartParams {
    WorkflowStartParams {
        factory: None,
        workflow: workflow.into(),
        project: project.map(Into::into),
        commit: None,
        channel: None,
        card: None,
    }
}

pub async fn start(
    client: &Client,
    params: WorkflowStartParams,
) -> Result<WorkflowRunInfo, String> {
    let started = client.call(method::WORKFLOW_START, params).await;
    started.map_err(|e| e.to_string())
}

pub async fn get(client: &Client, number: u64) -> WorkflowRunInfo {
    let params = WorkflowRunParams {
        factory: None,
        number,
    };
    client
        .call(method::WORKFLOW_GET_RUN, params)
        .await
        .expect("workflow.get_run")
}

/// Wait for workflow run `number` to be `status`.
pub async fn until(client: &Client, number: u64, status: WorkflowStatus) -> WorkflowRunInfo {
    let waited = tokio::time::timeout(harness::WAIT, async {
        loop {
            let run = get(client, number).await;
            if run.status == status {
                return run;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    match waited {
        Ok(run) => run,
        Err(elapsed) => panic!(
            "{elapsed}, never {status}: {:#?}",
            get(client, number).await
        ),
    }
}

/// Each attempt, as (step, attempt, status).
pub fn tried(run: &WorkflowRunInfo) -> Vec<(&str, u32, AttemptStatus)> {
    let all = run.attempts.iter();
    all.map(|a| (a.step.as_str(), a.attempt, a.status))
        .collect()
}

/// Steps run in order, each in the worktree of the run, on its own branch
/// from the project's newest commit; a step reads what the steps it needs
/// said, and your checkout stays as it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_runs_its_steps_in_order_on_its_own_branch() {
    let turns = [
        FakeTurn::text("Planned: a CSV button."),
        FakeTurn::text("Built."),
    ];
    let d = Daemon::start_with(turns, |f| workflow(f, "two", TWO)).await;
    let dir = project();
    d.link(dir.path()).await;
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    let client = d.client().await;

    let started = start(&client, begin("two", Some(MAIN)))
        .await
        .expect("it starts");
    assert_eq!(started.branch.as_deref(), Some("forge/two-1"));
    let done = until(&client, started.number, WorkflowStatus::Completed).await;
    assert_eq!(done.base_sha.as_deref(), Some(head.as_str()));
    let passed = AttemptStatus::Passed;
    assert_eq!(tried(&done), [("plan", 1, passed), ("build", 1, passed)]);
    let runs: Vec<_> = done.attempts.iter().map(|a| a.run).collect();
    assert_eq!(runs, [Some(1), Some(2)]);
    let build = harness::run_detail(&client, 2).await;
    assert_eq!(build.run.bot, "developer");
    let told = &d.fake.requests()[1].messages;
    let asked = told
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        asked.contains("step `build` of the workflow `two`, run #1"),
        "{asked}"
    );
    assert!(
        asked.contains("Step `plan` said:\nPlanned: a CSV button."),
        "{asked}"
    );
    assert!(asked.contains("Build it."), "{asked}");
    // Yours is where it was; the branch is the run's.
    assert_eq!(git(dir.path(), &["branch", "--show-current"]), "main");
    assert_eq!(git(dir.path(), &["rev-parse", "forge/two-1"]), head);
    let said = history(&client, "all").await;
    assert!(
        said.iter().any(|m| m.text == "workflow `two` #1 is done."),
        "{said:#?}"
    );
}

/// A step that fails goes again, told why the last attempt failed, until
/// it has failed its attempts: then the run pauses and asks you in its
/// channel.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_that_fails_its_attempts_asks_you() {
    let broken = || FakeTurn::Fail(LlmError::Provider("it broke".into()));
    let d = Daemon::start_with([broken(), broken()], |f| workflow(f, "one", ONE)).await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;

    let started = start(&client, begin("one", Some(MAIN)))
        .await
        .expect("it starts");
    let paused = until(&client, started.number, WorkflowStatus::Paused).await;
    let failed = AttemptStatus::Failed;
    assert_eq!(tried(&paused), [("build", 1, failed), ("build", 2, failed)]);
    assert_eq!(paused.error.as_deref(), Some("step `build` failed 2 times"));
    let again = &d.fake.requests()[1].messages;
    let asked = again
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(asked.contains("attempt 2"), "{asked}");
    assert!(
        asked.contains("The last attempt at this step failed: "),
        "{asked}"
    );
    let said = history(&client, "all").await;
    let asks = "workflow `one` #1 is paused and waits for you: step `build` failed 2 times.";
    assert!(said.iter().any(|m| m.text == asks), "{said:#?}");
    // Nothing more starts by itself.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(get(&client, started.number).await.attempts.len(), 2);
}

/// A workflow run starts as its file says, or not at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_starts_only_as_its_file_says() {
    let d = Daemon::start_with([], |f| workflow(f, "two", TWO)).await;
    let client = d.client().await;
    let refused = |params| {
        let client = &client;
        async move { start(client, params).await.expect_err("refused") }
    };
    let why = refused(begin("three", Some(MAIN))).await;
    assert!(
        why.contains("there's no workflow `three` in workflows/"),
        "{why}"
    );
    for main in [None, Some(MAIN)] {
        let why = refused(begin("two", main)).await;
        assert!(
            why.contains("`two` works in a branch, and the project `test-factory` has no folder"),
            "{why}"
        );
    }
    let why = refused(begin("two", Some("app"))).await;
    assert!(why.contains("there's no project `app`"), "{why}");
    let dir = project();
    d.link(dir.path()).await;
    let nowhere = WorkflowStartParams {
        channel: Some("nowhere".into()),
        ..begin("two", Some(MAIN))
    };
    let why = refused(nowhere).await;
    assert!(why.contains("there's no channel #nowhere"), "{why}");
    let from = WorkflowStartParams {
        commit: Some("no-such-commit".into()),
        ..begin("two", Some(MAIN))
    };
    let why = refused(from).await;
    assert!(
        why.contains("`no-such-commit` isn't a commit here"),
        "{why}"
    );
    let why = refused(begin("Two!", Some(MAIN))).await;
    assert!(why.contains("workflow:"), "{why}");
    // None of them is a run, and no branch was left behind.
    assert!(git(dir.path(), &["branch", "--list", "forge/*"]).is_empty());
}

/// A step's run is held to what the team's files let automated runs do:
/// what you let your own runs do on this Mac isn't its, you can't keep an
/// answer to it on this Mac, and you're told it waits.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_s_bot_is_held_to_the_rules_of_automated_runs() {
    let turns = [
        harness::command("echo mine"),
        FakeTurn::text("Yours."),
        harness::command("echo mine"),
        FakeTurn::text("Built."),
    ];
    let mut d = Daemon::start_with(turns, |f| workflow(f, "one", ONE)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    // Your own run, whose command you let it run from now on, here.
    harness::run_answering(
        &client,
        &mut notes,
        "@developer say it",
        &[(GrantScope::Mac, None)],
        "completed",
    )
    .await;

    let started = start(&client, begin("one", Some(MAIN)))
        .await
        .expect("it starts");
    let asked = harness::next_ask(&mut notes).await;
    let notice = tokio::time::timeout(harness::WAIT, d.noticed.recv()).await;
    let notice = notice.expect("told in time").expect("a notification");
    assert_eq!(
        notice.body,
        "one #1 waits for your answer. Open Forge to see what it is."
    );
    let refused = harness::resolve(&client, asked, GrantScope::Mac, None).await;
    let why = refused.expect_err("not on this Mac");
    assert!(
        why.message
            .contains("a routine or a workflow started this run"),
        "{why:?}"
    );
    harness::resolve(&client, asked, GrantScope::Once, None)
        .await
        .expect("answered");
    let done = until(&client, started.number, WorkflowStatus::Completed).await;
    assert_eq!(tried(&done), [("build", 1, AttemptStatus::Passed)]);
}

/// A bot whose commands run unsandboxed never works on a workflow's
/// branch: forged commits a step's work, and the sandbox keeps the bot
/// from your repository (ADR 14).
#[tokio::test(flavor = "multi_thread")]
async fn an_unsandboxed_bot_never_works_on_a_workflows_branch() {
    let d = Daemon::start_with([], |f| {
        workflow(f, "one", ONE);
        harness::bot_toml(f, "developer", "[permissions]\nsandbox = \"never\"");
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    let started = start(&client, begin("one", Some(MAIN)))
        .await
        .expect("it starts");
    let paused = until(&client, started.number, WorkflowStatus::Paused).await;
    let why = paused.error.unwrap_or_default();
    assert!(
        why.contains("`developer` runs its commands unsandboxed"),
        "{why}"
    );
    assert!(paused.attempts.is_empty(), "no step started");
}

/// A workflow run spends its own budget: once its steps have used it, the
/// next step doesn't start, and the run asks you.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_run_stops_at_its_budget() {
    let tight = TWO.replace(
        "workspace = \"branch\"",
        "workspace = \"branch\"\nbudget_tokens = 10",
    );
    let d = Daemon::start_with([FakeTurn::text("Planned.")], |f| workflow(f, "two", &tight)).await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    let started = start(&client, begin("two", Some(MAIN)))
        .await
        .expect("it starts");
    let paused = until(&client, started.number, WorkflowStatus::Paused).await;
    assert_eq!(tried(&paused), [("plan", 1, AttemptStatus::Passed)]);
    assert!(paused.tokens_used >= 10, "{paused:#?}");
    let why = paused.error.unwrap_or_default();
    assert!(why.starts_with("its steps used "), "{why}");
    assert!(why.ends_with("all of its 10 (`budget_tokens`)"), "{why}");
}

/// A system step asks you: forged doesn't push or write to GitHub for a
/// workflow yet (ADR 14).
#[tokio::test(flavor = "multi_thread")]
async fn a_system_step_asks_you_for_now() {
    let pr = "workspace = \"branch\"\n\n[[step]]\nkey = \"build\"\nkind = \"bot\"\nbot = \"developer\"\n\n\
              [[step]]\nkey = \"pr\"\nkind = \"system\"\naction = \"open_pr\"\nneeds = [\"build\"]\n";
    let d = Daemon::start_with([FakeTurn::text("Built.")], |f| workflow(f, "pr", pr)).await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    let started = start(&client, begin("pr", Some(MAIN)))
        .await
        .expect("it starts");
    let paused = until(&client, started.number, WorkflowStatus::Paused).await;
    let why = paused.error.clone().unwrap_or_default();
    assert!(why.contains("forged can't do step `pr` yet"), "{why}");
    assert_eq!(tried(&paused), [("build", 1, AttemptStatus::Passed)]);
}

/// The worktree a workflow run's first look can't make asks you; once
/// you've cleared the way and resumed it, the run goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_that_can_t_be_made_asks_you() {
    let turns = [FakeTurn::text("Planned."), FakeTurn::text("Built.")];
    let d = Daemon::start_with(turns, |f| workflow(f, "two", TWO)).await;
    let dir = project();
    d.link(dir.path()).await;
    git(dir.path(), &["branch", "forge/two-1"]);
    let client = d.client().await;
    let started = start(&client, begin("two", Some(MAIN)))
        .await
        .expect("it starts");
    let paused = until(&client, started.number, WorkflowStatus::Paused).await;
    let why = paused.error.unwrap_or_default();
    assert!(why.contains("its worktree wasn't made"), "{why}");
    assert!(paused.attempts.is_empty(), "no step started");

    git(dir.path(), &["branch", "-D", "forge/two-1"]);
    let params = forge_proto::WorkflowRunParams {
        factory: None,
        number: started.number,
    };
    let _: WorkflowRunInfo = client
        .call(forge_proto::method::WORKFLOW_RESUME, params)
        .await
        .expect("resumed");
    until(&client, started.number, WorkflowStatus::Completed).await;
}

/// A workflow run whose worktree a stopped forged made, and stopped before
/// it kept the commit its branch starts from: forged, stopped, and the
/// project's newest commit.
async fn made_then_stopped() -> (Daemon, tempfile::TempDir, String) {
    let first = "workspace = \"branch\"\n\n[[step]]\nkey = \"pr\"\nkind = \"system\"\naction = \"open_pr\"\n";
    let mut d = Daemon::start_with([], |f| workflow(f, "sys", first)).await;
    let dir = project();
    d.link(dir.path()).await;
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    let client = d.client().await;
    let started = start(&client, begin("sys", Some(MAIN)))
        .await
        .expect("it starts");
    until(&client, started.number, WorkflowStatus::Paused).await;
    d.stop().await;
    let unkept = |tx: &mut forge_store::Tx<'_>| {
        let sql = "UPDATE workflow_runs SET base_sha = NULL, status = 'running', error = NULL";
        tx.conn().execute(sql, [])?;
        Ok(())
    };
    d.store().write(0, unkept).await.expect("unkept");
    (d, dir, head)
}

/// A worktree a stopped forged made, before it kept the commit its branch
/// starts from, is taken as it is when it starts again: no step ran in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_made_before_a_stop_is_taken_as_it_is() {
    let (mut d, _dir, head) = made_then_stopped().await;
    d.restart().await;
    let client = d.client().await;
    let paused = until(&client, 1, WorkflowStatus::Paused).await;
    let why = paused.error.unwrap_or_default();
    assert!(why.contains("forged can't do step `pr` yet"), "{why}");
    assert_eq!(paused.base_sha.as_deref(), Some(head.as_str()));
}

/// Such a worktree that isn't on its run's branch any more asks you.
#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_made_before_a_stop_off_its_branch_asks_you() {
    let (mut d, dir, _) = made_then_stopped().await;
    let listed = git(dir.path(), &["worktree", "list", "--porcelain"]);
    let mut at = listed.lines().filter_map(|l| l.strip_prefix("worktree "));
    let at = at
        .find(|p| p.contains("/worktrees/"))
        .expect("its worktree");
    git(Path::new(at), &["checkout", "-q", "--detach"]);
    d.restart().await;
    let client = d.client().await;
    let paused = until(&client, 1, WorkflowStatus::Paused).await;
    let why = paused.error.unwrap_or_default();
    assert!(
        why.contains("its worktree wasn't made: the worktree isn't on `refs/heads/forge/sys-1`"),
        "{why}"
    );
    assert_eq!(paused.base_sha, None);
}
