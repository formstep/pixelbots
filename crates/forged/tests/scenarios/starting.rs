//! First launch (spec §13.1, ADR 22): the `starter` template's bots are
//! suggested from what your project's folder holds, read only with your OK,
//! and the ones you pick are written into the factory as its own.

use crate::bot_refusals::keeps_a_rule_for;
use crate::harness::{Daemon, approvals, git, history, post, resolve, rpc};
use crate::memories::{list, written_by_you};
use forge_proto::{
    Ask, BotInfo, FactoryParams, GrantScope, MemoryWent, StarterAddParams, StarterAdded,
    StarterSuggestParams, StarterSuggestions, code, method,
};
use std::collections::BTreeMap;
use std::path::Path;

/// A factory with no bot but its lead yet, as `forge factory init` makes one.
async fn only_a_lead() -> Daemon {
    Daemon::start_with([], |dir| {
        std::fs::remove_dir_all(dir.join("bots/developer")).expect("no developer");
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
    let d = only_a_lead().await;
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

    // The lead is there already, so it isn't one to add.
    let refused = client
        .call::<_, StarterAdded>(method::STARTER_ADD, add(&ticked, &[]))
        .await
        .map_err(rpc)
        .expect_err("the lead is there");
    let there = "a bot `lead` is in the factory already";
    assert_eq!(refused.message, there);
    let others: Vec<&str> = ticked.iter().copied().filter(|id| *id != "lead").collect();
    let added: StarterAdded = client
        .call(
            method::STARTER_ADD,
            add(&others, &[("developer", mine.clone())]),
        )
        .await
        .expect("starter.add");
    assert_eq!(added.bots.len(), 7);
    assert!(!d.factory_path().join("channels.toml").exists());
    let factory = d.factory_path();
    let written = std::fs::read_to_string(factory.join("bots/developer/bot.toml")).unwrap();
    assert_eq!(written, mine);

    // In force at once, nothing waiting for you to trust it.
    let mut there = bots(&client).await;
    there.sort();
    let mut want: Vec<String> = ticked.iter().map(ToString::to_string).collect();
    want.sort();
    assert_eq!(there, want);
    let asks = approvals(&client).await;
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

/// Memories are kept by a bot's id: what an earlier `developer` learned isn't
/// the new one's, and you still see it for 30 days. One that can't be added
/// takes nothing away.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_you_add_starts_without_an_earlier_ones_memories() {
    let d = only_a_lead().await;
    let client = d.client().await;
    written_by_you(&d, "Use npm.").await;
    let kept = async || {
        let list = list(&client, "developer").await;
        let gone: Vec<_> = list.gone.into_iter().map(|m| m.gone.how).collect();
        (list.count, gone)
    };
    client
        .call::<_, StarterAdded>(method::STARTER_ADD, add(&["developer", "ghost"], &[]))
        .await
        .map_err(rpc)
        .expect_err("there's no ghost");
    assert_eq!(kept().await, (1, vec![]));

    let _: StarterAdded = client
        .call(method::STARTER_ADD, add(&["developer"], &[]))
        .await
        .expect("starter.add");
    assert_eq!(kept().await, (0, vec![MemoryWent::EarlierBot]));
}

/// "Always on this Mac" is kept by a bot's id too: the new `developer` has
/// only the rules you were shown. Another bot's stay, and so do all while a
/// pick is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_you_add_doesnt_get_the_rules_kept_for_an_earlier_one() {
    for mode in ["always", "never"] {
        let mut d = only_a_lead().await;
        for bot in ["developer", "lead"] {
            keeps_a_rule_for(&mut d, bot, mode).await;
        }
        let kept = || {
            let local = d.factory_data().join("local.toml");
            let text = std::fs::read_to_string(local).expect("local.toml");
            ["developer", "lead"].map(|bot| text.contains(&format!("[[grants.{bot}]]")))
        };
        let client = d.client().await;
        client
            .call::<_, StarterAdded>(method::STARTER_ADD, add(&["developer", "ghost"], &[]))
            .await
            .map_err(rpc)
            .expect_err("there's no ghost");
        assert_eq!(kept(), [true, true]);

        let _: StarterAdded = client
            .call(method::STARTER_ADD, add(&["developer"], &[]))
            .await
            .expect("starter.add");
        assert_eq!(kept(), [false, true]);
    }
}

/// The rules can't be dropped: the bot isn't added, and its files go again,
/// so nobody is asked to trust one that would have them.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_whose_kept_rules_cant_go_isnt_added() {
    let mut d = only_a_lead().await;
    keeps_a_rule_for(&mut d, "developer", "always").await;
    // Forge writes the file beside it first.
    let in_the_way = d.factory_data().join("local.toml.tmp");
    std::fs::create_dir(&in_the_way).expect("a folder");
    let client = d.client().await;
    let refused = client
        .call::<_, StarterAdded>(method::STARTER_ADD, add(&["developer"], &[]))
        .await
        .map_err(rpc)
        .expect_err("they can't go");
    assert!(
        refused.message.contains("nothing was added"),
        "{}",
        refused.message
    );
    assert!(!d.factory_path().join("bots/developer").exists());

    std::fs::remove_dir(&in_the_way).expect("removed");
    let _: StarterAdded = client
        .call(method::STARTER_ADD, add(&["developer"], &[]))
        .await
        .expect("nothing is in the way");
}

