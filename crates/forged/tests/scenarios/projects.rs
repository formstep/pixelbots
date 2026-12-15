//! Projects: linked per Mac, and interactive runs work in your checkout
//! (spec §7.1, §14.4).

use crate::harness::{Daemon, event, post, run_detail};
use forge_llm::FakeTurn;
use forge_proto::{FactoryParams, ProjectInfo, ProjectLinkParams, method};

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

    let listed: Vec<ProjectInfo> = client
        .call(method::PROJECT_LIST, FactoryParams { factory: None })
        .await
        .unwrap();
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
    client
        .call::<_, ProjectInfo>(method::PROJECT_LINK, link("app", "/no/such/folder"))
        .await
        .unwrap_err();
    let dir = tempfile::tempdir().unwrap();
    client
        .call::<_, ProjectInfo>(
            method::PROJECT_LINK,
            link("Not A Slug", &dir.path().display().to_string()),
        )
        .await
        .unwrap_err();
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
    let listed: Vec<ProjectInfo> = client
        .call(method::PROJECT_LIST, FactoryParams { factory: None })
        .await
        .unwrap();
    assert!(listed.is_empty(), "nothing was linked: {listed:?}");

    let holds_the_factory = factory.parent().unwrap();
    client
        .call::<_, ProjectInfo>(method::PROJECT_LINK, link(holds_the_factory))
        .await
        .unwrap();
}
