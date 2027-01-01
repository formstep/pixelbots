//! Projects (spec §4.4, ADR 46): each has its board and the folder its
//! bots work in, which is this Mac's (§14.4). What names no project is the
//! main one's, which the factory always has.

use crate::harness::{
    Daemon, MAIN, assert_refused, call, event, link_folder, make_project, next_ask, post, projects,
    refusal, resolve, rpc, run_detail, works_in,
};
use forge_llm::FakeTurn;
use forge_proto::{
    BoardColumn, BoardInfo, BoardSummary, CardColumn, CardInfo, FactorySummary, FolderInfo,
    GrantScope, ProjectInfo, RunStatus, code, method,
};
use serde_json::json;
use std::path::Path;

/// The folders linked on this Mac.
async fn folders(client: &forge::Client) -> Vec<FolderInfo> {
    call(client, method::FOLDER_LIST, json!({})).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_projects_folder_is_where_its_interactive_runs_work() {
    let d = Daemon::start([FakeTurn::text("first"), FakeTurn::text("second")]).await;
    let (client, mut notes) = d.watcher().await;

    // The main project is there from the start. It has no folder yet: a
    // run answers all the same, without files.
    let at_first = projects(&client).await;
    assert_eq!(at_first.len(), 1);
    assert_eq!((at_first[0].name.as_str(), at_first[0].main), (MAIN, true));
    assert_eq!((&at_first[0].folder, &at_first[0].path), (&None, &None));
    let before = post(&client, "all", "@developer hello").await.runs[0].clone();
    assert_eq!(before.project, MAIN);
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", before.number),
    )
    .await;
    assert_eq!(run_detail(&client, before.number).await.workspace, None);

    let checkout = tempfile::tempdir().unwrap();
    let real = checkout.path().canonicalize().unwrap();
    let real = real.display().to_string();
    let linked = link_folder(&client, "app", checkout.path()).await;
    assert_eq!((&linked.path, linked.projects.len()), (&real, 0));
    let main = works_in(&client, MAIN, "app").await;
    assert_eq!(main.folder.as_deref(), Some("app"));
    assert_eq!(main.path.as_ref(), Some(&real));

    let after = post(&client, "all", "@developer again").await;
    assert_eq!(after.runs[0].project, MAIN);
    let detail = run_detail(&client, after.runs[0].number).await;
    assert_eq!(detail.workspace, Some(real));
    assert_eq!(projects(&client).await, [main]);
    assert_eq!(folders(&client).await[0].projects, [MAIN]);

    // The folder is this Mac's: it lives in local.toml, never in the
    // factory.
    let local = std::fs::read_to_string(d.factory_data().join("local.toml")).unwrap();
    assert!(local.contains("[folders.app]"), "{local}");
    let in_factory = std::fs::read_to_string(d.factory_path().join("forge.toml")).unwrap();
    assert!(!in_factory.contains("folders") && !in_factory.contains("projects"));
}

/// A factory is made with its main project: named after the folder with your
/// code, which it works in, or else after the factory.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_factory_has_its_main_project() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let made = tempfile::tempdir().unwrap();
    let code = tempfile::tempdir().unwrap();
    let at = |factory: &str| made.path().join(factory);
    let init = |id: &str, folder: serde_json::Value| json!({ "path": at(id), "id": id, "name": id, "folder": folder });

    // A folder that won't do is told apart from what else may be wrong, and
    // the factory isn't made.
    for (folder, said) in [
        (code.path().join("shpo"), "shpo"),
        (at("acme"), "acme"),
        (d.home.path().to_path_buf(), "Forge's data folder"),
    ] {
        let wrong = init("acme", json!({ "name": "shop", "path": folder }));
        let (code, why) = refusal(&client, method::FACTORY_INIT, wrong).await;
        assert_eq!(code, code::INVALID_FOLDER, "{why}");
        assert!(why.contains(said), "{why}");
    }
    assert!(!at("acme").exists(), "nothing was made");

    let shop = json!({ "name": "shop", "path": code.path() });
    let there = code.path().canonicalize().unwrap().display().to_string();
    for (id, folder, name, path) in [
        ("acme", shop, "shop", Some(there)),
        ("bare", json!(null), "bare", None),
    ] {
        let _: FactorySummary = call(&client, method::FACTORY_INIT, init(id, folder)).await;
        let of = json!({ "factory": id });
        let all: Vec<ProjectInfo> = call(&client, method::PROJECT_LIST, of).await;
        let [main] = all.as_slice() else {
            panic!("one project: {all:?}");
        };
        assert_eq!((main.name.as_str(), main.main), (name, true));
        assert_eq!(main.path, path);
    }
}