/// Whether this Mac keeps a rule for `developer`, and how many memories.
async fn left(d: &Daemon, client: &forge::Client) -> (bool, u32) {
    let local = d.factory_data().join("local.toml");
    let text = std::fs::read_to_string(local).expect("local.toml");
    let memories = list(client, "developer").await.count;
    (text.contains("[[grants.developer]]"), memories)
}

/// A factory with only its lead, on a Mac that keeps a rule and a memory of
/// an earlier `developer`.
async fn after_an_earlier_developer() -> Daemon {
    let mut d = only_a_lead().await;
    keeps_a_rule_for(&mut d, "developer", "always").await;
    written_by_you(&d, "Use npm.").await;
    d
}

async fn adding_fails(client: &forge::Client) -> String {
    let added = client.call::<_, StarterAdded>(method::STARTER_ADD, add(&["developer"], &[]));
    added
        .await
        .map_err(rpc)
        .expect_err("it isn't added")
        .message
}

/// forged stops once a new bot's files are written and before they're yours:
/// you're asked to trust them. Your yes gives it neither the rules nor the
/// memories of an earlier bot with its id.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_you_trust_after_its_adding_was_cut_off_has_nothing_of_an_earlier_one() {
    let mut d = after_an_earlier_developer().await;
    let client = d.client().await;
    cut_off(&d, TRUSTING).await;
    adding_fails(&client).await;
    assert!(d.factory_path().join("bots/developer/bot.toml").exists());
    drop(client);
    let client = trusted_after_a_restart(&mut d).await;
    assert!(bots(&client).await.contains(&"developer".to_string()));
    assert_eq!(left(&d, &client).await, (false, 0));
}

/// The write that makes a new bot's files yours, for [`cut_off`].
pub(crate) const TRUSTING: &str = "INSERT ON factory_files";
/// The write that drops memories, for [`cut_off`].
pub(crate) const FORGETTING: &str = "UPDATE OF deleted_at ON memories";

/// From now on the store fails at `write`, as if forged stopped there.
pub(crate) async fn cut_off(d: &Daemon, write: &str) {
    let trigger =
        format!("CREATE TRIGGER cut_off BEFORE {write} BEGIN SELECT RAISE(ABORT, 'cut off'); END");
    in_store(d, trigger).await;
}

async fn in_store(d: &Daemon, sql: String) {
    let run = move |tx: &mut forge_store::Tx<'_>| Ok(tx.conn().execute(&sql, []).map(drop)?);
    d.store().write(1, run).await.expect("the store takes it");
}

/// forged starts again with nothing [`cut_off`], and you say yes to every
/// file it asks you to trust.
pub(crate) async fn trusted_after_a_restart(d: &mut Daemon) -> forge::Client {
    d.stop().await;
    in_store(d, "DROP TRIGGER cut_off".into()).await;
    d.boot().await;
    let client = d.client().await;
    let asks = approvals(&client).await;
    let trusts = asks.iter().filter(|a| matches!(a.ask, Ask::Trust(_)));
    for ask in trusts {
        let yes = resolve(&client, ask.id, GrantScope::Once, None).await;
        yes.expect("trusted");
    }
    client
}

