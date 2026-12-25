//! Several projects at once (ADR 46): what's of the folder happens once
//! for all that work in it, the commits and pull requests that start
//! routines, and a bot reaches only the folder of its run's project.

use crate::harness::{
    self, Daemon, MAC, MAIN, call, file_permissions, git, last_results, link_folder, make_project,
    post, runs,
};
use crate::routines::{MANY_LOOKS, REVIEW, commit, project, seen, started, with};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{CardInfo, GithubConnected, RoutineFire, method};
use forge_testkit::github::FakeGithub;
use serde_json::json;
use std::time::Duration;

/// Three projects where the folder `app` is linked: the main one works
/// elsewhere, `zebra` works there first and `apple` joins it.
async fn zebra_then_apple(d: &Daemon, client: &Client, dir: &std::path::Path) {
    link_folder(client, "app", dir).await;
    for name in ["zebra", "apple"] {
        make_project(client, name, Some("app")).await;
        d.clock.sleep(Duration::from_secs(1));
    }
}

/// Which project each run of `routine` is for, and what it's fired by.
async fn fired(client: &Client, routine: &str) -> (Vec<String>, usize) {
    let of = runs(client).await.into_iter();
    let of = of.filter(|r| r.routine.as_deref() == Some(routine));
    let fires = json!({ "name": routine, "limit": 10 });
    let fires: Vec<RoutineFire> = call(client, method::ROUTINE_HISTORY, fires).await;
    (of.map(|r| r.project).collect(), fires.len())
}

/// `routine` with a project named in its trigger.
fn only_in(project: &str, routine: &str) -> String {
    routine.replacen(
        "\n\n[action]",
        &format!("\nproject = \"{project}\"\n\n[action]"),
        1,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_starts_a_routine_once_for_all_the_projects_in_its_folder() {
    let (theirs, mains) = (only_in("apple", REVIEW), only_in(MAIN, REVIEW));
    let files = [("any", REVIEW), ("theirs", &*theirs), ("mains", &*mains)];
    let turns = std::iter::repeat_with(|| FakeTurn::text("Fine.")).take(6);
    let d = Daemon::start_with(turns, with(MAC, &files)).await;
    let dir = project();
    let (client, mut notes) = d.watcher().await;
    zebra_then_apple(&d, &client, dir.path()).await;
    seen(&d).await;

    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    started(&client, &mut notes, "any").await;
    tokio::time::sleep(MANY_LOOKS).await;
    let once = |project: &str| (vec![project.to_string()], 1);
    assert_eq!(fired(&client, "any").await, once("zebra"), "the oldest");
    assert_eq!(fired(&client, "theirs").await, once("apple"));
    assert_eq!(fired(&client, "mains").await, (vec![], 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pull_request_starts_a_routine_once_for_all_the_projects_in_its_folder() {
    const TOKEN: &str = "ghp_scenario_token_0123456789";
    let review = "[trigger]\non = \"pull_request\"\n\n[action]\nbot = \"developer\"\n\
                  instruction = \"Review the pull request.\"\n";
    let (theirs, mains) = (only_in("apple", review), only_in(MAIN, review));
    let files = [("any", review), ("theirs", &*theirs), ("mains", &*mains)];
    let fake = FakeGithub::start("acme/shop", TOKEN).await;
    let turns = std::iter::repeat_with(|| FakeTurn::text("Fine.")).take(6);
    let mut d = Daemon::start_with(turns, with(MAC, &files)).await;
    d.github = Some(fake.api.clone());
    d.restart().await;
    let dir = project();
    let (client, mut notes) = d.watcher().await;
    zebra_then_apple(&d, &client, dir.path()).await;
    let connect = json!({ "folder": "app", "repo": "acme/shop", "token": TOKEN });
    let _: GithubConnected = call(&client, method::GITHUB_CONNECT, connect).await;
    let cursor = |c: &forge_store::Connection| forge_store::pulls::cursor(c, "acme/shop");
    let store = d.store();
    harness::eventually("it looks at GitHub", async || {
        store.read(cursor).await.expect("read")
    })
    .await;

    git(dir.path(), &["checkout", "-q", "-b", "fix"]);
    let sha = commit(dir.path(), "src/fix.rs", "fn fix() {}\n");
    fake.add_pull("fix", &sha, "lee", "Fix it");
    started(&client, &mut notes, "any").await;
    tokio::time::sleep(MANY_LOOKS).await;
    let once = |project: &str| (vec![project.to_string()], 1);
    assert_eq!(fired(&client, "any").await, once("zebra"), "the oldest");
    assert_eq!(fired(&client, "theirs").await, once("apple"));
    assert_eq!(fired(&client, "mains").await, (vec![], 0));
}

/// Whatever its rules say, a run's file tools reach nothing of another
/// project's folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_reaches_no_folder_but_its_runs_projects() {
    let mut d = Daemon::start_with([], |f| {
        file_permissions(f, "developer", "read = \"always\"\nwrite = \"always\"");
    })
    .await;
    let both = tempfile::tempdir().expect("a folder");
    let (app, shop) = (both.path().join("app"), both.path().join("shop"));
    forge_testkit::write(&app, "keys.txt", "the main project's\n");
    forge_testkit::write(&shop, "notes.txt", "the shop's\n");
    d.link(&app).await;
    let client = d.client().await;
    link_folder(&client, "shop", &shop).await;
    make_project(&client, "shop", Some("shop")).await;
    let new = json!({ "title": "Look", "project": "shop" });
    let _: CardInfo = call(&client, method::CARD_CREATE, new).await;
    drop(client);
    d.restart().await;

    let (client, mut notes) = d.watcher().await;
    let read = |path: &str| FakeTurn::call("", "read_file", &json!({ "path": path }));
    let written = app.join("planted.txt").display().to_string();
    let plant = json!({ "path": written, "content": "x" });
    d.fake.push([
        read("notes.txt"),
        read("../app/keys.txt"),
        read(&app.join("keys.txt").display().to_string()),
        FakeTurn::call("", "write_file", &plant),
        FakeTurn::text("Done."),
    ]);
    let run = post(&client, "#1", "@developer look around").await.runs[0].number;
    harness::event(&mut notes, "run.completed", &format!("run:{run}")).await;
    let results = last_results(&d);
    assert_eq!(results.len(), 4);
    assert_eq!(results[0], "the shop's\n");
    for refused in &results[1..] {
        assert!(!refused.contains("the main project's"), "{refused}");
        assert!(!refused.starts_with("Wrote"), "{refused}");
    }
    assert!(!app.join("planted.txt").exists(), "{results:?}");
}
