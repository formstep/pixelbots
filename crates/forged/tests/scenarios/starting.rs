//! First launch (spec §13.1, ADR 22): the `starter` template's bots are
//! suggested from what your project's folder holds, read only with your OK,
//! and the ones you pick are written into the factory as its own.

use crate::harness::{Daemon, git, post};
use crate::templates::waiting;
use forge_proto::{
    Ask, BotInfo, ChannelInfo, FactoryParams, RpcError, StarterAddParams, StarterAdded,
    StarterSuggestParams, StarterSuggestions, code, method,
};
use std::collections::BTreeMap;
use std::path::Path;

fn rpc(e: forge::ClientError) -> RpcError {
    match e {
        forge::ClientError::Rpc(rpc) => rpc,
        other => panic!("forged went away: {other}"),
    }
}

/// A factory with no bots yet, as `forge factory init` makes one.
async fn empty() -> Daemon {
    Daemon::start_with([], |dir| {
        std::fs::remove_dir_all(dir.join("bots")).expect("no bots");
        let forge_toml =
            forge_testkit::FORGE_TOML.replace("[chat]\ndefault_bot = \"product-owner\"\n", "");
        forge_testkit::write(dir, "forge.toml", &forge_toml);
        forge_testkit::write(dir, "channels.toml", "[[channel]]\nname = \"all\"\n");
    })
    .await
}

/// The repo of `docs/design/Launch.html`.
fn shop() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a repo");
    let top = dir.path();
    git(top, &["init", "-q"]);
    forge_testkit::write(top, "api/Cargo.toml", "[package]\nname = \"api\"\n");
    forge_testkit::write(
        top,
        "web/package.json",
        r#"{ "devDependencies": { "@playwright/test": "1", "typescript": "5", "react": "19" } }"#,
    );
    forge_testkit::write(top, ".github/workflows/ci.yml", "on: push\n");
    dir
}

async fn suggest(
    client: &forge::Client,
    folder: Option<&Path>,
    answer: &str,
) -> StarterSuggestions {
    let params = StarterSuggestParams {
        read: folder.is_some(),
        folder: folder.map(|f| f.display().to_string()),
        answer: answer.into(),
        ..Default::default()
    };
    client
        .call(method::STARTER_SUGGEST, params)
        .await
        .expect("starter.suggest")
}

fn add(bots: &[&str], narrowed: &[(&str, String)]) -> StarterAddParams {
    StarterAddParams {
        factory: None,
        bots: bots.iter().map(ToString::to_string).collect(),
        narrowed: narrowed
            .iter()
            .map(|(id, text)| ((*id).to_string(), text.clone()))
            .collect(),
    }
}

async fn bots(client: &forge::Client) -> Vec<String> {
    let bots: Vec<BotInfo> = client
        .call(method::BOT_LIST, FactoryParams { factory: None })
        .await
        .expect("bot.list");
    bots.into_iter().map(|b| b.id).collect()
}

