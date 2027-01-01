//! Unlinking a folder (spec §14.4): this Mac forgets where it is, and what's
//! in it stays, as do the cards and runs of the projects that worked there.
//! Never while a project names it, and a project keeps its folder while its
//! work goes on. What bots committed there is asked about as before
//! (`trust.rs`), and its `.env` values stay hidden. Linked again, it starts
//! anew for routines.

use crate::harness::{
    Daemon, MAC, MAIN, bot_toml, call, chat_seen, command, event, eventually, git, last_results,
    link_folder, next_ask, post, refusal, resolve, run_detail, run_to_end, runs, works_in,
};
use crate::memories::save;
use crate::routines::{self, MANY_LOOKS, REVIEW, commit, project, seen, started};
use crate::workflows::{until, workflow};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    CardDetail, CardInfo, FolderInfo, GrantScope, ProjectInfo, RunStatus, WorkflowRunInfo,
    WorkflowStatus, code, method,
};
use serde_json::json;

/// Take the main project's folder away.
async fn without_folder(client: &Client) -> ProjectInfo {
    let without = json!({ "name": MAIN, "folder": "clear" });
    call(client, method::PROJECT_CHANGE, without).await
}

/// What taking the main project's folder away is refused with.
async fn kept(client: &Client) -> (i64, String) {
    let without = json!({ "name": MAIN, "folder": "clear" });
    refusal(client, method::PROJECT_CHANGE, without).await
}

/// Unlink the folder `app`, once the main project doesn't work there any
/// more.
pub async fn unlink(client: &Client) -> FolderInfo {
    without_folder(client).await;
    call(client, method::FOLDER_UNLINK, json!({ "name": "app" })).await
}

/// The names of the folders linked here.
async fn linked(client: &Client) -> Vec<String> {
    let folders: Vec<FolderInfo> = call(client, method::FOLDER_LIST, json!({})).await;
    folders.into_iter().map(|f| f.name).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unlinked_folder_is_forgotten_here_and_nothing_else_is() {
    let mut d = Daemon::start([]).await;
    let desk = d.new_project(&[("a.txt", "yours")]).await;
    let (client, mut notes) = d.watcher().await;
    let card = json!({ "title": "Ask on the forum" });
    let card: CardInfo = call(&client, method::CARD_CREATE, card).await;

    let was = unlink(&client).await;
    let path = desk.path().canonicalize().unwrap().display().to_string();
    assert_eq!((was.name.as_str(), was.path), ("app", path));
    let said = event(&mut notes, "folder.unlinked", "factory").await;
    assert_eq!(said.data, json!({ "folder": "app" }));
    drop((client, notes));

    d.restart().await;
    let client = d.client().await;
    assert!(linked(&client).await.is_empty());
    assert!(desk.path().join("a.txt").exists());
    let number = json!({ "number": card.number });
    let kept: CardDetail = call(&client, method::CARD_SHOW, number).await;
    assert_eq!(kept.card.project, MAIN);
}

#[tokio::test(flavor = "multi_thread")]
async fn unlinking_refuses_what_isnt_linked_and_what_a_project_names() {
    let mut d = Daemon::start([]).await;
    let _app = d.new_project(&[]).await;
    d.project_elsewhere("legacy").await;
    let client = d.client().await;
    let local = d.factory_data().join("local.toml");
    let before = std::fs::read_to_string(&local).unwrap();
    for (name, expected, why) in [
        ("docs", code::NOT_FOUND, "no folder `docs` is linked"),
        ("Not A Slug", code::INVALID_PARAMS, "Not A Slug"),
        ("", code::INVALID_PARAMS, ""),
        ("app", code::CONFLICT, "the project `test-factory` works"),
        ("legacy", code::CONFLICT, "the project `legacy` works"),
    ] {
        let params = json!({ "name": name });
        let (code, said) = refusal(&client, method::FOLDER_UNLINK, params).await;
        assert_eq!(code, expected, "{name:?}: {said}");
        assert!(said.contains(why), "{name:?}: {said}");
    }
    let elsewhere = json!({ "factory": "nowhere", "name": "app" });
    let (code, said) = refusal(&client, method::FOLDER_UNLINK, elsewhere).await;
    assert_eq!(code, code::NOT_FOUND, "{said}");
    let after = std::fs::read_to_string(&local).unwrap();
    assert_eq!(after, before, "nothing changed");
}

/// A run that waits for you, or that was stopped halfway, still needs its
/// project's folder; one of another project's doesn't hold it.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_with_a_run_that_hasnt_ended_keeps_its_folder() {
    let turns = [command("ls"), FakeTurn::text("done")];
    let d = Daemon::start(turns).await;
    let app = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::make_project(&client, "shop", Some("app")).await;
    let run = post(&client, "all", "@developer look around").await.runs[0].number;
    next_ask(&mut notes).await;
    let shop = json!({ "name": "shop", "folder": "clear" });
    let _: ProjectInfo = call(&client, method::PROJECT_CHANGE, shop).await;

    let (code, why) = kept(&client).await;
    assert_eq!(code, code::CONFLICT);
    assert!(why.starts_with(&format!("run #{run} (waiting)")), "{why}");
    d.stop_waiting(run).await;
    let (_, why) = kept(&client).await;
    assert!(why.contains("(suspended)"), "{why}");

    let _: serde_json::Value = call(&client, method::RUN_CANCEL, json!({ "run": run })).await;
    eventually("the run to be cancelled", async || {
        let all = runs(&client).await;
        all.iter()
            .all(|r| r.status == RunStatus::Cancelled)
            .then_some(())
    })
    .await;
    unlink(&client).await;
    let kept = runs(&client).await;
    assert_eq!(kept[0].project, MAIN, "its run stays");
    assert!(app.path().is_dir());
}

