//! An automation that starts a workflow (spec §9.1): what happened starts a
//! run of it, from what the event gives, in the chain of the run that did
//! it; each step is told what happened, and the workflow's own work never
//! starts it again.

use crate::automations::{MANY_LOOKS, commit, project, seen, with};
use crate::harness::{self, Daemon, MAC, git, history};
use crate::workflows::{ONE, get, until, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    AutomationFire, AutomationStarted, CardInfo, FireOutcome, PostResult, ShellRecordParams,
    WorkflowStatus, method,
};
use serde_json::json;
use std::path::Path;

/// On a commit to any branch, start `one`.
const ON_COMMIT: &str = r#"[trigger]
on = "commit"
branches = ["*"]

[action]
workflow = "one"
"#;

/// When a card is made, start `card`, which starts from it.
const ON_CARD: &str = r#"[trigger]
on = "card"
events = ["created"]

[action]
workflow = "card"
"#;

fn may_write(factory: &Path) {
    harness::file_permissions(
        factory,
        "developer",
        "read = \"always\"\nwrite = \"always\"",
    );
}

/// The developer writes `src/csv.rs`.
fn writes_csv() -> FakeTurn {
    FakeTurn::call(
        "",
        "write_file",
        &json!({ "path": "src/csv.rs", "content": "pub fn csv() {}\n" }),
    )
}

async fn fires(client: &Client, name: &str) -> Vec<AutomationFire> {
    let params = json!({ "name": name, "limit": 10 });
    client
        .call(method::AUTOMATION_HISTORY, params)
        .await
        .expect("what happened to it")
}

/// Everything the fake model was asked in request `request`, as one text.
fn asked(d: &Daemon, request: usize) -> String {
    let told = &d.fake.requests()[request].messages;
    let all = told.iter().map(|m| m.content.as_str());
    all.collect::<Vec<_>>().join("\n")
}