/// The starter's `bot.toml` for `id`, as `starter.suggest` gives it.
fn theirs(shown: &StarterSuggestions, id: &str) -> String {
    let bot = shown
        .bots
        .iter()
        .find(|b| b.id == id)
        .expect("a starter bot");
    bot.bot_toml.clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bots_you_pick_are_added_as_the_factorys_own() {
    let d = empty().await;
    let client = d.client().await;
    let repo = shop();
    let answer = "Turn my requests into working features, review and test every change, and keep \
                  an eye on production.";
    let shown = suggest(&client, Some(repo.path()), answer).await;
    assert_eq!(
        shown.found.as_deref(),
        Some(
            "a Rust project in api/ with cargo test, a TypeScript web app in web/ with \
             Playwright tests, and CI on GitHub Actions"
        )
    );
    let ticked: Vec<&str> = shown
        .bots
        .iter()
        .filter(|b| b.ticked)
        .map(|b| b.id.as_str())
        .collect();
    let architect = shown.bots.iter().find(|b| b.id == "architect").unwrap();
    assert_eq!(
        (architect.ticked, architect.why.as_deref()),
        (false, Some("add later if the codebase grows"))
    );
    let developer = shown.bots.iter().find(|b| b.id == "developer").unwrap();
    assert_eq!(
        developer.permissions,
        "edits files, commits on its branch, asks before it pushes, asks before commands"
    );

    // developer narrowed: it asks before it edits files.
    let mine = theirs(&shown, "developer").replace(
        "files = { read = \"always\", write = \"always\"",
        "files = { read = \"always\", write = \"ask\"",
    );
    let checked = StarterSuggestParams {
        narrowed: BTreeMap::from([("developer".to_string(), mine.clone())]),
        ..Default::default()
    };
    let rechecked: StarterSuggestions =
        client.call(method::STARTER_SUGGEST, checked).await.unwrap();
    let developer = rechecked.bots.iter().find(|b| b.id == "developer").unwrap();
    assert!(developer.refused.is_empty(), "{developer:?}");
    assert!(
        developer
            .permissions
            .starts_with("asks before it edits files")
    );

    let added: StarterAdded = client
        .call(
            method::STARTER_ADD,
            add(&ticked, &[("developer", mine.clone())]),
        )
        .await
        .expect("starter.add");
    assert_eq!(added.bots.len(), 8);
    assert!(added.files.contains(&"channels.toml".to_string()));
    let factory = d.factory_path();
    let written = std::fs::read_to_string(factory.join("bots/developer/bot.toml")).unwrap();
    assert_eq!(written, mine);

    // In force at once, nothing waiting for you to trust it; retro-bot has
    // #retro, and #all is as it was.
    let mut there = bots(&client).await;
    there.sort();
    let mut want: Vec<String> = ticked.iter().map(ToString::to_string).collect();
    want.sort();
    assert_eq!(there, want);
    let channels: Vec<ChannelInfo> = client
        .call(method::CHANNEL_LIST, FactoryParams { factory: None })
        .await
        .expect("channel.list");
    let retro = channels.iter().find(|c| c.name == "retro").expect("#retro");
    assert_eq!(retro.members, ["retro-bot"]);
    assert!(channels.iter().any(|c| c.name == "all"));
    let asks = waiting(&client).await;
    assert!(
        !asks.iter().any(|a| matches!(a.ask, Ask::Trust(_))),
        "{asks:?}"
    );

    // Added later, alone: architect.
    let later: StarterAdded = client
        .call(method::STARTER_ADD, add(&["architect"], &[]))
        .await
        .expect("added later");
    assert_eq!(
        later.files,
        ["bots/architect/bot.toml", "bots/architect/system.md"]
    );
}

/// Nothing is read unless you name the folder, and never the factory's,
/// your home folder or one in no repository.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_projects_folder_you_name_is_read() {
    let d = empty().await;
    let client = d.client().await;
    let none = suggest(&client, None, "").await;
    assert_eq!((none.folder, none.found, none.unread), (None, None, None));
    assert_eq!(none.bots.len(), 9);

    // Named but not OK'd: said, not read.
    let repo = shop();
    let named = StarterSuggestParams {
        folder: Some(repo.path().display().to_string()),
        ..Default::default()
    };
    let named: StarterSuggestions = client.call(method::STARTER_SUGGEST, named).await.unwrap();
    assert_eq!(named.folder, Some(repo.path().display().to_string()));
    assert_eq!((named.found, named.unread), (None, None));
    // OK'd with no folder: nothing to read.
    let nowhere = StarterSuggestParams {
        read: true,
        ..Default::default()
    };
    let nowhere: StarterSuggestions = client.call(method::STARTER_SUGGEST, nowhere).await.unwrap();
    assert_eq!(nowhere.found, None);
    assert!(nowhere.unread.unwrap().contains("no project is linked"));

    let says = |shown: StarterSuggestions| {
        assert_eq!(shown.found, None);
        shown.unread.expect("why it read nothing")
    };
    let factory = d.factory_path().to_path_buf();
    let why = says(suggest(&client, Some(&factory), "").await);
    assert!(why.contains("is the factory's folder"), "{why}");
    std::fs::create_dir(factory.join("inner")).unwrap();
    let why = says(suggest(&client, Some(&factory.join("inner")), "").await);
    assert!(why.contains("is the factory's folder"), "{why}");
    let plain = tempfile::tempdir().unwrap();
    forge_testkit::write(plain.path(), "Cargo.toml", "");
    let why = says(suggest(&client, Some(plain.path()), "").await);
    assert!(why.contains("isn't in a repository"), "{why}");
    let why = says(suggest(&client, Some(Path::new("relative/x")), "").await);
    assert!(why.contains("isn't a full path"), "{why}");
    let why = says(suggest(&client, Some(Path::new("/")), "").await);
    assert!(why.contains("isn't a project's folder"), "{why}");
    let gone = plain.path().join("gone");
    let why = says(suggest(&client, Some(&gone), "").await);
    assert!(why.contains("can't find"), "{why}");
    // Forge says why before it would ask, so it doesn't ask.
    let unasked = StarterSuggestParams {
        folder: Some(plain.path().display().to_string()),
        ..Default::default()
    };
    let unasked: StarterSuggestions = client
        .call(method::STARTER_SUGGEST, unasked)
        .await
        .expect("named");
    assert_eq!(unasked.found, None);
    let why = unasked.unread.expect("why it won't read it");
    assert!(why.contains("isn't in a repository"), "{why}");
}

