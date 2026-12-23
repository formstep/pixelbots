//! Unlinking a project (spec §14.4): this Mac forgets where it is, its
//! board goes from those shown, and its folder, cards and runs stay. Never
//! while its work goes on, and the default goes last. What bots committed
//! there is asked about as before: `trust.rs`.

use crate::automations::project;
use crate::harness::{Daemon, call, command, event, eventually, next_ask, post, refusal, runs};
use crate::workflows::{until, workflow};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    BoardInfo, BoardSummary, CardDetail, CardInfo, ProjectInfo, RunStatus, WorkflowRunInfo,
    WorkflowStatus, code, method,
};
use serde_json::json;
use std::path::Path;

async fn link(client: &Client, project: &str, folder: &Path) -> ProjectInfo {
    let link = json!({ "project": project, "path": folder.display().to_string() });
    call(client, method::PROJECT_LINK, link).await
}

async fn unlink(client: &Client, project: &str) -> ProjectInfo {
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