/// Several projects may work in one folder: each has its own cards and
/// columns, and the folder is unlinked once none of them names it.
#[tokio::test(flavor = "multi_thread")]
async fn two_projects_in_one_folder_each_have_their_board() {
    let mut d = Daemon::start([]).await;
    let dir = d.new_project(&[]).await;
    let client = d.client().await;
    let new = json!({
        "name": "csv-export", "about": " Orders as CSV. ", "bots": ["developer", "@lead", "lead"],
        "folder": "app", "columns": "Found=backlog,Draft it=ready,To send=in_progress,Sold=done",
    });
    let made: ProjectInfo = call(&client, method::PROJECT_NEW, new).await;
    assert_eq!((made.about.as_str(), made.main), ("Orders as CSV.", false));
    assert_eq!(made.bots, ["developer", "lead"]);
    let at = dir.path().canonicalize().unwrap().display().to_string();
    assert_eq!(made.path, Some(at));
    for new in [
        json!({ "title": "Main's" }),
        json!({ "title": "Export's", "project": "csv-export", "column": "draft-it" }),
    ] {
        let _: CardInfo = call(&client, method::CARD_CREATE, new).await;
    }
    drop(client);

    // After a restart too.
    d.restart().await;
    let client = d.client().await;
    let now = projects(&client).await.remove(1);
    let with_a_card = ProjectInfo {
        open: 1,
        last_at_ms: now.last_at_ms,
        ..made
    };
    assert_eq!(now, with_a_card);
    let boards: Vec<BoardSummary> = call(&client, method::BOARD_LIST, json!({})).await;
    let boards: Vec<_> = boards.iter().map(|b| (&*b.project, &b.numbers)).collect();
    assert_eq!(
        boards,
        [(MAIN, &vec![1]), ("csv-export", &vec![2])],
        "the main one first"
    );
    for (project, title, columns) in [
        (None, "Main's", 5),
        (Some(MAIN), "Main's", 5),
        (Some("csv-export"), "Export's", 4),
    ] {
        let shown: BoardInfo =
            call(&client, method::BOARD_SHOW, json!({ "project": project })).await;
        assert_eq!(shown.project, project.unwrap_or(MAIN));
        let titles: Vec<&str> = shown.cards.iter().map(|c| c.title.as_str()).collect();
        assert_eq!((titles, shown.columns.len()), (vec![title], columns));
    }

    // Both on one board, each in the one of the five its own column acts as.
    let all: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "project": "all" })).await;
    let five: Vec<BoardColumn> = CardColumn::ALL.iter().map(|c| (*c).into()).collect();
    assert_eq!((all.project.as_str(), &all.columns), ("all", &five));
    let each = |b: &BoardInfo| {
        let cards = b.cards.iter();
        let is = |c: &CardInfo| (c.number, c.project.clone(), c.column_id().to_string());
        cards.map(is).collect::<Vec<_>>()
    };
    let there = |n, project: &str, column: &str| (n, project.to_string(), column.to_string());
    let shown = [there(1, MAIN, "backlog"), there(2, "csv-export", "ready")];
    assert_eq!(each(&all), shown);
    // One moved there is in its own project's column.
    let to = json!({ "number": 2, "version": 1, "column": "to-send" });
    let _: CardInfo = call(&client, method::CARD_MOVE, to).await;
    let all: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "project": "all" })).await;
    assert_eq!(each(&all)[1], there(2, "csv-export", "in_progress"));
    let own = json!({ "project": "csv-export" });
    let own: BoardInfo = call(&client, method::BOARD_SHOW, own).await;
    assert_eq!(each(&own), [there(2, "csv-export", "to-send")]);

    let unlink = json!({ "name": "app" });
    let (code, why) = refusal(&client, method::FOLDER_UNLINK, unlink.clone()).await;
    assert_eq!(code, code::CONFLICT);
    assert_eq!(
        why,
        "the projects `test-factory`, `csv-export` work in the folder `app`; give each another \
         first, as with `pixelbots project change test-factory --folder <name>`, or `--folder none`"
    );
    let without = |name: &str| json!({ "name": name, "folder": "clear" });
    let _: ProjectInfo = call(&client, method::PROJECT_CHANGE, without(MAIN)).await;
    let (_, why) = refusal(&client, method::FOLDER_UNLINK, unlink.clone()).await;
    assert!(why.starts_with("the project `csv-export` works"), "{why}");
    let _: ProjectInfo = call(&client, method::PROJECT_CHANGE, without("csv-export")).await;
    let _: FolderInfo = call(&client, method::FOLDER_UNLINK, unlink).await;
    assert_eq!(folders(&client).await, []);
}

