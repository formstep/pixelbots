//! Unlinking a project (spec §14.4): this Mac forgets where it is, its
//! board goes from those shown, and its folder, cards and runs stay. Never
//! while its work goes on, and the default goes last. What bots committed
//! there is asked about as before (`trust.rs`), and its `.env` values stay
//! hidden. Linked again, it starts anew for automations.

use crate::automations::{self, MANY_LOOKS, REVIEW, commit, project, seen, started};
use crate::harness::{
    Daemon, MAC, bot_toml, call, chat_seen, command, event, eventually, git, last_results,
    next_ask, post, refusal, resolve, run_detail, run_to_end, runs,
};
use crate::workflows::{until, workflow};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    BoardInfo, BoardSummary, CardDetail, CardInfo, GrantScope, ProjectInfo, RunStatus,
    WorkflowRunInfo, WorkflowStatus, code, method,
};
use serde_json::json;
use std::path::Path;

async fn link(client: &Client, project: &str, folder: &Path) -> ProjectInfo {
    let link = json!({ "project": project, "path": folder.display().to_string() });
    call(client, method::PROJECT_LINK, link).await
}

pub async fn unlink(client: &Client, project: &str) -> ProjectInfo {
    call(
        client,
        method::PROJECT_UNLINK,
        json!({ "project": project }),
    )
    .await
}

/// What unlinking `project` is refused with.
async fn refused(client: &Client, project: &str) -> (i64, String) {
    refusal(
        client,
        method::PROJECT_UNLINK,
        json!({ "project": project }),
    )
    .await
}

/// The ids of the projects linked here.
async fn linked(client: &Client) -> Vec<String> {
    let projects: Vec<ProjectInfo> = call(client, method::PROJECT_LIST, json!({})).await;
    projects.into_iter().map(|p| p.id).collect()
}

/// Several boards may share one folder, so only the one you name goes.
#[tokio::test(flavor = "multi_thread")]
async fn an_unlinked_project_leaves_the_boards_and_comes_back_with_its_cards() {
    let mut d = Daemon::start([]).await;
    let (client, mut notes) = d.watcher().await;
    let desk = tempfile::tempdir().expect("a folder");
    for board in ["signals", "forums", "prospects"] {
        link(&client, board, desk.path()).await;
    }
    let card = json!({ "project": "forums", "title": "Ask on the forum" });
    let card: CardInfo = call(&client, method::CARD_CREATE, card).await;

    let was = unlink(&client, "forums").await;
    let folder = desk.path().canonicalize().unwrap().display().to_string();
    assert_eq!((was.id.as_str(), was.default), ("forums", false));
    assert_eq!(was.path, folder);
    let said = event(&mut notes, "project.unlinked", "factory").await;
    assert_eq!(said.data, json!({ "project": "forums" }));
    drop((client, notes));

    d.restart().await;
    let client = d.client().await;
    assert_eq!(linked(&client).await, ["prospects", "signals"]);
    let boards: Vec<BoardSummary> = call(&client, method::BOARD_LIST, json!({})).await;
    let shown = boards.iter().map(|b| (b.project.as_deref(), b.linked));
    assert_eq!(
        shown.collect::<Vec<_>>(),
        [
            (None, true),
            (Some("forums"), false),
            (Some("prospects"), true),
            (Some("signals"), true),
        ]
    );
    let (code, why) = refusal(&client, method::BOARD_SHOW, json!({ "project": "forums" })).await;
    assert_eq!(code, code::NOT_FOUND, "{why}");
    let number = json!({ "number": card.number });
    let kept: CardDetail = call(&client, method::CARD_SHOW, number).await;
    assert_eq!(kept.card.project.as_deref(), Some("forums"));
    assert!(desk.path().is_dir());

    link(&client, "forums", desk.path()).await;
    let board: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "project": "forums" })).await;
    let cards: Vec<u64> = board.cards.iter().map(|c| c.number).collect();
    assert_eq!(cards, [card.number], "its board is back as it was");
}