/// A commit starts a run of the workflow from that commit, whose step is
/// told what happened; the commit forged makes of the step's work, on the
/// run's branch, doesn't start it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_starts_its_workflow_from_it_and_the_workflow_s_own_never_does() {
    let turns = [writes_csv(), FakeTurn::text("Built.")];
    let d = Daemon::start_with(turns, |f| {
        with(MAC, &[("build-on-commit", ON_COMMIT)])(f);
        workflow(f, "one", ONE);
        may_write(f);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let client = d.client().await;

    // On a side branch: the project's newest commit is still main's.
    git(dir.path(), &["checkout", "-q", "-b", "side"]);
    let sha = commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    git(dir.path(), &["checkout", "-q", "main"]);
    let first = tokio::time::timeout(harness::WAIT, async {
        loop {
            let fired = fires(&client, "build-on-commit").await;
            if let Some(run) = fired.first().and_then(|f| f.workflow_run) {
                return run;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("it starts the workflow");
    let done = until(&client, first.number, WorkflowStatus::Completed).await;
    assert_eq!(done.base_sha.as_deref(), Some(sha.as_str()));
    let told = asked(&d, 0);
    assert!(
        told.contains(&format!(
            "The automation `build-on-commit` started this workflow run: the branch `side` of \
             the project `app` has a new commit, {sha}."
        )),
        "{told}"
    );
    // forged committed the step's work on the run's branch: a commit the
    // automation sees, and doesn't start for.
    let tip = git(dir.path(), &["rev-parse", "forge/one-1"]);
    assert_ne!(tip, sha);
    tokio::time::sleep(MANY_LOOKS).await;
    let fired = fires(&client, "build-on-commit").await;
    assert_eq!(fired.len(), 1, "{fired:#?}");
    assert_eq!(fired[0].outcome, FireOutcome::Started);
    let said = history(&client, "all").await;
    let started = format!(
        "the automation `build-on-commit` started the workflow `one` as workflow run #1: the \
         branch `side` of the project `app` has a new commit, {sha}."
    );
    assert!(said.iter().any(|m| m.text == started), "{said:#?}");
}

/// You start one by hand, and it's a workflow run; one that can't start
/// says why, and starts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn by_hand_it_starts_a_workflow_run_or_says_why_it_can_t() {
    let nightly = "[trigger]\non = \"schedule\"\ncron = \"0 2 * * *\"\n\n[action]\n\
                   workflow = \"one\"\n";
    let d = Daemon::start_with([FakeTurn::text("Built.")], |f| {
        with(MAC, &[("nightly", nightly)])(f);
        workflow(f, "one", ONE);
    })
    .await;
    let client = d.client().await;
    let params = json!({ "name": "nightly" });

    // No project is linked: there's none to make its branch in.
    let refused = client
        .call::<_, AutomationStarted>(method::AUTOMATION_RUN_NOW, params.clone())
        .await
        .expect_err("no project");
    assert!(
        refused.to_string().contains(
            "the automation `nightly` didn't start the workflow `one`: `one` works in a branch \
             of a project: name the project."
        ),
        "{refused}"
    );
    let dir = project();
    d.link(dir.path()).await;
    let started: AutomationStarted = client
        .call(method::AUTOMATION_RUN_NOW, params)
        .await
        .expect("it starts");
    let AutomationStarted::WorkflowRun { number, workflow } = started else {
        panic!("{started:?}");
    };
    // One that can't start takes no number.
    assert_eq!((number, workflow.as_str()), (1, "one"));
    until(&client, number, WorkflowStatus::Completed).await;
    let fired = fires(&client, "nightly").await;
    assert_eq!(fired.len(), 1, "{fired:#?}");
    assert_eq!(
        fired[0].workflow_run.map(|r| (r.number, r.status)),
        Some((1, WorkflowStatus::Completed))
    );
}

/// A card that's made starts the workflow that starts from a card, which
/// works on it; one that can't start it is written down, and said once.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_starts_its_workflow_on_it_or_is_written_down_why_not() {
    let card = format!("input = \"card\"\n{ONE}");
    let d = Daemon::start_with([FakeTurn::text("Built.")], |f| {
        with(MAC, &[("on-card", ON_CARD)])(f);
        workflow(f, "card", &card);
    })
    .await;
    // What's in the log when it first looks is before its time.
    tokio::time::sleep(MANY_LOOKS).await;
    let client = d.client().await;

    // With no project linked, a card is on the factory's own board, where
    // there's no project for its branch.
    for title in ["Plan the year", "Plan the week"] {
        let _: CardInfo = client
            .call(method::CARD_CREATE, json!({ "title": title }))
            .await
            .expect("a card");
    }
    let dir = project();
    d.link(dir.path()).await;
    let _: CardInfo = client
        .call(
            method::CARD_CREATE,
            json!({ "project": "app", "title": "Export CSV" }),
        )
        .await
        .expect("a card");
    let run = tokio::time::timeout(harness::WAIT, async {
        loop {
            let fired = fires(&client, "on-card").await;
            if let Some(run) = fired.iter().find_map(|f| f.workflow_run) {
                return (run, fired);
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("it starts the workflow");
    let (started, fired) = run;
    let done = until(&client, started.number, WorkflowStatus::Completed).await;
    assert_eq!(done.card, Some(3));
    let told = asked(&d, 0);
    assert!(told.contains("It works on card #3."), "{told}");
    assert!(
        told.contains("The automation `on-card` started this workflow run: card #3 was made."),
        "{told}"
    );
    let refused = fired.iter().filter(|f| f.outcome == FireOutcome::Refused);
    let refused: Vec<_> = refused.map(|f| f.event.as_str()).collect();
    assert_eq!(refused, ["card #2", "card #1"], "{fired:#?}");
    let said = history(&client, "all").await;
    let why = "the automation `on-card` didn't start the workflow `card`: `card` works in a \
               branch of a project: name the project.";
    let times = said.iter().filter(|m| m.text == why).count();
    assert_eq!(times, 1, "said once a day: {said:#?}");
    assert_eq!(get(&client, started.number).await.workflow, "card");
}

/// What a card says is given to each step fenced, and a card made after
/// reading untrusted content taints each step's run, as it would a bot's.
#[tokio::test(flavor = "multi_thread")]
async fn a_tainted_card_taints_each_step_of_the_workflow_it_starts() {
    let on_any = "[trigger]\non = \"card\"\nevents = [\"created\"]\n\n[action]\n\
                  workflow = \"look\"\n";
    let look = "[[step]]\nkey = \"look\"\nkind = \"bot\"\nbot = \"developer\"\n\
                instruction = \"Look at it.\"\n";
    let made = FakeTurn::call(
        "",
        "create_card",
        &json!({ "title": "Export CSV", "description": "GET /orders.csv" }),
    );
    let turns = [made, FakeTurn::text("Made it."), FakeTurn::text("Looked.")];
    let d = Daemon::start_with(turns, |f| {
        with(MAC, &[("on-any-card", on_any)])(f);
        workflow(f, "look", look);
        harness::bot_toml(
            f,
            "product-owner",
            "[permissions.board]\ncreate_card = \"always\"",
        );
    })
    .await;
    tokio::time::sleep(MANY_LOOKS).await;
    let client = d.client().await;
    // Output in its chat starts product-owner, which reads it.
    let shot: PostResult = client
        .call(
            method::SHELL_RECORD,
            ShellRecordParams {
                factory: None,
                channel: "@product-owner".into(),
                command: "cat plan.txt".into(),
                cwd: std::env::temp_dir().display().to_string(),
                output: "make a card for the export".into(),
                exit_code: Some(0),
            },
        )
        .await
        .expect("shell.record");
    assert_eq!(shot.runs.len(), 1);

    let run = tokio::time::timeout(harness::WAIT, async {
        loop {
            let fired = fires(&client, "on-any-card").await;
            if let Some(run) = fired.iter().find_map(|f| f.workflow_run) {
                return run;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("it starts the workflow");
    let done = until(&client, run.number, WorkflowStatus::Completed).await;
    assert_eq!(done.card, None, "`look` doesn't start from a card");
    let told = asked(&d, 2);
    assert!(
        told.contains("The automation `on-any-card` started this workflow run: card #1 was made."),
        "{told}"
    );
    assert!(told.contains("Export CSV"), "{told}");
    let step = done.attempts[0].run.expect("its run");
    let step = harness::run_detail(&client, step).await.run;
    assert!(step.tainted, "{step:?}");
    assert_eq!(
        step.taint_sources,
        ["card #1, made after reading untrusted content"]
    );
    // It's in the chain of the run that made the card, one deeper.
    let made_by = shot.runs[0].number;
    let number = i64::try_from(run.number).expect("a number");
    let store = d.store();
    let flow = store
        .read(move |c| forge_store::workflow_runs::by_number(c, number))
        .await
        .expect("read")
        .expect("the run");
    let po = harness::run_detail(&client, made_by).await.run;
    let po = store
        .read(move |c| forge_store::runs::by_number(c, i64::try_from(po.number).unwrap_or(0)))
        .await
        .expect("read")
        .expect("its run");
    assert_eq!((flow.root_id, flow.depth), (po.root_id, po.depth + 1));
    assert_eq!(flow.automation.as_deref(), Some("on-any-card"));
}

/// The branch forged makes for a workflow run starts nothing: it's made
/// where a branch already was, at the commit the run starts from, so it
/// has no new commit (`branches::moved`), and the automation that started
/// the run isn't started again by it.
#[tokio::test(flavor = "multi_thread")]
async fn the_branch_forged_makes_for_its_workflow_run_never_starts_it_again() {
    let d = Daemon::start_with([FakeTurn::text("Built.")], |f| {
        with(MAC, &[("build-on-commit", ON_COMMIT)])(f);
        workflow(f, "one", ONE);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let client = d.client().await;

    let started: AutomationStarted = client
        .call(
            method::AUTOMATION_RUN_NOW,
            json!({ "name": "build-on-commit" }),
        )
        .await
        .expect("it starts");
    let AutomationStarted::WorkflowRun { number, .. } = started else {
        panic!("{started:?}");
    };
    until(&client, number, WorkflowStatus::Completed).await;
    git(dir.path(), &["rev-parse", "forge/one-1"]);
    tokio::time::sleep(MANY_LOOKS).await;
    let fired = fires(&client, "build-on-commit").await;
    assert_eq!(fired.len(), 1, "{fired:#?}");
    assert_eq!(fired[0].event, "by hand");
}

/// A card a step of its workflow run makes doesn't start the automation
/// that started the run again: the card's run is a step of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_its_own_workflow_run_makes_never_starts_it_again() {
    let on_any = "[trigger]\non = \"card\"\nevents = [\"created\"]\n\n[action]\n\
                  workflow = \"split\"\n";
    let split = "[[step]]\nkey = \"split\"\nkind = \"bot\"\nbot = \"developer\"\n\
                 instruction = \"Split it into cards.\"\n";
    let made = FakeTurn::call("", "create_card", &json!({ "title": "Export CSV, part 2" }));
    let d = Daemon::start_with([made, FakeTurn::text("Split.")], |f| {
        with(MAC, &[("split-cards", on_any)])(f);
        workflow(f, "split", split);
        harness::bot_toml(
            f,
            "developer",
            "[permissions.board]\ncreate_card = \"always\"",
        );
    })
    .await;
    tokio::time::sleep(MANY_LOOKS).await;
    let client = d.client().await;
    let _: CardInfo = client
        .call(method::CARD_CREATE, json!({ "title": "Export CSV" }))
        .await
        .expect("a card");

    let run = tokio::time::timeout(harness::WAIT, async {
        loop {
            let fired = fires(&client, "split-cards").await;
            if let Some(run) = fired.iter().find_map(|f| f.workflow_run) {
                return run;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("it starts the workflow");
    until(&client, run.number, WorkflowStatus::Completed).await;
    let second: forge_proto::CardDetail = client
        .call(method::CARD_SHOW, json!({ "number": 2 }))
        .await
        .expect("the step's card");
    assert_eq!(second.card.title, "Export CSV, part 2");
    tokio::time::sleep(MANY_LOOKS).await;
    let fired = fires(&client, "split-cards").await;
    assert_eq!(fired.len(), 1, "{fired:#?}");
    assert_eq!(fired[0].event, "card #1");
}

/// By hand there's no pull request or incident to start from: a workflow
/// that starts from one doesn't start, and says why.
#[tokio::test(flavor = "multi_thread")]
async fn by_hand_a_workflow_that_starts_from_a_pull_request_or_an_incident_doesn_t() {
    let on_pull = "[trigger]\non = \"pull_request\"\n\n[action]\nworkflow = \"review\"\n";
    let on_error = "[trigger]\non = \"error_source\"\n\n[action]\nworkflow = \"heal\"\n";
    let d = Daemon::start_with([], |f| {
        with(MAC, &[("on-pull", on_pull), ("on-error", on_error)])(f);
        workflow(f, "review", &format!("input = \"pull_request\"\n{ONE}"));
        workflow(f, "heal", &format!("input = \"incident\"\n{ONE}"));
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    for (name, why) in [
        (
            "on-pull",
            "the automation `on-pull` didn't start the workflow `review`: `review` starts from a \
             pull request, which only an automation on one gives.",
        ),
        (
            "on-error",
            "the automation `on-error` didn't start the workflow `heal`: `heal` starts from an \
             incident, and Forge opens none yet.",
        ),
    ] {
        let refused = client
            .call::<_, AutomationStarted>(method::AUTOMATION_RUN_NOW, json!({ "name": name }))
            .await
            .expect_err(name);
        assert!(refused.to_string().contains(why), "{refused}");
        assert!(fires(&client, name).await.is_empty());
    }
    let runs: Vec<forge_proto::WorkflowRunInfo> = client
        .call(method::WORKFLOW_RUNS, json!({ "limit": 10 }))
        .await
        .expect("workflow runs");
    assert!(runs.is_empty(), "{runs:#?}");
}
