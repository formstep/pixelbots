//! Projects: linked per Mac, and interactive runs work in your checkout
//! (spec §7.1, §14.4) of the default one, which you can change.

use crate::harness::{Daemon, assert_refused, event, next_ask, post, resolve, rpc, run_detail};
use forge_llm::FakeTurn;
use forge_proto::{
    BoardInfo, BoardParams, FactoryParams, GrantScope, ProjectDefaultParams, ProjectInfo,
    ProjectLinkParams, code, method,
};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_linked_project_is_where_interactive_runs_work() {
    let d = Daemon::start([FakeTurn::text("first"), FakeTurn::text("second")]).await;
    let (client, mut notes) = d.watcher().await;

    // Without a project a run still answers, with no workspace.
    let before = post(&client, "all", "@developer hello").await;
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", before.runs[0].number),
    )
    .await;
    assert_eq!(
        run_detail(&client, before.runs[0].number).await.workspace,
        None
    );

    let checkout = tempfile::tempdir().unwrap();
    let linked: ProjectInfo = client
        .call(
            method::PROJECT_LINK,
            ProjectLinkParams {
                factory: None,
                project: "app".into(),
                path: checkout.path().display().to_string(),
            },
        )
        .await
        .unwrap();
    assert!(linked.default, "the first project becomes the default");
    let real = checkout.path().canonicalize().unwrap();
    assert_eq!(linked.path, real.display().to_string());

    let after = post(&client, "all", "@developer again").await;
    assert_eq!(after.runs[0].project.as_deref(), Some("app"));
    let detail = run_detail(&client, after.runs[0].number).await;
    assert_eq!(detail.workspace, Some(real.display().to_string()));

    let listed = projects(&client).await;
    assert_eq!(listed, [linked]);

    // The link is this Mac's: it lives in local.toml, never in the factory.
    let local =
        std::fs::read_to_string(d.home.path().join("factories/test-factory/local.toml")).unwrap();
    assert!(local.contains("[projects.app]"), "{local}");
    let in_factory = std::fs::read_to_string(d.factory_path().join("forge.toml")).unwrap();
    assert!(!in_factory.contains("projects"));
}

#[tokio::test(flavor = "multi_thread")]
async fn linking_refuses_missing_folders_and_bad_ids() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let link = |project: &str, path: &str| ProjectLinkParams {
        factory: None,
        project: project.into(),
        path: path.into(),
    };
    let link = async |project: &str, path: &str| {
        let linked = client.call::<_, ProjectInfo>(method::PROJECT_LINK, link(project, path));
        rpc(linked.await.expect_err("refused"))
    };
    let missing = link("app", "/no/such/folder").await;
    assert_refused(&missing, code::NOT_FOUND, "/no/such/folder");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    let no_folder = link("app", &file.display().to_string()).await;
    assert_refused(&no_folder, code::INVALID_PARAMS, "isn't a folder");
    let bad_id = link("Not A Slug", &dir.path().display().to_string()).await;
    assert_refused(&bad_id, code::INVALID_PARAMS, "Not A Slug");
    assert!(projects(&client).await.is_empty(), "nothing was linked");
}

fn to_default(project: &str) -> ProjectDefaultParams {
    ProjectDefaultParams {
        factory: None,
        project: project.into(),
    }
}

/// Links `app`, the default as the first one, and `web`.
async fn link_app_and_web(client: &forge::Client, app: &std::path::Path, web: &std::path::Path) {
    for (project, path) in [("app", app), ("web", web)] {
        let params = ProjectLinkParams {
            factory: None,
            project: project.into(),
            path: path.display().to_string(),
        };
        let linked: ProjectInfo = client
            .call(method::PROJECT_LINK, params)
            .await
            .expect("linked");
        assert_eq!(linked.default, project == "app");
    }
}

/// The projects linked on this Mac.
async fn projects(client: &forge::Client) -> Vec<ProjectInfo> {
    client
        .call(method::PROJECT_LIST, FactoryParams { factory: None })
        .await
        .expect("project.list")
}

/// The default project's id, as `project.list` has it.
async fn default_of(client: &forge::Client) -> Vec<String> {
    let listed = projects(client).await;
    let default = listed.into_iter().filter(|p| p.default);
    default.map(|p| p.id).collect()
}

