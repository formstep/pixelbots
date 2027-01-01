//! A bot you delete (spec §5, ADR 71) goes with its folder, its memories and
//! what you always allowed it. What it did stays, under its name and face, and
//! whatever still needs it is said and keeps it. A forged killed in the middle
//! is in `survives_kill/deleting_bots.rs`; which rows go is decided in
//! forge-store's `deleted_bots.rs`.

use crate::faces::{committed, faces, joins};
use crate::harness::{
    Daemon, MAIN, approvals, call, command, event, events, eventually, git, history, next_ask,
    next_ask_of, post, projects, qa_bot, refusal, reload, resolve, rpc, runs,
};
use crate::memories::{kept_by, list};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, BotDeletion, BotInfo, CardInfo, FactorySummary, GrantScope, ProjectInfo, code,
    method,
};
use serde_json::{Value, json};
use std::path::Path;

/// The factory in a repository of its own, with qa in it.
fn in_git(factory: &Path) {
    qa_bot(factory);
    git(factory, &["init", "-q"]);
    git(factory, &["add", "."]);
    git(factory, &["commit", "-qm", "factory"]);
}

async fn bots(client: &Client) -> Vec<String> {
    let bots: Vec<BotInfo> = call(client, method::BOT_LIST, json!({})).await;
    bots.into_iter().map(|bot| bot.id).collect()
}

async fn factory(client: &Client) -> FactorySummary {
    let mut all: Vec<FactorySummary> = call(client, method::FACTORY_LIST, Value::Null).await;
    all.remove(0)
}

async fn card(client: &Client, number: u64) -> CardInfo {
    crate::move_cards::card(client, number).await
}

/// Whether `word` is in a file in `folder` or below.
fn on_disk(folder: &Path, word: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false; // gone meanwhile
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            return on_disk(&path, word);
        }
        let bytes = std::fs::read(&path).unwrap_or_default();
        bytes.windows(word.len()).any(|at| at == word.as_bytes())
    })
}

