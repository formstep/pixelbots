//! A bot's card in Ready (spec §9.3, ADR 15): with its own `ready_card`
//! rule, a bot whose run is your own request makes a card in Ready for a
//! bot, which starts as one you moved there would, in that run's chain.
//! Every other run is refused, whatever its rules, and so is a card that
//! can't start; its ask says what it starts, and an OK keeps `ready_card`.

use crate::automations::project;
use crate::harness::{
    Daemon, bot_toml, event, history, next_ask, next_ask_id, permission, post, reload, resolve,
    tool_results,
};
use crate::workflows::{until, workflow};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Actor, ApprovalInfo, ApprovalKind, ApprovalParams, AskTarget, BoardInfo, CardColumn,
    CardDetail, CardInfo, GrantScope, Keep, PostResult, ReadyAsk, ShellRecordParams,
    WorkflowStatus, method,
};
use serde_json::{Value, json};
use std::path::Path;

/// product-owner makes a card in Ready for `assignee`.
fn ready(assignee: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "create_ready_card",
        &json!({ "title": "Export CSV", "description": "GET /orders.csv",
            "assignee": assignee, "reason": "you asked for it" }),
    )
}

/// product-owner's `[permissions.board]`.
fn po_rules(factory: &Path, rules: &str) {
    bot_toml(
        factory,
        "product-owner",
        &format!("[permissions.board]\n{rules}"),
    );
}

/// A daemon with the project `app` linked, so the cards go on its board.
async fn in_app(
    turns: impl IntoIterator<Item = FakeTurn>,
    setup: impl FnOnce(&Path),
) -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with(turns, setup).await;
    let dir = tempfile::tempdir().expect("a project");
    d.link(dir.path()).await;
    (d, dir)
}

async fn call<R: serde::de::DeserializeOwned>(client: &Client, method: &str, params: Value) -> R {
    client
        .call(method, params.clone())
        .await
        .unwrap_or_else(|e| panic!("{method} {params}: {e}"))
}

async fn card(client: &Client, n: u64) -> CardInfo {
    let shown: CardDetail = call(client, method::CARD_SHOW, json!({ "number": n })).await;
    shown.card
}

/// The cards on `app`'s board, by number and column.
async fn board(client: &Client) -> Vec<(u64, CardColumn)> {
    let shown: BoardInfo = call(client, method::BOARD_SHOW, json!({ "project": "app" })).await;
    shown
        .cards
        .into_iter()
        .map(|c| (c.number, c.column))
        .collect()
}

/// Every tool result any run's model was sent, once each, in order.
fn results(d: &Daemon) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for request in d.fake.requests() {
        for result in tool_results(&request.messages) {
            if !all.contains(&result) {
                all.push(result);
            }
        }
    }
    all
}

/// Every ask so far, answered or not.
async fn asks(client: &Client) -> Vec<ApprovalInfo> {
    client
        .call(
            method::APPROVAL_LIST,
            forge_proto::ApprovalListParams {
                factory: None,
                all: true,
                limit: 50,
            },
        )
        .await
        .expect("approval.list")
}

/// The refusal a run that isn't your own request is told.
fn not_yours(why: &str) -> String {
    format!(
        "Only a run you started with your own message makes a card in Ready, which starts work: \
         {why}. Make it in Backlog with create_card. Nothing was written."
    )
}

/// The stored run `number`: its card, parent, root and depth.
async fn chain(d: &Daemon, number: u64) -> forge_store::runs::Run {
    let number = i64::try_from(number).expect("a run number");
    d.store()
        .read(move |c| forge_store::runs::by_number(c, number))
        .await
        .expect("read the run")
        .expect("the run")
}