/// The memories can't be dropped: the bot isn't added, and you're told so.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_whose_earlier_ones_memories_cant_go_isnt_added() {
    let d = after_an_earlier_developer().await;
    let client = d.client().await;
    cut_off(&d, FORGETTING).await;
    let why = adding_fails(&client).await;
    assert!(why.contains("nothing was added"), "{why}");
    assert!(!d.factory_path().join("bots/developer").exists());
    assert_eq!(list(&client, "developer").await.count, 1);
}

/// So both go before there's a file of the new one to trust, however soon
/// forged is killed.
#[tokio::test(flavor = "multi_thread")]
async fn what_an_earlier_bot_left_goes_before_a_new_ones_files_are_there() {
    use std::os::unix::fs::PermissionsExt;
    let d = after_an_earlier_developer().await;
    let client = d.client().await;
    let folder = d.factory_path().join("bots");
    let mode = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode));
    mode(0o555).expect("nothing can be written there");
    let why = adding_fails(&client).await;
    mode(0o755).expect("as it was");
    assert!(why.contains("bots/developer can't be written"), "{why}");
    assert_eq!(left(&d, &client).await, (false, 0));
}

/// The earlier `developer` came back, as in a checkout of another branch, and
/// waits for your trust: it keeps what it had.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_came_back_loses_nothing_to_one_you_add() {
    let d = after_an_earlier_developer().await;
    let client = d.client().await;
    let theirs = "[bot]\nid = \"developer\"\nname = \"Developer\"\n";
    forge_testkit::write(d.factory_path(), "bots/developer/bot.toml", theirs);
    forge_testkit::write(d.factory_path(), "bots/developer/system.md", "Build.");
    let why = adding_fails(&client).await;
    assert!(why.contains("in the factory folder already"), "{why}");
    assert_eq!(left(&d, &client).await, (true, 1));
}

/// And so it is in a template's folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_templates_bot_that_came_back_loses_nothing_to_one_you_add() {
    let d = after_an_earlier_developer().await;
    let client = d.client().await;
    let folder = "templates/shop/bots/developer";
    let about = crate::templates::RETRO[0]
        .1
        .replace("\"retro\"", "\"shop\"");
    forge_testkit::write(d.factory_path(), "templates/shop/template.toml", &about);
    let theirs = "[bot]\nid = \"developer\"\nname = \"Developer\"\n";
    forge_testkit::write(d.factory_path(), &format!("{folder}/bot.toml"), theirs);
    forge_testkit::write(d.factory_path(), &format!("{folder}/system.md"), "Build.");
    let why = adding_fails(&client).await;
    assert!(
        why.contains(&format!("{folder} is in the factory folder already")),
        "{why}"
    );
    assert_eq!(left(&d, &client).await, (true, 1));
}

/// Nothing is read unless you name the folder, and never the factory's,
/// your home folder or one in no repository.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_projects_folder_you_name_is_read() {
    let d = only_a_lead().await;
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
    let why = nowhere.unread.expect("why it read nothing");
    assert!(why.contains("the main project has no folder"), "{why}");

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
}

/// The factory's project is the repo read, whichever folder you're in.
#[tokio::test(flavor = "multi_thread")]
async fn the_linked_project_is_the_one_read() {
    let d = only_a_lead().await;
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

/// What you write to a bot that isn't there yet is kept and starts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_a_bot_you_havent_added_starts_nothing() {
    let d = only_a_lead().await;
    let client = d.client().await;
    let posted = post(&client, "all", "@developer hello?").await;
    assert!(posted.runs.is_empty(), "{posted:?}");
    assert_eq!(posted.unknown_mentions, ["developer"]);
    let kept = history(&client, "all").await;
    assert!(
        kept.iter().any(|m| m.text == "@developer hello?"),
        "{kept:?}"
    );
}