/// Let qa's run by `text` use a command, for good on this Mac.
async fn always_allowed(d: &Daemon, client: &Client, text: &str) {
    let (_watching, mut notes) = d.watcher().await;
    let run = post(client, "all", text).await.runs[0].number;
    let ask = eventually("it asks", async || approvals(client).await.pop()).await;
    let yes = resolve(client, ask.id, GrantScope::Mac, None).await;
    yes.expect("taken");
    event(&mut notes, "run.completed", &format!("run:{run}")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_bot_is_gone_and_what_it_did_stays() {
    let turns = [
        command("true"),
        FakeTurn::text("Tested."),
        command("true"),
        FakeTurn::text("Tested anew."),
    ];
    let mut d = Daemon::start_with(turns, in_git).await;
    let _dir = d.new_project(&[]).await;
    let f = d.factory_path().to_path_buf();
    let client = d.client().await;
    kept_by(&d, "developer", "Use npm.").await;
    always_allowed(&d, &client, "@qa test it").await;
    // Since its run: what a run was given stays with the run.
    kept_by(&d, "qa", "The zebra suite is slow.").await;
    let zoo = json!({ "name": "zoo", "bots": ["developer", "qa"] });
    let _: ProjectInfo = call(&client, method::PROJECT_NEW, zoo).await;
    let new = json!({ "title": "Test the export", "assignee": { "bot": "qa" } });
    let open: CardInfo = call(&client, method::CARD_CREATE, new).await;
    let faces_before = faces(&client).await;
    let before = factory(&client).await;
    assert_eq!(before.deleted_bots, []);

    // Asked, and you say no: nothing went.
    let qa = json!({ "bot": "qa" });
    let expected = BotDeletion {
        bot: "qa".into(),
        folder: "bots/qa".into(),
        committed: true,
        uncommitted: false,
        memories: 1,
        backups: true,
        cards: 1,
        projects: vec!["zoo".into()],
    };
    let would: BotDeletion = call(&client, method::BOT_DELETION, qa.clone()).await;
    assert_eq!(would, expected);
    assert_eq!(bots(&client).await, ["developer", "lead", "qa"]);
    assert_eq!(list(&client, "qa").await.count, 1);
    assert_eq!(card(&client, open.number).await, open);
    assert_eq!(git(&f, &["status", "--porcelain"]), "");

    let (_watching, mut notes) = d.watcher().await;
    let went: BotDeletion = call(&client, method::BOT_DELETE, qa.clone()).await;
    assert_eq!(went, expected);
    let told = event(&mut notes, "bot.deleted", "factory").await;
    assert_eq!(told.data, json!({ "bot": "qa" }));
    assert_eq!(bots(&client).await, ["developer", "lead"]);
    let (code, _) = refusal(&client, method::BOT_DELETE, qa).await;
    assert_eq!(code, code::NOT_FOUND);

    // Its files, as a change that's yours to commit, and that waits for no
    // answer of yours.
    assert!(!f.join("bots/qa").exists());
    let changed = git(&f, &["status", "--porcelain"]);
    assert!(changed.lines().count() == 2, "{changed}");
    for file in ["bots/qa/bot.toml", "bots/qa/system.md"] {
        assert!(changed.contains(&format!("D {file}")), "{changed}");
    }
    reload(&client).await;
    assert_eq!(approvals(&client).await, []);

    // Its name in the projects, and on the card that's still open, which
    // starts nobody in Ready.
    let zoo = projects(&client)
        .await
        .into_iter()
        .find(|p| p.name == "zoo");
    let zoo = zoo.expect("it's there").bots;
    assert!(!zoo.contains(&"qa".to_string()), "{zoo:?}");
    let now = card(&client, open.number).await;
    assert_eq!((now.assignee, now.column), (None, open.column));
    let ready = json!({ "number": now.number, "version": now.version, "column": "ready" });
    let _: CardInfo = call(&client, method::CARD_MOVE, ready).await;
    assert_eq!(runs(&client).await.len(), 1);

    // What it did is as it was, and its face is known.
    assert_eq!(runs(&client).await[0].bot, "qa");
    let said = history(&client, "all").await;
    assert!(said.iter().any(|m| m.text == "Tested."), "{said:?}");
    let gone = factory(&client).await.deleted_bots;
    let [gone] = gone.as_slice() else {
        panic!("{gone:?}");
    };
    let kept = (gone.id.clone(), gone.face.shape, gone.face.hue);
    assert!(faces_before.contains(&kept), "{kept:?}");

    // Its memories, from the disk and its older copies too.
    let log = events(&client).await;
    assert!(!log.iter().any(|e| e.data.to_string().contains("zebra")));
    let data = d.factory_data();
    eventually("no word of its memories is left", async || {
        (!on_disk(&data, "zebra")).then_some(())
    })
    .await;
    assert_eq!(list(&client, "developer").await.count, 1);

    // One of its id begins anew, after a restart too: it's asked about what
    // you had always allowed the other, and it has that one's face.
    drop((client, notes));
    d.restart().await;
    let client = d.client().await;
    joins(&f, "qa");
    committed(&f, &client).await;
    assert_eq!(bots(&client).await, ["developer", "lead", "qa"]);
    let anew = list(&client, "qa").await;
    assert_eq!((anew.count, anew.gone.len()), (0, 0));
    assert_eq!(faces(&client).await, faces_before);
    assert_eq!(factory(&client).await.deleted_bots, []);
    always_allowed(&d, &client, "@qa test it again").await;
}

/// A plan may recreate a deleted id and start its card in the very same
/// transaction that trusts the replacement's files, before its reload.
#[tokio::test(flavor = "multi_thread")]
async fn a_replacement_in_a_plan_can_start_its_first_card() {
    use crate::bot_refusals::{docs, lead, plan_with};
    use crate::plans::{done, in_a_repository, one, propose, proposed, yes};

    let cards = [one("Explain the export", "docs", &[])];
    let turns = [propose(&plan_with(&[docs()], &cards)), done(), done()];
    let (d, _dir) = in_a_repository(turns, |factory| {
        lead(factory);
        joins(factory, "docs");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    kept_by(&d, "docs", "The old bot's memory.").await;
    let _: BotDeletion = call(&client, method::BOT_DELETE, json!({ "bot": "docs" })).await;
    let (id, _) = proposed(&client, &mut notes, "orders as CSV, explained").await;
    yes(&client, id)
        .await
        .expect("the replacement and its card are made together");
    let run = eventually("the replacement works", async || {
        runs(&client)
            .await
            .into_iter()
            .find(|run| run.bot == "docs" && run.card == Some(1))
    })
    .await;
    assert_eq!(run.bot, "docs");
    assert_eq!(list(&client, "docs").await.count, 0);
    assert!(factory(&client).await.deleted_bots.is_empty());
}

/// Its files name whatever can't do without it, each its own way.
fn needed(factory: &Path) {
    for id in ["runs", "steps", "capped"] {
        joins(factory, id);
    }
    for (path, text) in [
        (
            "routines/nightly.toml",
            "[routine]\nname = \"nightly\"\n[trigger]\non = \"commit\"\n\
             [action]\nbot = \"runs\"\ninstruction = \"Look.\"\n",
        ),
        (
            "workflows/fix.toml",
            "[workflow]\nid = \"fix\"\nversion = 1\n\
             [[step]]\nkey = \"do\"\nkind = \"bot\"\nbot = \"steps\"\ninstruction = \"Fix it.\"\n",
        ),
        ("policies/caps.toml", "bots = [\"capped\"]\n"),
    ] {
        forge_testkit::write(factory, path, text);
    }
}

/// Both calls refuse `bot` with these words and this data.
async fn stays(client: &Client, bot: &str, says: &str, data: &Value) {
    for method in [method::BOT_DELETION, method::BOT_DELETE] {
        let refused: Result<Value, _> = client.call(method, json!({ "bot": bot })).await;
        let refused = rpc(refused.expect_err(method));
        assert_eq!(refused.code, code::CONFLICT, "{method}: {refused:?}");
        let words = format!("`{bot}` can't be deleted yet: {says}");
        assert_eq!(refused.message, words, "{method}");
        assert_eq!(refused.data.as_ref(), Some(data), "{method}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_the_factorys_files_name_isnt_deleted() {
    let d = Daemon::start_with([], needed).await;
    let client = d.client().await;
    stays(
        &client,
        "lead",
        "it leads the factory: make another bot the lead first, as `default_bot` under `[chat]` \
         in forge.toml",
        &json!({ "in_the_way": "lead" }),
    )
    .await;
    stays(
        &client,
        "runs",
        "the routine `nightly` names it: change or remove that first",
        &json!({ "in_the_way": "routine", "name": "nightly" }),
    )
    .await;
    stays(
        &client,
        "steps",
        "the workflow `fix` has a step for it: change or remove that first",
        &json!({ "in_the_way": "workflow_file", "name": "fix" }),
    )
    .await;
    stays(
        &client,
        "capped",
        "the policy `caps` names it: take `capped` out of its `bots` first, and if it's the only \
         one there, remove the policy, which would hold for every bot without",
        &json!({ "in_the_way": "policy", "name": "caps" }),
    )
    .await;
    for method in [method::BOT_DELETION, method::BOT_DELETE] {
        let (code, why) = refusal(&client, method, json!({ "bot": "nobody" })).await;
        assert_eq!(
            (code, why.as_str()),
            (code::NOT_FOUND, "there's no bot `nobody`")
        );
    }
    let all = ["capped", "developer", "lead", "runs", "steps"];
    assert_eq!(bots(&client).await, all);
    for bot in all {
        assert!(d.factory_path().join("bots").join(bot).is_dir(), "{bot}");
    }
    let log = events(&client).await;
    assert!(!log.iter().any(|e| e.kind == "bot.deleted"));
}

#[tokio::test(flavor = "multi_thread")]
async fn every_file_that_names_a_bot_is_in_both_refusals() {
    let d = Daemon::start_with([], |factory| {
        needed(factory);
        for path in [
            "routines/nightly.toml",
            "workflows/fix.toml",
            "policies/caps.toml",
        ] {
            let file = factory.join(path);
            let text = std::fs::read_to_string(&file).unwrap();
            forge_testkit::write(
                factory,
                path,
                &text.replace("steps", "runs").replace("capped", "runs"),
            );
        }
        forge_testkit::write(
            factory,
            "routines/after.toml",
            "[routine]\nname = \"after\"\n[trigger]\non = \"commit\"\n\
             [action]\nbot = \"runs\"\ninstruction = \"Look.\"\n",
        );
    })
    .await;
    let client = d.client().await;
    stays(
        &client,
        "runs",
        "change or remove these so they no longer name it:\n\
         routines: `after`, `nightly`\nworkflows: `fix`\npolicies: `caps`\n\
         remove a policy if this leaves its `bots` empty, or it would hold for every bot",
        &json!({ "in_the_way": "references", "references": {
            "routines": ["after", "nightly"], "workflows": ["fix"], "policies": ["caps"]
        } }),
    )
    .await;
    assert!(d.factory_path().join("bots/runs/bot.toml").exists());
    assert!(
        !events(&client)
            .await
            .iter()
            .any(|e| e.kind == "bot.deleted")
    );
}

/// Nothing is stopped by a delete: its run that waits stays, and so does all
/// that's the bot's, until you've answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_whose_work_isnt_over_isnt_deleted() {
    let turns = [command("true"), FakeTurn::text("Tested.")];
    let d = Daemon::start_with(turns, qa_bot).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    kept_by(&d, "qa", "Mine.").await;
    post(&client, "all", "@qa test it").await;
    let ask = next_ask(&mut notes).await;
    stays(
        &client,
        "qa",
        "its run #1 (waiting) isn't over: let it end first, or end it with `pixelbots run cancel 1`",
        &json!({ "in_the_way": "run", "number": 1 }),
    )
    .await;
    assert_eq!(list(&client, "qa").await.count, 1);
    assert!(d.factory_path().join("bots/qa/bot.toml").exists());

    let yes = resolve(&client, ask, GrantScope::Once, None).await;
    yes.expect("taken");
    event(&mut notes, "run.completed", "run:1").await;
    let _: BotDeletion = call(&client, method::BOT_DELETE, json!({ "bot": "qa" })).await;
}

/// Its run is over, and asked you whether its card is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_whose_ask_waits_for_you_isnt_deleted() {
    let d = Daemon::start_with([FakeTurn::text("Tested.")], qa_bot).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let new = json!({ "title": "Test it", "column": "ready", "assignee": { "bot": "qa" } });
    let made: CardInfo = call(&client, method::CARD_CREATE, new).await;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Done)
        .await
        .id;
    stays(
        &client,
        "qa",
        &format!(
            "ask #{ask} waits for your answer: give it first; `pixelbots approval show {ask}` shows it"
        ),
        &json!({ "in_the_way": "asks", "id": ask }),
    )
    .await;

    let yes = resolve(&client, ask, GrantScope::Once, None).await;
    yes.expect("taken");
    let went: BotDeletion = call(&client, method::BOT_DELETE, json!({ "bot": "qa" })).await;
    assert_eq!(went.cards, 0, "it's done");
    let done = card(&client, made.number).await;
    assert_eq!(done.assignee, made.assignee, "and keeps who did it");
}

/// A change of its files you haven't answered isn't lost unseen.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_whose_change_waits_for_you_isnt_deleted() {
    let d = Daemon::start_with([], qa_bot).await;
    let client = d.client().await;
    let toml = "[bot]\nid = \"qa\"\nname = \"Tester\"\n";
    forge_testkit::write(d.factory_path(), "bots/qa/bot.toml", toml);
    let (code, why) = refusal(&client, method::BOT_DELETE, json!({ "bot": "qa" })).await;
    assert_eq!(code, code::CONFLICT);
    assert!(
        why.contains("bots/qa/bot.toml was changed outside Forge"),
        "{why}"
    );
    assert_eq!(bots(&client).await, ["developer", "lead", "qa"]);
}

/// Deleted by hand it goes as ever, and you're asked about its files unless a
/// teammate's commit did it. What this Mac has of it stays, for it to come
/// back to.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_went_without_forge_takes_only_the_bot() {
    for pulled in [true, false] {
        let d = Daemon::start_with([FakeTurn::text("Tested.")], in_git).await;
        let f = d.factory_path().to_path_buf();
        let (client, mut notes) = d.watcher().await;
        kept_by(&d, "qa", "The suite is slow.").await;
        post(&client, "all", "@qa test it").await;
        event(&mut notes, "run.completed", "run:1").await;
        let new = json!({ "title": "Test the export", "assignee": { "bot": "qa" } });
        let made: CardInfo = call(&client, method::CARD_CREATE, new).await;

        std::fs::remove_dir_all(f.join("bots/qa")).expect("removed");
        if pulled {
            committed(&f, &client).await;
        } else {
            reload(&client).await;
            assert_eq!(bots(&client).await, ["developer", "lead"]);
            let ask = next_ask_of(&client, &mut notes, ApprovalKind::Trust)
                .await
                .id;
            let yes = resolve(&client, ask, GrantScope::Once, None).await;
            yes.expect("trusted");
        }
        assert_eq!(bots(&client).await, ["developer", "lead"], "{pulled}");
        assert_eq!(runs(&client).await[0].bot, "qa");
        assert_eq!(card(&client, made.number).await.assignee, made.assignee);
        assert_eq!(factory(&client).await.deleted_bots, []);
        let log = events(&client).await;
        assert!(!log.iter().any(|e| e.kind == "bot.deleted"));

        if !pulled {
            committed(&f, &client).await;
        }
        assert_eq!(approvals(&client).await, [], "{pulled}");
        qa_bot(&f);
        committed(&f, &client).await;
        assert_eq!(list(&client, "qa").await.count, 1, "{pulled}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_factory_outside_git_says_that_no_history_has_the_files() {
    let d = Daemon::start_with([], qa_bot).await;
    let client = d.client().await;
    let qa = json!({ "bot": "qa" });
    let went: BotDeletion = call(&client, method::BOT_DELETE, qa).await;
    assert!(!went.committed);
    assert_eq!((went.memories, went.backups), (0, false));
    let names: Vec<_> = projects(&client)
        .await
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, [MAIN]);
}