/// Work asked for just as its folder is unlinked finds none to work in: it
/// fails, and says why. Here the link went from `local.toml` while the run
/// waited.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_folder_went_meanwhile_doesnt_work_there() {
    let turns = [command("touch made"), FakeTurn::text("done")];
    let mut d = Daemon::start(turns).await;
    let app = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer make it").await;
    let ask = next_ask(&mut notes).await;
    drop((client, notes));
    d.stop().await;
    std::fs::write(d.factory_data().join("local.toml"), "").expect("no folder");
    d.boot().await;

    let (client, mut notes) = d.watcher().await;
    resolve(&client, ask, GrantScope::Once, None)
        .await
        .expect("allowed");
    event(&mut notes, "run.failed", "run:1").await;
    let run = run_detail(&client, 1).await.run;
    let why = run.error.unwrap_or_default();
    assert!(why.contains("isn't linked on this Mac"), "{why}");
    assert!(!app.path().join("made").exists(), "it worked there");
}

/// What was committed while it was unlinked is old by the time it's linked
/// again: only what comes after starts a routine.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_linked_again_starts_no_routine_for_what_was_already_there() {
    let turns = [FakeTurn::text("Fine.")];
    let review = [("review-on-commit", REVIEW)];
    let d = Daemon::start_with(turns, routines::with(MAC, &review)).await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    unlink(&client).await;
    let kept = |c: &forge_store::Connection| forge_store::routines::watched_refs(c, "app");
    let kept = d.store().read(kept).await.expect("read");
    assert_eq!(kept, None, "what was seen of it is forgotten");
    commit(dir.path(), "src/lib.rs", "fn while_unlinked() {}\n");
    d.link(dir.path()).await;
    seen(&d).await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty(), "an old commit started one");

    let sha = commit(dir.path(), "src/lib.rs", "fn after() {}\n");
    started(&client, &mut notes, "review-on-commit").await;
    assert_eq!(runs(&client).await.len(), 1);
    assert!(chat_seen(&d).contains(&sha), "it reviewed another one");
}

