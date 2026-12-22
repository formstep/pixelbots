//! build-feature from end to end (spec §9.3, M5's "usable when"), with the
//! fake model: a card you move into Ready starts its workflow in a
//! worktree; developer builds, qa adds tests, forged checks them, reviewer
//! reads it, you pass a gate, forged checks the wording, and the run stops
//! at the pull request, which waits on pushing (ADR 14). A forged stopped
//! in the middle of a step goes on at that step's same attempt, and your
//! checkout never changes.

use crate::automations::project;
use crate::harness::{self, Daemon, git};
use crate::workflows::{get, tried, until, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, Ask, AttemptStatus, CardColumn, CardInfo, GrantScope,
    WorkflowStatus, method,
};
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};

const BUILD_FEATURE: &str = r#"input = "card"
workspace = "branch"
attempts = 2

[[step]]
key = "build"
kind = "bot"
bot = "developer"
instruction = "Implement the card."

[[step]]
key = "qa"
kind = "bot"
bot = "qa"
instruction = "Add tests for the new behaviour."
needs = ["build"]

[[step]]
key = "tests"
kind = "check"
run = "tests"
commands = ["test -f src/csv.rs", "test -f tests/csv.rs"]
needs = ["qa"]
on_fail = "retry:build"

[[step]]
key = "review"
kind = "bot"
bot = "reviewer"
instruction = "Review it from a fresh context."
needs = ["tests"]

[[step]]
key = "approve"
kind = "system"
action = "approve"
needs = ["review"]

[[step]]
key = "wording"
kind = "check"
run = "glossary_lint"
needs = ["approve"]

[[step]]
key = "pr"
kind = "system"
action = "open_pr"
needs = ["wording"]
"#;

const GLOSSARY: &str =
    "| Term | Meaning | Avoid |\n|---|---|---|\n| Card | A unit of work. | ticket |\n";

/// The factory: build-feature, its glossary, and qa and reviewer beside
/// developer; developer writes freely, qa asks to.
fn factory(f: &Path) {
    workflow(f, "build-feature", BUILD_FEATURE);
    forge_testkit::write(f, "knowledge/GLOSSARY.md", GLOSSARY);
    for (id, name) in [("qa", "QA"), ("reviewer", "Reviewer")] {
        let toml = format!("[bot]\nid = \"{id}\"\nname = \"{name}\"\n");
        forge_testkit::write(f, &format!("bots/{id}/bot.toml"), &toml);
        forge_testkit::write(f, &format!("bots/{id}/system.md"), "Check the work.");
    }
    harness::file_permissions(f, "developer", "read = \"always\"\nwrite = \"always\"");
    harness::file_permissions(f, "qa", "read = \"always\"\nwrite = \"ask\"");
}

fn writes(path: &str, content: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "write_file",
        &json!({ "path": path, "content": content }),
    )
}

async fn pending(client: &Client) -> Vec<ApprovalInfo> {
    let params = ApprovalListParams {
        factory: None,
        all: false,
        limit: 50,
    };
    client
        .call(method::APPROVAL_LIST, params)
        .await
        .expect("approval.list")
}

/// Wait for the one open ask that `is` picks; its id.
async fn asked(client: &Client, is: fn(&Ask) -> bool) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let open = pending(client).await;
        if let Some(found) = open.iter().find(|a| is(&a.ask)) {
            return found.id;
        }
        assert!(Instant::now() < deadline, "never asked: {open:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Into Ready, the card's workflow runs each step in turn on its own
/// branch; stopped while qa's write waits on you, forged starts again with
/// that same attempt waiting, and the run stops only at `pr`.
#[tokio::test(flavor = "multi_thread")]
async fn build_feature_goes_from_a_card_in_ready_to_its_pull_request() {
    let turns = [
        writes("src/csv.rs", "pub fn csv() -> String { String::new() }\n"),
        FakeTurn::text("Built."),
        writes("tests/csv.rs", "#[test]\nfn header() {}\n"),
        FakeTurn::text("Tested."),
        FakeTurn::text("Reads well."),
    ];
    let mut d = Daemon::start_with(turns, factory).await;
    let dir = project();
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    d.link(dir.path()).await;
    let client = d.client().await;
    let new = json!({
        "project": "app",
        "title": "Export orders as CSV",
        "description": "GET /orders.csv with a header row",
        "assignee": { "bot": "developer" },
    });
    let card: CardInfo = client.call(method::CARD_CREATE, new).await.expect("made");
    let to = json!({ "number": card.number, "version": card.version, "column": "ready" });
    let moved: CardInfo = client.call(method::CARD_MOVE, to).await.expect("moved");
    assert_eq!(moved.column, CardColumn::InProgress);

    // qa's step waits on your OK to write: forged stops there.
    asked(&client, |a| matches!(a, Ask::Permission(_))).await;
    let before = get(&client, 1).await;
    let qa = before.attempts[1].clone();
    assert_eq!((qa.step.as_str(), qa.attempt), ("qa", 1));
    d.restart().await;
    let client = d.client().await;
    let write = asked(&client, |a| matches!(a, Ask::Permission(_))).await;
    let after = get(&client, 1).await;
    assert_eq!(after.status, WorkflowStatus::Running);
    assert_eq!(after.attempts.len(), 2, "no step begun again: {after:?}");
    assert_eq!(
        after.attempts[1].run, qa.run,
        "the same attempt's run goes on"
    );
    harness::resolve(&client, write, GrantScope::Once, None)
        .await
        .expect("written");

    let gate = asked(&client, |a| matches!(a, Ask::Gate(_))).await;
    harness::resolve(&client, gate, GrantScope::Once, None)
        .await
        .expect("passed");
    let paused = until(&client, 1, WorkflowStatus::Paused).await;
    let why = paused.error.clone().unwrap_or_default();
    assert!(why.contains("forged can't do step `pr` yet"), "{why}");
    let steps = ["build", "qa", "tests", "review", "approve", "wording"];
    let all: Vec<_> = steps
        .into_iter()
        .map(|step| (step, 1, AttemptStatus::Passed))
        .collect();
    assert_eq!(tried(&paused), all);

    // The work is on the run's branch; your checkout is as it was.
    let files = git(
        dir.path(),
        &["ls-tree", "-r", "--name-only", "forge/build-feature-1"],
    );
    for file in ["src/csv.rs", "tests/csv.rs"] {
        assert!(files.contains(file), "{files}");
    }
    assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head);
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
    let shown: forge_proto::CardDetail = client
        .call(method::CARD_SHOW, json!({ "number": card.number }))
        .await
        .expect("shown");
    assert_eq!(shown.card.column, CardColumn::InProgress);
    let run = shown.card.workflow_run.expect("its workflow run");
    assert_eq!(run.status, WorkflowStatus::Paused);
}
