//! How `project.list` says each project stands (spec §6.1): how many cards
//! are open, whether something waits there and when it was last in use, after
//! each change that moves them; and one event for a client that watches.

use crate::harness::{
    Daemon, MAIN, call, command, event, events, incidents, next_ask, next_ask_id, post, projects,
    resolve, runs,
};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, BotInfo, CardDetail, CardInfo, GrantScope, ProjectInfo, method};
use serde_json::{Value, json};

/// What a client that shows the list watches for.
const TELLS: [&str; 3] = ["project.", "card.", "approval."];

/// `project`, as listed.
async fn listed(client: &Client, project: &str) -> ProjectInfo {
    let mut all = projects(client).await.into_iter();
    all.find(|p| p.name == project).expect("listed")
}

/// The newest event's `seq`.
async fn newest(client: &Client) -> i64 {
    events(client).await.last().map_or(0, |e| e.seq)
}

/// The kinds of the events after `seq` that tell the list has changed.
async fn told_after(client: &Client, seq: i64) -> Vec<String> {
    let new = events(client).await.into_iter().filter(|e| e.seq > seq);
    let tells = |kind: &str| TELLS.iter().any(|tells| kind.starts_with(tells));
    let kinds = new.map(|e| e.kind);
    kinds
        .filter(|k| tells(k) || k == "message.posted")
        .collect()
}

async fn move_card(client: &Client, number: u64, column: &str) {
    let now: CardDetail = call(client, method::CARD_SHOW, json!({ "number": number })).await;
    let to = json!({ "number": number, "version": now.card.version, "column": column });
    let _: CardInfo = call(client, method::CARD_MOVE, to).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_projects_open_cards_are_counted_after_each_change_with_one_event() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    incidents(&client).await;
    let new = |column: &str| json!({ "title": "x", "project": "incidents", "column": column });
    let make =
        async |column: &str| -> CardInfo { call(&client, method::CARD_CREATE, new(column)).await };

    let mut at = newest(&client).await;
    let mut told = async |open: u32, used: bool, kind: &str, what: &str| {
        let is = listed(&client, "incidents").await;
        assert_eq!(is.open, open, "{what}");
        assert_eq!(told_after(&client, at).await, [kind], "{what}");
        let all = events(&client).await;
        let told = all.iter().rfind(|e| e.kind == kind).expect("told");
        assert_eq!(is.last_at_ms == told.ts_ms, used, "{what}");
        assert_eq!(listed(&client, MAIN).await.open, 0, "{what}: not its card");
        at = newest(&client).await;
        d.clock.sleep(std::time::Duration::from_secs(1));
    };
    // Each change is at a time of its own.
    d.clock.sleep(std::time::Duration::from_secs(1));
    make("backlog").await;
    told(0, false, "card.created", "an idea").await;
    make("ready").await;
    told(1, true, "card.created", "one made in Ready").await;
    for (column, open, used) in [
        ("ready", 2, true),
        ("in_progress", 2, false),
        ("review", 2, false),
        ("done", 1, false),
        ("review", 2, false),
        ("backlog", 1, false),
    ] {
        move_card(&client, 1, column).await;
        told(open, used, "card.moved", column).await;
    }
}