/// Said to be elsewhere, what's there is as old: nothing of it starts a
/// routine.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_linked_elsewhere_starts_no_routine_for_what_is_there() {
    let review = [("review-on-commit", REVIEW)];
    let turns = [FakeTurn::text("Fine.")];
    let d = Daemon::start_with(turns, routines::with(MAC, &review)).await;
    let (first, second) = (project(), project());
    let old = commit(second.path(), "src/other.rs", "fn other() {}\n");
    d.link(first.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    link_folder(&client, "app", second.path()).await;
    let there = |c: &forge_store::Connection| forge_store::routines::watched_refs(c, "app");
    eventually("it looks there", async || {
        let seen = d.store().read(there).await.expect("read")?;
        seen.values().any(|sha| *sha == old).then_some(())
    })
    .await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty(), "an old commit started one");

    let sha = commit(second.path(), "src/other.rs", "fn after() {}\n");
    started(&client, &mut notes, "review-on-commit").await;
    assert!(chat_seen(&d).contains(&sha), "it reviewed another one");
}

/// A workflow run is named before its steps' runs: they end with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_with_a_workflow_run_that_hasnt_ended_keeps_its_folder() {
    let d = Daemon::start_with([command("ls")], |f| {
        workflow(
            f,
            "feature",
            r#"workspace = "branch"

[[step]]
key = "build"
kind = "bot"
bot = "developer"
instruction = "Build it."
"#,
        );
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let start = json!({ "workflow": "feature", "project": MAIN });
    let _: WorkflowRunInfo = call(&client, method::WORKFLOW_START, start).await;
    next_ask(&mut notes).await;
    let said = |status: &str| {
        format!(
            "workflow run #1 ({status}) still works in `test-factory`: let it end first, or end \
             it with `pixelbots workflow cancel 1`; its folder changes once nothing works there"
        )
    };
    assert_eq!(kept(&client).await, (code::CONFLICT, said("running")));
    let one = json!({ "number": 1 });
    let _: WorkflowRunInfo = call(&client, method::WORKFLOW_PAUSE, one.clone()).await;
    assert_eq!(kept(&client).await, (code::CONFLICT, said("paused")));

    let _: WorkflowRunInfo = call(&client, method::WORKFLOW_CANCEL, one).await;
    until(&client, 1, WorkflowStatus::Cancelled).await;
    eventually("its step's run to end", async || {
        let all = runs(&client).await;
        all.iter()
            .all(|r| r.status == RunStatus::Cancelled)
            .then_some(())
    })
    .await;
    unlink(&client).await;
    assert!(linked(&client).await.is_empty());
}

/// Text from when a folder was linked stays, so its `.env` values are
/// known as before: no memory may hold one, and what a run in another
/// checkout of the same repository prints is shown without them.
#[tokio::test(flavor = "multi_thread")]
async fn an_unlinked_folders_secrets_stay_hidden() {
    const VALUE: &str = "tok-4f9a2c7e1b";
    let turns = [
        command("cat notes.txt"),
        FakeTurn::text("done"),
        save(&format!("The token is {VALUE}"), &[]),
        FakeTurn::text("not saved"),
    ];
    let d = Daemon::start_with(turns, |f| {
        let cat = "[permissions]\ncommands = [{ rule = \"cat …\", mode = \"always\" }]";
        bot_toml(f, "developer", cat);
    })
    .await;
    let app = project();
    forge_testkit::write(app.path(), ".env", &format!("API_TOKEN={VALUE}\n"));
    let elsewhere = tempfile::tempdir().expect("a folder");
    let web = elsewhere.path().join("web");
    git(
        app.path(),
        &["worktree", "add", "-q", &web.display().to_string()],
    );
    forge_testkit::write(&web, "notes.txt", &format!("the token is {VALUE}\n"));
    let (client, mut notes) = d.watcher().await;
    d.link(app.path()).await;
    unlink(&client).await;
    link_folder(&client, "web", &web).await;
    works_in(&client, MAIN, "web").await;

    let asks = "@developer read the notes";
    run_to_end(&client, &mut notes, asks, "completed").await;
    let printed = last_results(&d).join("\n");
    assert!(printed.contains("the token is [redacted]"), "{printed}");
    assert!(!d.stored().contains(VALUE));

    run_to_end(&client, &mut notes, "@developer remember it", "completed").await;
    let said = last_results(&d).join("\n");
    assert!(said.contains("Nothing was saved: "), "{said}");
    assert!(said.contains("looks like a secret"), "{said}");
    assert_eq!(crate::memories::list(&client, "developer").await.count, 0);
}
