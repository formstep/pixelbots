//! A real daemon and scripted developers sharing an opt-in queue.

use crate::harness::{Daemon, MAC, call, command, event, eventually, next_ask, resolve, runs};
use crate::routines::{MANY_LOOKS, project, with};
use crate::routines_by_hand::by_hand;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    CardColumn, CardDetail, CardInfo, GrantScope, RoutineInfo, RoutinesPaused, RunStatus, method,
};
use serde_json::{Value, json};
use std::path::Path;

const WORK: &str = r#"[trigger]
on = "backlog"
project = "test-factory"
label = "develop"
[action]
bot = "developer"
instruction = "Test the change."
"#;

fn setup(factory: &Path) {
    forge_testkit::write(
        factory,
        "bots/second/bot.toml",
        "[bot]\nid = \"second\"\nname = \"Second developer\"\n",
    );
    forge_testkit::write(factory, "bots/second/system.md", "Develop and test.");
    let second = WORK.replace("\"developer\"", "\"second\"");
    with(MAC, &[("first", WORK), ("second", &second)])(factory);
}

async fn make(client: &Client, fields: Value) -> CardInfo {
    let mut card = json!({"title":"Work", "labels":["develop"]});
    for (name, value) in fields.as_object().expect("card fields") {
        card[name] = value.clone();
    }
    call(client, method::CARD_CREATE, card).await
}

async fn show(client: &Client, n: u64) -> CardInfo {
    let detail: CardDetail = call(client, method::CARD_SHOW, json!({"number":n})).await;
    detail.card
}

async fn move_to(client: &Client, number: u64, column: &str) {
    let version = show(client, number).await.version;
    let _: CardInfo = call(
        client,
        method::CARD_MOVE,
        json!({ "number":number, "version":version, "column":column }),
    )
    .await;
}

async fn pause(client: &Client) {
    let _: RoutinesPaused = call(client, method::ROUTINE_PAUSE_ALL, json!({})).await;
}