/// Nobody says a project is quiet, nor that it's not any more: the list
/// does, by the clock when it's asked for.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_unused_for_three_days_is_quiet_until_its_used() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    incidents(&client).await;
    let day = std::time::Duration::from_hours(24);
    let days = |n: u32| d.clock.sleep(day * n);
    let quiet = async || {
        let all = projects(&client).await;
        let quiet = all.into_iter().filter(|p| p.quiet).map(|p| p.name);
        quiet.collect::<Vec<_>>()
    };
    days(2);
    assert_eq!(quiet().await, [] as [&str; 0]);
    let card = json!({ "title": "x", "project": "incidents" });
    let _: CardInfo = call(&client, method::CARD_CREATE, card).await;
    days(1);
    assert_eq!(quiet().await, ["incidents"], "never the main one");
    post(&client, "incidents", "@you: on call is Sam").await;
    assert_eq!(quiet().await, [] as [&str; 0], "a message");
    days(3);
    assert_eq!(quiet().await, ["incidents"]);
    move_card(&client, 1, "ready").await;
    assert_eq!(quiet().await, [] as [&str; 0], "a card in Ready");
    days(9);
    assert_eq!(quiet().await, [] as [&str; 0], "while it's open");
    move_card(&client, 1, "done").await;
    assert_eq!(quiet().await, ["incidents"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_waits_while_something_in_it_waits_for_you() {
    let turns = [
        command("cargo test"),
        FakeTurn::text("Green."),
        command("cargo test"),
        FakeTurn::text("Green."),
    ];
    let d = Daemon::start(turns).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    incidents(&client).await;
    let card = json!({ "title": "x", "project": "incidents", "assignee": { "bot": "developer" } });
    let _: CardInfo = call(&client, method::CARD_CREATE, card).await;
    let waits = async |project: &str| listed(&client, project).await.waits;
    let asked = |told: Vec<String>, kind: &str| told.into_iter().filter(|k| k == kind).count();
    for on_the_card in [false, true] {
        assert!(!waits("incidents").await);
        let at = newest(&client).await;
        if on_the_card {
            move_card(&client, 1, "ready").await;
        } else {
            post(&client, "incidents", "@developer is it green?").await;
        }
        let ask = next_ask(&mut notes).await;
        assert!(waits("incidents").await, "on the card: {on_the_card}");
        assert!(!waits(MAIN).await, "it isn't the main one's");
        let bots: Vec<BotInfo> = call(&client, method::BOT_LIST, json!({})).await;
        let developer = bots.iter().find(|b| b.id == "developer").expect("it");
        assert_eq!(developer.card, on_the_card.then_some(1), "what it's on");
        let told = told_after(&client, at).await;
        assert_eq!(asked(told, "approval.requested"), 1);

        let at = newest(&client).await;
        resolve(&client, ask, GrantScope::Once, None)
            .await
            .expect("allowed");
        assert!(!waits("incidents").await, "answered");
        let told = told_after(&client, at).await;
        assert_eq!(asked(told, "approval.resolved"), 1);
        let run = runs(&client).await[0].number;
        event(&mut notes, "run.completed", &format!("run:{run}")).await;
    }
    // Its work ended, and Forge asks you whether the card is done.
    let done = next_ask_id(&mut notes, ApprovalKind::Done).await;
    assert!(waits("incidents").await);
    resolve(&client, done, GrantScope::Once, None)
        .await
        .expect("done");
    let is = listed(&client, "incidents").await;
    assert_eq!((is.waits, is.open), (false, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_written_in_a_project_and_what_changes_it_tell_once() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let at = newest(&client).await;
    let made = incidents(&client).await;
    assert_eq!(told_after(&client, at).await, ["project.made"]);
    d.clock.sleep(std::time::Duration::from_secs(1));

    let at = newest(&client).await;
    let posted = post(&client, "incidents", "@you: on call is Sam").await;
    let now = listed(&client, "incidents").await;
    assert_eq!(now.last_at_ms, posted.message.ts_ms);
    assert!(now.last_at_ms > made.last_at_ms);
    assert_eq!(told_after(&client, at).await, ["message.posted"]);

    for change in [
        json!({ "name": "incidents", "bots": ["lead"] }),
        json!({ "name": "incidents", "about": "On call." }),
    ] {
        let at = newest(&client).await;
        let changed: Value = call(&client, method::PROJECT_CHANGE, change.clone()).await;
        assert_eq!(told_after(&client, at).await, ["project.changed"]);
        let now = listed(&client, "incidents").await;
        assert_eq!(serde_json::to_value(now).expect("JSON"), changed);
        // The same again changes nothing, and says nothing.
        let at = newest(&client).await;
        let _: Value = call(&client, method::PROJECT_CHANGE, change).await;
        assert_eq!(told_after(&client, at).await, [] as [&str; 0]);
    }
}
