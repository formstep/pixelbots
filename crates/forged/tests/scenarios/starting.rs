//! A new factory (spec §13.1): it has the starter's lead and no other bot,
//! unless a script names more. It takes nothing over from an earlier factory
//! with its id, and nothing is made of one that's refused.

use crate::bot_refusals::keeps_a_rule_for;
use crate::harness::{
    Daemon, MAIN, approvals, assert_refused, call, history, post, resolve, rpc, runs,
};
use crate::memories::{kept_by, list};
use forge_core::starter;
use forge_proto::{Ask, BotInfo, FactorySummary, GrantScope, MemoryWent, RpcError, code, method};
use serde_json::{Value, json};
use std::path::Path;

/// `factory.init` for the factory `d` serves then, with `more` params.
pub(crate) async fn init(
    d: &Daemon,
    client: &forge::Client,
    more: Value,
) -> Result<FactorySummary, RpcError> {
    let mut params = json!({ "path": d.factory_path(), "id": MAIN, "name": "Shop" });
    let more = more.as_object().expect("params").clone();
    params.as_object_mut().expect("params").extend(more);
    let made = client.call(method::FACTORY_INIT, params).await;
    made.map_err(rpc)
}

/// The factory `d` serves then, for the `code` in a folder called `shop`.
pub(crate) async fn made_for(d: &Daemon, client: &forge::Client, code: &Path) {
    let folder = json!({ "folder": { "name": "shop", "path": code } });
    init(d, client, folder).await.expect("a new factory");
}