/// What a project can't be called, and what it can't be given. Nothing of
/// one that's refused is made.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_is_refused_for_its_name_its_bots_its_folder_and_its_columns() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    make_project(&client, "shop", None).await;
    let before = projects(&client).await;
    for (name, expected, said) in [
        ("shop", code::CONFLICT, "there's a project `shop` already"),
        (MAIN, code::CONFLICT, "already"),
        ("all", code::INVALID_PARAMS, "`all`"),
        ("developer", code::INVALID_PARAMS, "bot"),
        ("80", code::INVALID_PARAMS, "80"),
        ("#80", code::INVALID_PARAMS, "#80"),
        ("@developer", code::INVALID_PARAMS, "@developer"),
        ("Csv Export", code::INVALID_PARAMS, "Csv Export"),
        ("", code::INVALID_PARAMS, ""),
    ] {
        let new = json!({ "name": name });
        let (code, why) = refusal(&client, method::PROJECT_NEW, new).await;
        assert_eq!(code, expected, "{name:?}: {why}");
        assert!(why.contains(said), "{name:?}: {why}");
    }
    let nothing_ready = "Found=backlog,Doing=in_progress,Done=done";
    for (given, expected, said) in [
        (
            json!({ "bots": ["developer", "ghost"] }),
            code::NOT_FOUND,
            "there's no bot `ghost`",
        ),
        (
            json!({ "folder": "docs" }),
            code::NOT_FOUND,
            "no folder `docs` is linked on this Mac; link it with `pixelbots folder link docs <path>`",
        ),
        (
            json!({ "columns": nothing_ready }),
            code::INVALID_PARAMS,
            "`ready`",
        ),
        (
            json!({ "about": "x".repeat(2001) }),
            code::INVALID_PARAMS,
            "at most",
        ),
    ] {
        for (method, name) in [
            (method::PROJECT_NEW, "faq"),
            (method::PROJECT_CHANGE, "shop"),
        ] {
            let mut params = given.clone();
            params["name"] = name.into();
            if method == method::PROJECT_CHANGE && !given["folder"].is_null() {
                params["folder"] = json!({ "to": "docs" });
            }
            let (code, why) = refusal(&client, method, params).await;
            assert_eq!(code, expected, "{method}: {why}");
            assert!(why.contains(said), "{method}: {why}");
        }
    }
    let gone = json!({ "name": "faq", "about": "Questions." });
    let (code, why) = refusal(&client, method::PROJECT_CHANGE, gone).await;
    assert_eq!(code, code::NOT_FOUND);
    assert_eq!(
        why,
        "there's no project `faq`; `pixelbots project list` shows which there are"
    );
    assert_eq!(projects(&client).await, before, "nothing changed");
}