#[tokio::test(flavor = "multi_thread")]
async fn unlinking_refuses_what_isnt_linked_and_the_default_before_the_others() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let (app, web) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    link(&client, "app", app.path()).await;
    link(&client, "web", web.path()).await;
    let local = d.factory_data().join("local.toml");
    let before = std::fs::read_to_string(&local).unwrap();
    for (project, expected, why) in [
        ("docs", code::NOT_FOUND, "no project `docs` is linked"),
        ("Not A Slug", code::INVALID_PARAMS, "Not A Slug"),
        ("", code::INVALID_PARAMS, ""),
        ("app", code::CONFLICT, "make another one the default first"),
    ] {
        let (code, said) = refused(&client, project).await;
        assert_eq!(code, expected, "{project:?}: {said}");
        assert!(said.contains(why), "{project:?}: {said}");
    }
    let elsewhere = json!({ "factory": "nowhere", "project": "web" });
    let (code, said) = refusal(&client, method::PROJECT_UNLINK, elsewhere).await;
    assert_eq!(code, code::NOT_FOUND, "{said}");
    let after = std::fs::read_to_string(&local).unwrap();
    assert_eq!(after, before, "nothing changed");

    unlink(&client, "web").await;
    let last = unlink(&client, "app").await;
    assert!(last.default, "the last one goes, the default or not");
    assert!(linked(&client).await.is_empty());
}

/// A run that waits for you, or that was stopped halfway, still needs its
/// project; one of another project's doesn't hold it.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_with_a_run_that_hasnt_ended_stays_linked() {
    let turns = [command("ls"), FakeTurn::text("done")];
    let d = Daemon::start(turns).await;
    let (client, mut notes) = d.watcher().await;
    let (app, web) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    link(&client, "app", app.path()).await;
    link(&client, "web", web.path()).await;
    let run = post(&client, "all", "@developer look around").await.runs[0].number;
    next_ask(&mut notes).await;
    let made: ProjectInfo = call(
        &client,
        method::PROJECT_DEFAULT,
        json!({ "project": "web" }),
    )
    .await;
    assert!(made.default);

    let (code, why) = refused(&client, "app").await;
    assert_eq!(code, code::CONFLICT);
    assert_eq!(
        why,
        format!(
            "run #{run} (waiting) still works in `app`; let it end first, or end it with `forge \
             run cancel {run}`"
        )
    );
    d.stop_waiting(run).await;
    let (_, why) = refused(&client, "app").await;
    assert!(why.contains("(suspended)"), "{why}");
    assert_eq!(linked(&client).await, ["app", "web"]);

    let _: serde_json::Value = call(&client, method::RUN_CANCEL, json!({ "run": run })).await;
    eventually("the run to be cancelled", async || {
        let all = runs(&client).await;
        all.iter()
            .all(|r| r.status == RunStatus::Cancelled)
            .then_some(())
    })
    .await;
    unlink(&client, "app").await;
    let kept = runs(&client).await;
    assert_eq!(kept[0].project.as_deref(), Some("app"), "its run stays");

    link(&client, "app", app.path()).await;
    let going = post(&client, "all", "@developer once more").await.runs[0].clone();
    assert_eq!(going.project.as_deref(), Some("web"));
    unlink(&client, "app").await;
}

/// Work asked for just as its project is unlinked finds no folder to work
/// in: it fails, and says why. Here the link went from `local.toml` while
/// the run waited.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_project_went_meanwhile_doesnt_work_in_its_folder() {
    let turns = [command("touch made"), FakeTurn::text("done")];
    let mut d = Daemon::start(turns).await;
    let app = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer make it").await;
    let ask = next_ask(&mut notes).await;
    drop((client, notes));
    d.stop().await;
    std::fs::write(d.factory_data().join("local.toml"), "").expect("no project");
    d.boot().await;

    let (client, mut notes) = d.watcher().await;
    resolve(&client, ask, GrantScope::Once, None)
        .await
        .expect("allowed");
    event(&mut notes, "run.failed", "run:1").await;
    let run = run_detail(&client, 1).await.run;
    let why = run.error.unwrap_or_default();
    assert!(
        why.contains("its project isn't linked on this Mac"),
        "{why}"
    );
    assert!(!app.path().join("made").exists(), "it worked there");
}