pub(crate) async fn bots(client: &forge::Client) -> Vec<String> {
    let bots: Vec<BotInfo> = call(client, method::BOT_LIST, json!({})).await;
    let mut ids: Vec<String> = bots.into_iter().map(|bot| bot.id).collect();
    ids.sort();
    ids
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_factory_has_its_lead_alone_unless_a_script_names_more() {
    let mut all = starter::BOTS.to_vec();
    all.sort_unstable();
    for (named, there) in [
        (json!([]), vec!["lead"]),
        (json!(["tester"]), vec!["lead", "tester"]),
        (json!(["all"]), all),
    ] {
        let d = Daemon::without_a_factory([]).await;
        let client = d.client().await;
        let made = init(&d, &client, json!({ "bots": named })).await;
        assert_eq!(made.expect("a new factory").id, MAIN);
        assert_eq!(bots(&client).await, there);
        let asks = approvals(&client).await;
        assert_eq!(asks, [], "there's nothing to trust, and no code to read");
        assert_eq!(runs(&client).await, [], "none starts by itself");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn improvement_routines_do_not_inherit_an_earlier_factory_switch() {
    use forge_core::routine::Switch;
    let d = after_an_earlier_factory().await;
    init(&d, &d.client().await, json!({"bots": ["process-coach"]}))
        .await
        .unwrap();
    let state = d
        .store()
        .read(|c| forge_store::routines::state(c, "weekly-audit", Switch::Off))
        .await
        .unwrap();
    assert_eq!(state.switch, Switch::Off);
}

/// Each reason it isn't made is said, and nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_factory_that_cant_be_made_writes_nothing() {
    let d = Daemon::without_a_factory([]).await;
    let client = d.client().await;
    let elsewhere = tempfile::tempdir().expect("a folder");
    let gone = elsewhere.path().join("gone");
    for (more, code, says) in [
        (
            json!({ "bots": ["tester", "ghost"] }),
            code::INVALID_PARAMS,
            "the starter has no bot `ghost`",
        ),
        (json!({ "id": "../x" }), code::CONFLICT, "../x"),
        (json!({ "name": " " }), code::CONFLICT, "needs a name"),
        (
            json!({ "folder": { "name": "shop", "path": gone } }),
            code::INVALID_FOLDER,
            "gone",
        ),
    ] {
        let refused = init(&d, &client, more).await.expect_err("refused");
        assert_refused(&refused, code, says);
        assert!(!d.factory_path().exists(), "{says}");
    }

    init(&d, &client, json!({})).await.expect("a new factory");
    let other = elsewhere.path().join("other");
    let same_id = init(&d, &client, json!({ "path": other })).await;
    let refused = same_id.expect_err("its id is taken");
    assert_refused(&refused, code::CONFLICT, "is there already, in ");
    assert!(!other.exists());
}

/// Whether this Mac keeps a rule for `backend-developer`, and its memories: how many
/// there are, and why others went.
async fn left(d: &Daemon, client: &forge::Client) -> (bool, u32, Vec<MemoryWent>) {
    let local = d.factory_data().join("local.toml");
    let text = std::fs::read_to_string(local).expect("local.toml");
    let memories = list(client, "backend-developer").await;
    let gone = memories.gone.into_iter().map(|m| m.gone.how).collect();
    (
        text.contains("[[grants.backend-developer]]"),
        memories.count,
        gone,
    )
}

/// A Mac that keeps a rule and a memory of `backend-developer`, a bot of an earlier
/// factory which it serves no more, and whose folder is gone.
async fn after_an_earlier_factory() -> Daemon {
    let mut d = Daemon::start_with([], |root| {
        let (toml, system) = starter::bot("backend-developer").expect("shipped");
        forge_testkit::write(root, "bots/backend-developer/bot.toml", toml);
        forge_testkit::write(root, "bots/backend-developer/system.md", system);
    })
    .await;
    keeps_a_rule_for(&mut d, "backend-developer", "always").await;
    kept_by(&d, "backend-developer", "Use npm.").await;
    d.store()
        .write(0, |tx| {
            forge_store::routines::switch(tx, "weekly-audit", forge_core::routine::Switch::On)
        })
        .await
        .expect("the earlier factory enabled the audit");
    d.stop().await;
    std::fs::remove_file(d.home.path().join("daemon.toml")).expect("forgotten");
    for entry in std::fs::read_dir(d.factory_path()).expect("the factory") {
        let path = entry.expect("a file").path();
        let gone = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        gone.expect("gone");
    }
    d.boot().await;
    d
}

/// Both are kept by a bot's id: what you allowed an earlier `backend-developer`
/// always, and what it learned, aren't the new one's.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_factorys_bots_have_nothing_of_an_earlier_ones() {
    let d = after_an_earlier_factory().await;
    let client = d.client().await;
    let with_it = json!({ "bots": ["backend-developer"] });
    init(&d, &client, with_it).await.expect("a new factory");
    let went = vec![MemoryWent::EarlierBot];
    assert_eq!(left(&d, &client).await, (false, 0, went));
}

/// The factory isn't made if they can't be dropped, and one that's refused
/// takes nothing away.
#[tokio::test(flavor = "multi_thread")]
async fn a_factory_whose_earlier_ones_rules_or_memories_cant_go_isnt_made() {
    let d = after_an_earlier_factory().await;
    let client = d.client().await;
    let with_it = || json!({ "bots": ["backend-developer"] });
    let refused = async || {
        let made = init(&d, &client, with_it()).await;
        let why = made.expect_err("it isn't made").message;
        assert!(why.starts_with("nothing was made: "), "{why}");
        assert!(!d.factory_path().join("forge.toml").exists());
        why
    };
    let keeps_the_rule = || {
        let local = d.factory_data().join("local.toml");
        let text = std::fs::read_to_string(local).expect("local.toml");
        text.contains("[[grants.backend-developer]]")
    };
    let nameless = json!({ "bots": ["backend-developer"], "name": "" });
    init(&d, &client, nameless).await.expect_err("no name");
    assert!(keeps_the_rule());

    // Forge writes the file beside it first.
    let in_the_way = d.factory_data().join("local.toml.tmp");
    std::fs::create_dir(&in_the_way).expect("a folder");
    let why = refused().await;
    assert!(why.contains("what you allowed"), "{why}");
    assert!(keeps_the_rule());
    std::fs::remove_dir(&in_the_way).expect("removed");

    cut_off(&d, FORGETTING).await;
    let why = refused().await;
    assert!(why.contains("the memories"), "{why}");
    in_store(&d, "DROP TRIGGER cut_off".into()).await;

    let made = init(&d, &client, with_it()).await;
    made.expect("nothing is in the way");
    let went = vec![MemoryWent::EarlierBot];
    assert_eq!(left(&d, &client).await, (false, 0, went));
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

/// What you write to a bot that isn't there yet is kept and starts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_a_bot_the_factory_doesnt_have_starts_nothing() {
    let d = Daemon::without_a_factory([]).await;
    let client = d.client().await;
    init(&d, &client, json!({})).await.expect("a new factory");
    let posted = post(&client, "all", "@backend-developer hello?").await;
    assert!(posted.runs.is_empty(), "{posted:?}");
    assert_eq!(posted.unknown_mentions, ["backend-developer"]);
    let kept = history(&client, "all").await;
    assert!(
        kept.iter().any(|m| m.text == "@backend-developer hello?"),
        "{kept:?}"
    );
}