#[tokio::test(flavor = "multi_thread")]
async fn linking_refuses_missing_folders_and_bad_names() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let link = async |name: &str, path: &str| {
        let folder = json!({ "folder": { "name": name, "path": path } });
        let linked = client.call::<_, FolderInfo>(method::FOLDER_LINK, folder);
        rpc(linked.await.expect_err("refused"))
    };
    let missing = link("app", "/no/such/folder").await;
    assert_refused(&missing, code::NOT_FOUND, "/no/such/folder");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    let no_folder = link("app", &file.display().to_string()).await;
    assert_refused(&no_folder, code::INVALID_PARAMS, "isn't a folder");
    let there = dir.path().display().to_string();
    let bad = link("Not A Slug", &there).await;
    assert_refused(&bad, code::INVALID_PARAMS, "Not A Slug");
    let none = link("none", &there).await;
    assert_refused(&none, code::INVALID_PARAMS, "can't be called `none`");
    assert!(folders(&client).await.is_empty(), "nothing was linked");

    link_folder(&client, "app", dir.path()).await;
    let twice = link("shop", &there).await;
    assert_refused(&twice, code::CONFLICT, "is linked already, as `app`");
}

/// A run at work keeps the project's folder where it is; once it has
/// ended the project may work in another one, after a restart too.
#[tokio::test(flavor = "multi_thread")]
async fn a_projects_folder_changes_only_once_nothing_works_there() {
    let turns = [
        FakeTurn::call("", "run_command", &json!({ "command": "pwd" })),
        FakeTurn::text("done"),
        FakeTurn::text("second"),
    ];
    let mut d = Daemon::start(turns).await;
    let app = d.new_project(&[]).await;
    let web = tempfile::tempdir().unwrap();
    let (client, mut notes) = d.watcher().await;
    link_folder(&client, "web", web.path()).await;
    let in_app = app.path().canonicalize().unwrap().display().to_string();
    let in_web = web.path().canonicalize().unwrap().display().to_string();

    let first = post(&client, "all", "@developer where are you?").await.runs[0].number;
    let ask = next_ask(&mut notes).await;
    let elsewhere = tempfile::tempdir().unwrap();
    let moved = elsewhere.path().display().to_string();
    for (method, params, next) in [
        (
            method::PROJECT_CHANGE,
            json!({ "name": MAIN, "folder": { "to": "web" } }),
            "its folder changes once nothing works there",
        ),
        (
            method::PROJECT_CHANGE,
            json!({ "name": MAIN, "folder": "clear" }),
            "its folder changes once nothing works there",
        ),
        (
            method::FOLDER_LINK,
            json!({ "folder": { "name": "app", "path": moved } }),
            "the folder `app` can be elsewhere once nothing works in it",
        ),
    ] {
        let (code, why) = refusal(&client, method, params).await;
        assert_eq!(code, code::CONFLICT, "{why}");
        assert_eq!(
            why,
            format!(
                "run #{first} (waiting) still works in `test-factory`: let it end first, or end \
                 it with `pixelbots run cancel {first}`; {next}"
            )
        );
    }
    // What isn't its folder may change meanwhile.
    let about = json!({ "name": MAIN, "about": "Everything else." });
    let _: ProjectInfo = call(&client, method::PROJECT_CHANGE, about).await;

    resolve(&client, ask, GrantScope::Once, None).await.unwrap();
    event(&mut notes, "run.completed", &format!("run:{first}")).await;
    let ran = run_detail(&client, first).await;
    assert_eq!(ran.workspace, Some(in_app.clone()));
    let last = d.fake.requests().pop().expect("a request");
    let worked = last.messages.iter().any(|m| m.content.contains(&in_app));
    assert!(worked, "its command ran in app: {:?}", last.messages);

    let now = works_in(&client, MAIN, "web").await;
    assert_eq!(now.about, "Everything else.");
    drop((client, notes));
    d.restart().await;
    let client = d.client().await;
    assert_eq!(projects(&client).await, [now]);
    let next = post(&client, "all", "@developer again").await.runs[0].number;
    let detail = run_detail(&client, next).await;
    assert_eq!(detail.workspace, Some(in_web));
}