/// A run at work when the default changes finishes in the project it
/// started in; the next one that names none, and the board, are the new
/// default's, after a restart too.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_default_is_where_the_next_run_works_and_a_started_one_stays() {
    let mut d = Daemon::start([
        FakeTurn::call("", "run_command", &json!({ "command": "pwd" })),
        FakeTurn::text("done"),
        FakeTurn::text("second"),
        FakeTurn::text("third"),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let (app, web) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    link_app_and_web(&client, app.path(), web.path()).await;
    let in_app = app.path().canonicalize().unwrap().display().to_string();
    let in_web = web.path().canonicalize().unwrap().display().to_string();

    let first = post(&client, "all", "@developer where are you?").await.runs[0].number;
    let ask = next_ask(&mut notes).await;
    let made: ProjectInfo = client
        .call(method::PROJECT_DEFAULT, to_default("web"))
        .await
        .unwrap();
    let web_now = ProjectInfo {
        id: "web".into(),
        path: in_web.clone(),
        default: true,
    };
    assert_eq!(made, web_now);
    assert_eq!(default_of(&client).await, ["web"]);
    event(&mut notes, "project.default_set", "factory").await;

    resolve(&client, ask, GrantScope::Once, None).await.unwrap();
    event(&mut notes, "run.completed", &format!("run:{first}")).await;
    let ran = run_detail(&client, first).await;
    assert_eq!(ran.run.project.as_deref(), Some("app"));
    assert_eq!(ran.workspace, Some(in_app.clone()));
    let last = d.fake.requests().pop().expect("a request");
    let worked = last.messages.iter().any(|m| m.content.contains(&in_app));
    assert!(worked, "its command ran in app: {:?}", last.messages);

    let next = post(&client, "all", "@developer again").await;
    assert_eq!(next.runs[0].project.as_deref(), Some("web"));
    let detail = run_detail(&client, next.runs[0].number).await;
    assert_eq!(detail.workspace, Some(in_web));
    let number = next.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    drop((client, notes));

    d.restart().await;
    let client = d.client().await;
    assert_eq!(default_of(&client).await, ["web"], "kept in local.toml");
    let board = BoardParams {
        factory: None,
        project: None,
    };
    let board: BoardInfo = client.call(method::BOARD_SHOW, board).await.unwrap();
    assert_eq!(board.project.as_deref(), Some("web"));
    let third = post(&client, "all", "@developer once more").await;
    assert_eq!(third.runs[0].project.as_deref(), Some("web"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_default_is_only_ever_a_project_linked_here() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let local = d.home.path().join("factories/test-factory/local.toml");
    let (app, web) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    link_app_and_web(&client, app.path(), web.path()).await;
    let before = std::fs::read_to_string(&local).unwrap();
    for (project, refused_as, why) in [
        (
            "docs",
            code::NOT_FOUND,
            "no project `docs` is linked on this Mac; `forge project list` shows which are",
        ),
        ("Not A Slug", code::INVALID_PARAMS, "Not A Slug"),
        ("", code::INVALID_PARAMS, ""),
    ] {
        let refused = client
            .call::<_, ProjectInfo>(method::PROJECT_DEFAULT, to_default(project))
            .await
            .expect_err(project);
        let forge::ClientError::Rpc(refused) = refused else {
            panic!("{project:?}: {refused}");
        };
        assert_eq!(refused.code, refused_as, "{project:?}: {refused:?}");
        assert!(refused.message.contains(why), "{project:?}: {refused:?}");
    }
    assert_eq!(
        std::fs::read_to_string(&local).unwrap(),
        before,
        "nothing changed"
    );
    assert_eq!(default_of(&client).await, ["app"]);
}

/// A project in the factory's folder, or in Forge's data folder, would give
/// bots no file they may change: linking one is refused and says why. A
/// project that holds the factory, as Forge's own repository holds
/// forge-dev, is fine.
#[tokio::test(flavor = "multi_thread")]
async fn linking_refuses_folders_bots_may_never_touch() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let link = |path: &std::path::Path| ProjectLinkParams {
        factory: None,
        project: "site".into(),
        path: path.display().to_string(),
    };
    let factory = d.factory_path().to_path_buf();
    std::fs::create_dir_all(factory.join("knowledge/site")).unwrap();
    let in_another_case = factory.parent().unwrap().join(
        factory
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_uppercase(),
    );
    let data = d.home.path().join("site");
    std::fs::create_dir_all(&data).unwrap();
    let mut refused_paths = vec![
        (factory.clone(), "the factory's own folder"),
        (factory.join("knowledge/site"), "the factory's own folder"),
        (d.home.path().to_path_buf(), "Forge's data folder"),
        (data, "Forge's data folder"),
    ];
    // On a disk that ignores case (a Mac's, by default) it's the factory.
    if in_another_case.exists() {
        refused_paths.push((in_another_case, "the factory's own folder"));
    }
    for (path, what) in refused_paths {
        let refused = client
            .call::<_, ProjectInfo>(method::PROJECT_LINK, link(&path))
            .await
            .expect_err(&path.display().to_string());
        assert!(
            refused.to_string().contains(what),
            "{}: {refused}",
            path.display()
        );
    }
    let listed = projects(&client).await;
    assert!(listed.is_empty(), "nothing was linked: {listed:?}");

    let holds_the_factory = factory.parent().unwrap();
    client
        .call::<_, ProjectInfo>(method::PROJECT_LINK, link(holds_the_factory))
        .await
        .unwrap();
}