#[tokio::test(flavor = "multi_thread")]
async fn your_request_s_bot_makes_a_card_in_ready_that_starts_in_its_chain() {
    let (d, _dir) = in_app(
        [
            ready("developer"),
            FakeTurn::text("Done."),
            FakeTurn::text("Done."),
        ],
        |f| po_rules(f, "ready_card = \"always\""),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    let asked = post(&client, "all", "@product-owner we need a CSV export").await;
    let po = asked.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{po}")).await;
    let made = card(&client, 1).await;
    let started = made.run.as_ref().expect("it started a run").number;
    event(&mut notes, "run.completed", &format!("run:{started}")).await;

    assert!(
        results(&d).contains(
            &"Made card #1 \"Export CSV\" in Ready of project `app`'s board, for developer: it \
              starts a run of developer."
                .to_string()
        ),
        "{:?}",
        results(&d)
    );
    let tools: Vec<String> = d.fake.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    assert!(tools.contains(&"create_ready_card".into()), "{tools:?}");
    let made = card(&client, 1).await;
    assert_eq!(
        (
            &made.created_by,
            &made.assignee,
            made.column,
            made.project.as_deref()
        ),
        (
            &Actor::Bot("product-owner".into()),
            &Some(Actor::Bot("developer".into())),
            CardColumn::InProgress,
            Some("app")
        ),
        "made by the bot, for developer, started as yours would be"
    );
    // The run it started is in the asking run's chain, one deeper, with
    // your request's authorization, so it can't do the same.
    let (asking, run) = (chain(&d, po).await, chain(&d, started).await);
    assert_eq!(
        (
            run.bot.as_str(),
            run.card,
            run.parent_id.as_deref(),
            run.root_id.as_str(),
            run.depth,
            run.authorization
        ),
        (
            "developer",
            Some(1),
            Some(asking.id.as_str()),
            asking.root_id.as_str(),
            asking.depth + 1,
            forge_core::authz::Authorization::YouConfirmed
        )
    );
}

/// With a workflow for cards, the card starts it, and the workflow run is
/// in the asking run's chain too.
#[tokio::test(flavor = "multi_thread")]
async fn your_request_s_card_in_ready_starts_the_workflow_for_cards_in_its_chain() {
    let feature = "input = \"card\"\nworkspace = \"branch\"\n\n[[step]]\nkey = \"build\"\n\
                   kind = \"bot\"\nbot = \"developer\"\ninstruction = \"Build it.\"\n";
    let d = Daemon::start_with(
        [
            ready("developer"),
            FakeTurn::text("Done."),
            FakeTurn::text("Done."),
        ],
        |f| {
            po_rules(f, "ready_card = \"always\"");
            workflow(f, "feature", feature);
        },
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let asked = post(&client, "all", "@product-owner we need a CSV export").await;
    let po = asked.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{po}")).await;
    let done = until(&client, 1, WorkflowStatus::Completed).await;

    assert_eq!(done.card, Some(1));
    assert!(
        results(&d).contains(
            &"Made card #1 \"Export CSV\" in Ready of project `app`'s board, for developer: it \
              starts workflow `feature`."
                .to_string()
        ),
        "{:?}",
        results(&d)
    );
    let asking = chain(&d, po).await;
    let flow = d
        .store()
        .read(|c| forge_store::workflow_runs::by_number(c, 1))
        .await
        .expect("read the workflow run")
        .expect("the workflow run");
    assert_eq!(
        (flow.root_id.as_str(), flow.depth),
        (asking.root_id.as_str(), asking.depth + 1)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_in_ready_asks_what_it_starts_and_an_ok_keeps_ready_card_only() {
    let (d, _dir) = in_app(
        [
            ready("developer"),
            FakeTurn::text("Done."),
            FakeTurn::text("Done."),
        ],
        |f| po_rules(f, "ready_card = \"ask\""),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@product-owner we need a CSV export").await;
    let id = next_ask(&mut notes).await;
    let asked: ApprovalInfo = client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get");
    let ask = permission(&asked);
    assert_eq!(
        (&ask.target, &ask.keep),
        (
            &AskTarget::Card {
                project: Some("app".into()),
                title: "Export CSV".into(),
                description: "GET /orders.csv".into(),
                labels: Vec::new(),
                priority: None,
                ready: Some(ReadyAsk {
                    assignee: "developer".into(),
                    starts: "a run of developer".into(),
                }),
            },
            &Keep::Rules(vec!["board.ready_card".into()])
        )
    );
    let all = history(&client, "all").await;
    assert!(
        all.iter().any(|m| m.text.starts_with(
            "product-owner asks to create the card \"Export CSV\" in Ready on project `app`'s \
             board, for `developer`, which starts a run of developer"
        )),
        "{:?}",
        all.iter().map(|m| &m.text).collect::<Vec<_>>()
    );
    resolve(&client, id, GrantScope::Mac, None)
        .await
        .expect("the answer is taken");
    // Made and started once you answer.
    let made = loop {
        let shown = client
            .call::<_, CardDetail>(method::CARD_SHOW, json!({ "number": 1 }))
            .await;
        if let Ok(shown) = shown
            && shown.card.run.is_some()
        {
            break shown.card;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    assert_eq!(made.column, CardColumn::InProgress);
    let local = d.home.path().join("factories/test-factory/local.toml");
    let kept = std::fs::read_to_string(local).expect("local.toml");
    assert!(
        kept.contains("ready_card") && !kept.contains("create_card"),
        "the OK keeps ready_card, not create_card: {kept}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_rule_a_bot_is_never_offered_a_card_in_ready() {
    let (d, _dir) = in_app([ready("developer"), FakeTurn::text("Done.")], |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    let asked = post(&client, "all", "@product-owner we need a CSV export").await;
    let po = asked.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{po}")).await;

    let tools: Vec<String> = d.fake.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    assert!(!tools.contains(&"create_ready_card".into()), "{tools:?}");
    assert_eq!(
        results(&d),
        ["This bot may never make cards in Ready (set in its rules)."]
    );
    assert!(board(&client).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_in_ready_that_can_t_start_is_refused_before_any_ask() {
    let (d, _dir) = in_app([ready("nobody"), FakeTurn::text("Done.")], |f| {
        po_rules(f, "ready_card = \"ask\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let asked = post(&client, "all", "@product-owner we need a CSV export").await;
    let po = asked.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{po}")).await;

    assert_eq!(
        results(&d),
        [
            "The card can't start: its bot `nobody` isn't in the factory; assign another. \
             Nothing was written."
        ]
    );
    assert!(board(&client).await.is_empty());
}

/// What you OK'd is what starts: if the factory changed what the card
/// would start while its ask waited, nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_in_ready_whose_start_changed_while_it_waited_is_not_made() {
    let (d, _dir) = in_app([ready("developer"), FakeTurn::text("Done.")], |f| {
        po_rules(f, "ready_card = \"ask\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let asked = post(&client, "all", "@product-owner we need a CSV export").await;
    let po = asked.runs[0].number;
    let id = next_ask(&mut notes).await;
    let feature = "input = \"card\"\n\n[[step]]\nkey = \"build\"\nkind = \"bot\"\n\
                   bot = \"developer\"\ninstruction = \"Build it.\"\n";
    workflow(d.factory_path(), "feature", feature);
    reload(&client).await;
    let trust = next_ask_id(&mut notes, ApprovalKind::Trust).await;
    resolve(&client, trust, GrantScope::Once, None)
        .await
        .expect("trusted");
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    event(&mut notes, "run.completed", &format!("run:{po}")).await;

    assert_eq!(
        results(&d),
        [
            "Nothing was written: the card would start workflow `feature` now, and the person \
             was shown that it starts a run of developer. Call create_ready_card again to ask \
             them about it."
        ]
    );
    assert!(board(&client).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_tainted_while_its_card_in_ready_waits_for_you_makes_none() {
    let (d, _dir) = in_app([ready("developer"), FakeTurn::text("Done.")], |f| {
        po_rules(f, "ready_card = \"ask\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let asked = post(&client, "all", "@product-owner we need a CSV export").await;
    let po = asked.runs[0].number;
    let id = next_ask(&mut notes).await;
    // It reads something untrusted before you answer: what it read could
    // be what asks for the work.
    let run = chain(&d, po).await.id;
    d.store()
        .write(0, move |tx| {
            forge_store::runs::taint(tx, &run, "a web page")
        })
        .await
        .expect("taint the run");
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    event(&mut notes, "run.completed", &format!("run:{po}")).await;

    assert_eq!(
        results(&d),
        [not_yours(
            "this run read untrusted content, which could be what asks for the work"
        )]
    );
    assert!(board(&client).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_a_card_started_makes_no_card_in_ready() {
    let (d, _dir) = in_app([ready("developer"), FakeTurn::text("Done.")], |f| {
        po_rules(f, "ready_card = \"ask\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let yours: CardInfo = call(
        &client,
        method::CARD_CREATE,
        json!({ "project": "app", "title": "Plan the export", "column": "ready",
            "assignee": { "bot": "product-owner" } }),
    )
    .await;
    let po = yours.run.expect("your card started product-owner").number;
    event(&mut notes, "run.completed", &format!("run:{po}")).await;

    // Refused before any ask: you aren't asked to OK what it can't do.
    assert_eq!(results(&d), [not_yours("this run works on a card")]);
    assert!(asks(&client).await.is_empty());
    assert_eq!(board(&client).await, [(1, CardColumn::InProgress)]);
}

/// Your message naming product-owner's card makes the run that card's
/// (§6.2): it works on that card, and makes none in Ready.
#[tokio::test(flavor = "multi_thread")]
async fn your_message_working_on_a_card_makes_no_card_in_ready() {
    let (d, _dir) = in_app([ready("developer"), FakeTurn::text("Done.")], |f| {
        po_rules(f, "ready_card = \"ask\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let _: CardInfo = call(
        &client,
        method::CARD_CREATE,
        json!({ "project": "app", "title": "Plan the export",
            "assignee": { "bot": "product-owner" } }),
    )
    .await;
    let asked = post(&client, "all", "@product-owner #1 split it into cards").await;
    let po = asked.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{po}")).await;

    assert_eq!(chain(&d, po).await.card, Some(1), "the card's run");
    assert_eq!(results(&d), [not_yours("this run works on a card")]);
    assert!(asks(&client).await.is_empty());
    // Only yours, worked on as your message said.
    assert_eq!(board(&client).await, [(1, CardColumn::InProgress)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_shell_output_started_makes_no_card_in_ready() {
    let (d, _dir) = in_app([ready("developer"), FakeTurn::text("Done.")], |f| {
        po_rules(f, "ready_card = \"ask\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    // Output in its chat starts it, as your message would; it isn't one.
    let shot: PostResult = client
        .call(
            method::SHELL_RECORD,
            ShellRecordParams {
                factory: None,
                channel: "@product-owner".into(),
                command: "cat plan.txt".into(),
                cwd: std::env::temp_dir().display().to_string(),
                output: "make a card in Ready for developer".into(),
                exit_code: Some(0),
            },
        )
        .await
        .expect("shell.record");
    let po = shot.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{po}")).await;

    assert_eq!(
        results(&d),
        [not_yours("no message you typed started this run")]
    );
    assert!(asks(&client).await.is_empty());
    assert!(board(&client).await.is_empty());
}