/// What was committed while it was unlinked is old by the time it's linked
/// again: only what comes after starts an automation.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_linked_again_starts_no_automation_for_what_was_already_there() {
    let turns = [FakeTurn::text("Fine.")];
    let review = [("review-on-commit", REVIEW)];
    let d = Daemon::start_with(turns, automations::with(MAC, &review)).await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    unlink(&client, "app").await;
    let kept = |c: &forge_store::Connection| forge_store::automations::watched_refs(c, "app");
    let kept = d.store().read(kept).await.expect("read");
    assert_eq!(kept, None, "what was seen of it is forgotten");
    commit(dir.path(), "src/lib.rs", "fn while_unlinked() {}\n");
    link(&client, "app", dir.path()).await;
    seen(&d).await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty(), "an old commit started one");

    let sha = commit(dir.path(), "src/lib.rs", "fn after() {}\n");
    started(&client, &mut notes, "review-on-commit").await;
    assert_eq!(runs(&client).await.len(), 1);
    assert!(chat_seen(&d).contains(&sha), "it reviewed another one");
}

/// Linked to another folder, what's there is as old: nothing of it starts
/// an automation.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_linked_to_another_folder_starts_no_automation_for_what_is_there() {
    let review = [("review-on-commit", REVIEW)];
    let turns = [FakeTurn::text("Fine.")];
    let d = Daemon::start_with(turns, automations::with(MAC, &review)).await;
    let (first, second) = (project(), project());
    let old = commit(second.path(), "src/other.rs", "fn other() {}\n");
    d.link(first.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    link(&client, "app", second.path()).await;
    let there = |c: &forge_store::Connection| forge_store::automations::watched_refs(c, "app");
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
async fn a_project_with_a_workflow_run_that_hasnt_ended_stays_linked() {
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
    let start = json!({ "workflow": "feature", "project": "app" });
    let _: WorkflowRunInfo = call(&client, method::WORKFLOW_START, start).await;
    next_ask(&mut notes).await;
    let said = |status: &str| {
        format!(
            "workflow run #1 ({status}) still works in `app`; let it end first, or end it with \
             `forge workflow cancel 1`"
        )
    };
    assert_eq!(
        refused(&client, "app").await,
        (code::CONFLICT, said("running"))
    );
    let one = json!({ "number": 1 });
    let _: WorkflowRunInfo = call(&client, method::WORKFLOW_PAUSE, one.clone()).await;
    assert_eq!(
        refused(&client, "app").await,
        (code::CONFLICT, said("paused"))
    );

    let _: WorkflowRunInfo = call(&client, method::WORKFLOW_CANCEL, one).await;
    until(&client, 1, WorkflowStatus::Cancelled).await;
    eventually("its step's run to end", async || {
        let all = runs(&client).await;
        all.iter()
            .all(|r| r.status == RunStatus::Cancelled)
            .then_some(())
    })
    .await;
    unlink(&client, "app").await;
    assert!(linked(&client).await.is_empty());
}

/// Text from when a project was linked stays, so its `.env` values are
/// known as before: no memory may hold one, and what a run in another
/// checkout of the same repository prints is shown without them.
#[tokio::test(flavor = "multi_thread")]
async fn an_unlinked_projects_secrets_stay_hidden() {
    const VALUE: &str = "tok-4f9a2c7e1b";
    let d = Daemon::start_with([command("cat notes.txt"), FakeTurn::text("done")], |f| {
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
    link(&client, "app", app.path()).await;
    link(&client, "web", &web).await;
    let _: ProjectInfo = call(
        &client,
        method::PROJECT_DEFAULT,
        json!({ "project": "web" }),
    )
    .await;
    unlink(&client, "app").await;

    let memory = json!({ "bot": "developer", "text": format!("The token is {VALUE}") });
    let (_, why) = refusal(&client, method::MEMORY_CREATE, memory).await;
    assert!(why.contains("looks like a secret"), "{why}");
    run_to_end(
        &client,
        &mut notes,
        "@developer read the notes",
        "completed",
    )
    .await;
    let printed = last_results(&d).join("\n");
    assert!(printed.contains("the token is [redacted]"), "{printed}");
    assert!(!d.stored().contains(VALUE));
}