async fn resume(client: &Client) {
    let () = call(client, method::ROUTINE_RESUME_ALL, json!({})).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_owner_keeps_their_card_while_an_idle_peer_takes_independent_work() {
    let d = Daemon::start_with(
        [
            command("cargo test"),
            FakeTurn::call(
                "",
                "ask_bot",
                &json!({"bot":"developer","question":"Does #1 change the docs?"}),
            ),
            FakeTurn::text("No, I am only changing the API."),
            FakeTurn::text("Second delivered."),
            FakeTurn::text("First delivered."),
        ],
        setup,
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let first = make(
        &client,
        json!({"assignee":{"bot":"developer"}, "labels":["develop","area:API"]}),
    )
    .await;
    let ask = next_ask(&mut notes).await;
    assert_eq!(
        show(&client, first.number).await.column,
        CardColumn::InProgress
    );
    let unscoped = make(&client, json!({"priority":"urgent"})).await;
    let dependent = make(
        &client,
        json!({"priority":"urgent","blocked_by":[first.number],"labels":["develop","area:web"]}),
    )
    .await;
    let overlap = make(
        &client,
        json!({"priority":"high","labels":["develop","area:api","area:ui"]}),
    )
    .await;
    let pinned = make(
        &client,
        json!({"assignee":{"bot":"developer"},"labels":["develop","area:pinned"]}),
    )
    .await;
    let separate = make(
        &client,
        json!({"description":"Check #1","labels":["develop","area:docs"]}),
    )
    .await;
    event(&mut notes, "run.completed", "run:2").await;
    let all = runs(&client).await;
    assert_eq!(all.len(), 3);
    let asked = all.iter().find(|r| r.number == 3).unwrap();
    assert_eq!(
        (asked.bot.as_str(), asked.mode.as_str()),
        ("developer", "question")
    );
    let brief = crate::harness::asked(&d, 1);
    assert!(brief.contains("No recorded blockers."), "{brief}");
    assert!(brief.contains("No declared area conflict"), "{brief}");
    assert!(!brief.contains("check the board"), "{brief}");
    assert!(
        brief.contains("#1 (developer)") && brief.contains("ask_bot"),
        "{brief}"
    );
    let answer = d
        .store()
        .read(|c| forge_store::runs::by_number(c, 3))
        .await
        .unwrap()
        .unwrap();
    assert!(answer.unattended());
    assert_eq!(answer.routine.as_deref(), Some("second"));
    let peer = all.iter().find(|r| r.number == 2).unwrap();
    assert_eq!(
        (peer.bot.as_str(), peer.card),
        ("second", Some(separate.number))
    );
    assert_eq!(
        (peer.authorization.as_str(), peer.mode.as_str()),
        ("standing_policy", "automated")
    );
    assert_eq!(
        all.iter().find(|r| r.number == 1).unwrap().status,
        RunStatus::Waiting
    );
    for card in [dependent, overlap, pinned, unscoped] {
        assert_eq!(show(&client, card.number).await.column, CardColumn::Backlog);
    }
    pause(&client).await;
    resolve(&client, ask, GrantScope::Deny, None).await.unwrap();
    event(&mut notes, "run.completed", "run:1").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_batch_keeps_the_specialist_free_and_advances_only_after_done() {
    let mut d = Daemon::start_with(["A", "B", "C"].map(FakeTurn::text), setup).await;
    let (client, _) = d.watcher().await;
    pause(&client).await;
    let pool = make(&client, json!({"labels":["develop","area:docs"]})).await;
    let owner = make(
        &client,
        json!({"assignee":{"bot":"developer"},"labels":["develop","area:api"]}),
    )
    .await;
    let later = make(
        &client,
        json!({"priority":"urgent","blocked_by":[owner.number],"labels":["develop","area:ios"]}),
    )
    .await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty());
    resume(&client).await;
    eventually("both developers finish", async || {
        let all = runs(&client).await;
        (all.len() == 2 && all.iter().all(|r| r.status == RunStatus::Completed)).then_some(())
    })
    .await;
    let requests = crate::harness::asked_with(&d, "Other work on this board");
    for request in &requests {
        assert!(request.contains("Name the files and behavior"), "{request}");
        assert!(
            request.contains("A reply cannot override a blocker"),
            "{request}"
        );
    }
    assert!(
        requests.iter().any(|s| s.contains("#1 (second)")),
        "{requests:?}"
    );
    assert!(
        requests.iter().any(|s| s.contains("#2 (developer)")),
        "{requests:?}"
    );
    assert_eq!(show(&client, pool.number).await.run.unwrap().bot, "second");
    assert_eq!(
        show(&client, owner.number).await.run.unwrap().bot,
        "developer"
    );
    assert_eq!(show(&client, later.number).await.waits_for, [owner.number]);
    move_to(&client, owner.number, "done").await;
    eventually("Done releases the dependent", async || {
        let run = show(&client, later.number).await.run?;
        (run.status == RunStatus::Completed).then_some(())
    })
    .await;
    let brief = crate::harness::asked(&d, 2);
    assert!(
        brief.contains("All recorded blockers were Done (#2)."),
        "{brief}"
    );
    assert!(brief.contains("No declared area conflict"), "{brief}");
    move_to(&client, pool.number, "backlog").await;
    d.restart().await;
    let (client, _) = d.watcher().await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn switches_ownership_and_the_pool_label_are_honoured() {
    let d = Daemon::start_with([FakeTurn::text("Picked.")], with(MAC, &[("first", WORK)])).await;
    let (client, mut notes) = d.watcher().await;
    let _: RoutineInfo = call(&client, method::ROUTINE_DISABLE, json!({"name":"first"})).await;
    make(&client, json!({"labels":["ios"]})).await;
    make(&client, json!({"assignee":{"bot":"lead"}})).await;
    make(&client, json!({"assignee":"you"})).await;
    let yes = make(&client, json!({})).await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty());
    assert!(
        by_hand(&client, "first")
            .await
            .unwrap_err()
            .contains("automatically")
    );
    let _: RoutineInfo = call(&client, method::ROUTINE_ENABLE, json!({"name":"first"})).await;
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(runs(&client).await[0].card, Some(yes.number));
}

#[tokio::test(flavor = "multi_thread")]
async fn one_slot_refills_in_priority_order_and_rotates_idle_bots() {
    let d = Daemon::start_with(["One", "Two", "Three"].map(FakeTurn::text), |factory| {
        setup(factory);
        let config = format!(
            "{}\n[budgets]\nmax_concurrent_runs = 1\n[routines]\nhost = \"{MAC}\"\n",
            forge_testkit::FORGE_TOML
        );
        forge_testkit::write(factory, "forge.toml", &config);
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    pause(&client).await;
    // All three could run in parallel if the factory had enough slots.
    let low = make(
        &client,
        json!({"priority":"low","labels":["develop","area:web"]}),
    )
    .await;
    let first = make(
        &client,
        json!({"priority":"high","labels":["develop","area:api"]}),
    )
    .await;
    let second = make(
        &client,
        json!({"priority":"high","labels":["develop","area:docs"]}),
    )
    .await;
    resume(&client).await;
    event(&mut notes, "run.completed", "run:3").await;
    let mut log = crate::harness::events(&client).await;
    log.sort_by_key(|e| e.seq);
    let starts = log
        .iter()
        .filter(|e| matches!(e.kind.as_str(), "run.queued" | "run.completed"))
        .map(|e| e.kind.as_str())
        .collect::<Vec<_>>();
    assert_eq!(starts, ["run.queued", "run.completed"].repeat(3));
    let mut all = runs(&client).await;
    all.sort_by_key(|r| r.number);
    let order = all
        .iter()
        .map(|r| (r.card.unwrap(), r.bot.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            (first.number, "developer"),
            (second.number, "second"),
            (low.number, "developer")
        ]
    );
}

/// `forge.toml` has room for all three.
#[tokio::test(flavor = "multi_thread")]
async fn it_picks_no_more_cards_than_you_let_bots_work_at_once_here() {
    let d = Daemon::start_with(["One", "Two", "Three"].map(FakeTurn::text), setup).await;
    let (client, mut notes) = d.watcher().await;
    let one = json!({ "runs": 1 });
    let _: forge_proto::BotsAtOnce = call(&client, method::BOTS_AT_ONCE_SET, one).await;
    pause(&client).await;
    for area in ["area:web", "area:api", "area:docs"] {
        make(&client, json!({ "labels": ["develop", area] })).await;
    }
    resume(&client).await;
    event(&mut notes, "run.completed", "run:3").await;
    let mut log = crate::harness::events(&client).await;
    log.sort_by_key(|e| e.seq);
    let kinds = log.iter().map(|e| e.kind.as_str());
    let starts: Vec<&str> = kinds
        .filter(|kind| matches!(*kind, "run.queued" | "run.completed"))
        .collect();
    assert_eq!(starts, ["run.queued", "run.completed"].repeat(3));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_wrong_mac_and_a_shared_checkout_start_nothing() {
    let d = Daemon::start_with([], with("another-mac", &[("first", WORK)])).await;
    let (client, _) = d.watcher().await;
    make(&client, json!({})).await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty());

    let d = Daemon::start_with([], setup).await;
    let plain = tempfile::tempdir().unwrap();
    d.link(plain.path()).await;
    let (client, _) = d.watcher().await;
    let shared = make(&client, json!({})).await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty());
    assert_eq!(
        show(&client, shared.number).await.column,
        CardColumn::Backlog
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn one_bot_cannot_bypass_its_daily_budget_by_picking_another_card() {
    let work = format!("{WORK}\n[guards]\ndaily_tokens = 1\n");
    let d = Daemon::start_with([FakeTurn::text("One")], with(MAC, &[("first", &work)])).await;
    let (client, mut notes) = d.watcher().await;
    make(&client, json!({"labels":["develop","area:api"]})).await;
    event(&mut notes, "run.completed", "run:1").await;
    let waiting = make(&client, json!({"labels":["develop","area:docs"]})).await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(show(&client, waiting.number).await.assignee.is_none());
    assert_eq!(runs(&client).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_default_workflow_is_never_replaced_by_an_automatic_bot() {
    let d = Daemon::start_with([], |f| {
        setup(f);
        crate::workflows::workflow(
            f,
            "feature",
            r#"input = "card"
workspace = "branch"
[[step]]
key = "build"
kind = "bot"
bot = "developer"
instruction = "Build the feature."
"#,
        );
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, _) = d.watcher().await;
    let waiting = make(&client, json!({})).await;
    tokio::time::sleep(MANY_LOOKS).await;
    let still = show(&client, waiting.number).await;
    assert!(still.workflow_run.is_none() && still.assignee.is_none() && still.run.is_none());
    assert_eq!(still.column, CardColumn::Backlog);
}