/// A project that names a folder this Mac hasn't works nowhere: a run for
/// it doesn't start, and says how to link it.
#[tokio::test(flavor = "multi_thread")]
async fn work_for_a_project_whose_folder_isnt_here_says_how_to_link_it() {
    let mut d = Daemon::start([]).await;
    d.project_elsewhere("legacy").await;
    let client = d.client().await;
    let card = json!({ "title": "Old", "project": "legacy", "assignee": { "bot": "developer" } });
    let card: CardInfo = call(&client, method::CARD_CREATE, card).await;
    let ready = json!({ "number": card.number, "version": card.version, "column": "ready" });
    let (code, why) = refusal(&client, method::CARD_MOVE, ready.clone()).await;
    assert_eq!(code, code::CONFLICT);
    assert!(
        why.contains(
            "the project `legacy` works in the folder `legacy`, which isn't linked on this Mac; \
             link it with `pixelbots folder link legacy <path>`"
        ),
        "{why}"
    );

    // Linked as it says, its work goes on.
    let dir = tempfile::tempdir().unwrap();
    d.fake.push([FakeTurn::text("done")]);
    link_folder(&client, "legacy", dir.path()).await;
    let started: CardInfo = call(&client, method::CARD_MOVE, ready).await;
    let run = started.run.expect("it started");
    assert_ne!(run.status, RunStatus::Failed);
    let at = dir.path().canonicalize().unwrap().display().to_string();
    assert_eq!(run_detail(&client, run.number).await.workspace, Some(at));
}

/// Each change of a project says so, so whoever shows its board reads it
/// again; one that changes nothing says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn every_change_to_a_board_s_columns_is_told() {
    let d = Daemon::start([]).await;
    let (client, mut notes) = d.watcher().await;
    let own = "Found=backlog,Go=ready,Work=in_progress,Sold=done";
    let five = "Backlog=backlog,Ready=ready,In progress=in_progress,Review=review,Done=done";
    let told = async || {
        let all = crate::harness::events(&client).await;
        all.iter().filter(|e| e.kind == "project.changed").count()
    };
    for (line, now, times) in [
        (own, Some(own.to_string()), 1),
        (own, Some(own.to_string()), 1),
        (five, None, 2),
        (own, Some(own.to_string()), 3),
    ] {
        let change = json!({ "name": MAIN, "columns": line });
        let changed: ProjectInfo = call(&client, method::PROJECT_CHANGE, change).await;
        assert_eq!((changed.columns, told().await), (now, times), "{line}");
    }
    let said = event(&mut notes, "project.changed", "factory").await;
    assert_eq!(said.data["project"], MAIN);
}

/// A folder in the factory's, or in Forge's data folder, would give bots no
/// file they may change: linking one is refused and says why. A folder that
/// holds the factory, as Forge's own repository holds forge-dev, is fine.
#[tokio::test(flavor = "multi_thread")]
async fn linking_refuses_folders_bots_may_never_touch() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let link = |path: &Path| {
        let folder = json!({ "name": "site", "path": path.display().to_string() });
        json!({ "folder": folder })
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
        let (_, why) = refusal(&client, method::FOLDER_LINK, link(&path)).await;
        assert!(why.contains(what), "{}: {why}", path.display());
    }
    let listed = folders(&client).await;
    assert!(listed.is_empty(), "nothing was linked: {listed:?}");

    let holds_the_factory = factory.parent().unwrap();
    link_folder(&client, "site", holds_the_factory).await;
}