/// Each reason a pick isn't added is said, and nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_pick_that_cant_be_added_writes_nothing() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = suggest(&client, None, "").await;
    let wider = theirs(&shown, "reviewer").replace("delete = \"never\"", "delete = \"always\"");
    let unloadable = theirs(&shown, "qa").replace(
        "[permissions]\n",
        "[permissions]\nmcp = [{ server = \"slack\", mode = \"never\" }]\n",
    );
    let cases = [
        (add(&[], &[]), "no bots to add"),
        (add(&["ghost"], &[]), "the starter has no bot `ghost`"),
        (add(&["qa", "qa"], &[]), "`qa` is named twice"),
        (
            add(&["developer"], &[]),
            "a bot `developer` is in the factory already",
        ),
        (add(&["reviewer"], &[("reviewer", wider)]), "reviewer: "),
        (
            add(&["qa"], &[("reviewer", theirs(&shown, "reviewer"))]),
            "`reviewer` was narrowed, but isn't one of the bots to add",
        ),
        (add(&["qa"], &[("qa", unloadable)]), "slack"),
    ];
    let before = bots(&client).await;
    for (params, says) in cases {
        let refused = client
            .call::<_, StarterAdded>(method::STARTER_ADD, params.clone())
            .await
            .map_err(rpc)
            .expect_err("refused");
        assert!(
            refused.message.contains(says),
            "{params:?}: {}",
            refused.message
        );
        assert!(
            matches!(refused.code, code::INVALID_PARAMS | code::CONFLICT),
            "{refused:?}"
        );
    }
    assert_eq!(bots(&client).await, before);
    for id in ["qa", "reviewer", "ghost"] {
        assert!(!d.factory_path().join("bots").join(id).exists(), "{id}");
    }

    // channels.toml changed outside Forge isn't written over for #retro.
    let channels = d.factory_path().join("channels.toml");
    let mut text = std::fs::read_to_string(&channels).unwrap();
    text.push_str("\n# mine\n");
    std::fs::write(&channels, &text).unwrap();
    let refused = client
        .call::<_, StarterAdded>(method::STARTER_ADD, add(&["retro-bot"], &[]))
        .await
        .map_err(rpc)
        .expect_err("refused");
    assert!(
        refused.message.contains("channels.toml"),
        "{}",
        refused.message
    );
    assert!(!d.factory_path().join("bots/retro-bot").exists());
    assert_eq!(std::fs::read_to_string(&channels).unwrap(), text);
}

/// The factory's project is the repo read, whichever folder you're in.
#[tokio::test(flavor = "multi_thread")]
async fn the_linked_project_is_the_one_read() {
    let d = empty().await;
    let repo = shop();
    d.link(repo.path()).await;
    let client = d.client().await;
    let elsewhere = tempfile::tempdir().expect("a folder");
    let named = StarterSuggestParams {
        folder: Some(elsewhere.path().display().to_string()),
        ..Default::default()
    };
    let named: StarterSuggestions = client
        .call(method::STARTER_SUGGEST, named)
        .await
        .expect("named");
    let linked = repo.path().canonicalize().expect("the repo");
    assert_eq!(named.folder, Some(linked.display().to_string()));
    // A yes to the folder you're in isn't one to the project linked.
    let shown = suggest(&client, Some(elsewhere.path()), "").await;
    assert_eq!(shown.found, None);
    let why = shown.unread.expect("why");
    assert!(why.contains("you said yes to another folder"), "{why}");
    let shown = suggest(&client, Some(&linked), "").await;
    assert!(
        shown
            .found
            .expect("read")
            .starts_with("a Rust project in api/")
    );
}

/// With no bots yet, what you write in #all is kept and starts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_with_no_bots_to_read_it_starts_nothing() {
    let d = empty().await;
    let client = d.client().await;
    let posted = post(&client, "all", "@developer hello?").await;
    assert!(posted.runs.is_empty(), "{posted:?}");
    assert_eq!(posted.unknown_mentions, ["developer"]);
}
