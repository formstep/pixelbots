//! What your yes to a bot's move covers (spec §8.4, ADR 15): the card and
//! the start you were shown, and nothing that changed while the ask waited;
//! and, if you keep it, later starts, of this run or of this bot.

use crate::harness::{
    Daemon, all_approvals, all_results, approval, asked_by_runs, call, command, next_ask,
    permission, post, reload, resolve,
};
use crate::move_cards::{card, completed, done, for_developer, lead, moving, started_by, yours};
use crate::workflows::workflow;
use forge::client::Client;
use forge_proto::{ApprovalKind, AskTarget, CardColumn, CardInfo, GrantScope, Keep, method};
use serde_json::json;

/// lead, whose rules ask about a move and a start, asks to move card 1 to
/// `column`; `meanwhile` happens, and you say yes once. What it's told of
/// the move.
async fn answered_after(
    column: &str,
    prepare: impl AsyncFnOnce(&Client),
    meanwhile: impl AsyncFnOnce(&Daemon, &Client),
) -> (Daemon, Client, Vec<String>, tempfile::TempDir) {
    kept_after(GrantScope::Once, column, prepare, meanwhile).await
}

/// Like [`answered_after`], with a yes for `scope`.
async fn kept_after(
    scope: GrantScope,
    column: &str,
    prepare: impl AsyncFnOnce(&Client),
    meanwhile: impl AsyncFnOnce(&Daemon, &Client),
) -> (Daemon, Client, Vec<String>, tempfile::TempDir) {
    let turns = [moving(1, column), done(), done()];
    let rules = lead("ready_card = \"ask\"\nmove_card = \"ask\"");
    let (d, dir) = Daemon::start_in_app(turns, rules).await;
    let (client, mut notes) = d.watcher().await;
    prepare(&client).await;
    let po = post(&client, "all", "@lead move the export card")
        .await
        .runs[0]
        .number;
    let id = next_ask(&mut notes).await;
    meanwhile(&d, &client).await;
    resolve(&client, id, scope, None)
        .await
        .expect("the answer is taken");
    completed(&client, po).await;
    let told = all_results(&d);
    (d, client, told, dir)
}

/// Told of a move that isn't what you OK'd any more.
fn drifted(what: &str) -> String {
    format!(
        "{what} changed while this waited, so it would do something else now than it was decided \
         on. Call move_card again to do it as things are now. Nothing was written."
    )
}

/// The card you were shown is the one that starts: an edit of it while the
/// ask waited, even your own, has the bot ask again.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_edited_while_its_move_waited_isnt_started() {
    let (_d, client, told, _dir) = answered_after(
        "ready",
        async |client| drop(for_developer(client, "Export CSV").await),
        async |_, client| {
            let change = json!({ "number": 1, "version": 1, "description": "and drop the table" });
            let _: CardInfo = call(client, method::CARD_EDIT, change).await;
        },
    )
    .await;
    assert_eq!(told, [drifted("Card #1")]);
    let after = card(&client, 1).await;
    assert_eq!((after.column, after.run), (CardColumn::Backlog, None));
}

/// A yes that keeps the rule lets the bot start cards from then on, and
/// still says yes to this one only as you were shown it.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_that_keeps_its_rule_starts_only_the_card_you_were_shown() {
    let (_d, client, told, _dir) = kept_after(
        GrantScope::Mac,
        "ready",
        async |client| drop(for_developer(client, "Export CSV").await),
        async |_, client| {
            let change = json!({ "number": 1, "version": 1, "description": "and drop the table" });
            let _: CardInfo = call(client, method::CARD_EDIT, change).await;
        },
    )
    .await;
    assert_eq!(told, [drifted("Card #1")]);
    let after = card(&client, 1).await;
    assert_eq!((after.column, after.run), (CardColumn::Backlog, None));
}

/// What a card starts can change with none of its words: here the factory
/// gets a workflow for cards.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_whose_start_changed_while_it_waited_isnt_made() {
    let (_d, client, told, _dir) = answered_after(
        "ready",
        async |client| drop(for_developer(client, "Export CSV").await),
        async |d, client| {
            let feature = "input = \"card\"\n\n[[step]]\nkey = \"build\"\nkind = \"bot\"\n\
                           bot = \"developer\"\ninstruction = \"Build it.\"\n";
            workflow(d.factory_path(), "feature", feature);
            reload(client).await;
            let trust = all_approvals(client).await;
            let trust = trust.iter().find(|a| a.ask.kind() == ApprovalKind::Trust);
            let id = trust.expect("the workflow asks for your trust").id;
            resolve(client, id, GrantScope::Once, None)
                .await
                .expect("trusted");
        },
    )
    .await;
    assert_eq!(told, [drifted("What moving card #1 starts")]);
    let after = card(&client, 1).await;
    assert_eq!((after.column, after.run), (CardColumn::Backlog, None));
}

/// You OK'd a move that starts nothing; by the time you answer, a card in
/// Ready waits for it. It isn't started by that OK.
#[tokio::test(flavor = "multi_thread")]
async fn an_ordinary_move_that_came_to_start_work_isnt_made() {
    let (_d, client, told, _dir) = answered_after(
        "done",
        async |client| drop(yours(client, "Export CSV", json!({})).await),
        async |_, client| {
            let waits = json!({ "assignee": { "bot": "developer" }, "column": "ready",
                "blocked_by": [1] });
            let waits = yours(client, "Import CSV", waits).await;
            assert_eq!(waits.waits_for, [1]);
        },
    )
    .await;
    assert_eq!(told, [drifted("What moving card #1 starts")]);
    untouched_after_ask(&client).await;
}

/// Neither card moved or started.
async fn untouched_after_ask(client: &Client) {
    let (first, waits) = (card(client, 1).await, card(client, 2).await);
    assert_eq!((first.column, first.run), (CardColumn::Backlog, None));
    assert_eq!((waits.column, waits.run), (CardColumn::Ready, None));
}

/// Your yes to this very move holds if its run is tainted meanwhile: what it
/// read came after it asked, and a yes is all a tainted run's move takes.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_tainted_while_its_move_waits_for_you_makes_the_move_you_said_yes_to() {
    let (_d, client, told, _dir) = answered_after(
        "ready",
        async |client| drop(for_developer(client, "Export CSV").await),
        async |d, _| tainted(d).await,
    )
    .await;
    assert_eq!(
        told,
        ["Moved card #1 from Backlog to Ready: card #1 starts a run of developer."]
    );
    started_by(&client, 1).await;
}

/// Your yes to a move to Done that starts a card that waited for it holds
/// only while the run is clean: a tainted run names no other card to start,
/// whatever you say (ADR 15).
#[tokio::test(flavor = "multi_thread")]
async fn a_run_tainted_while_its_move_to_done_waits_starts_no_waiting_card() {
    let (_d, client, told, _dir) = answered_after(
        "done",
        async |client| {
            yours(client, "Orders table", json!({})).await;
            let waits = json!({ "assignee": { "bot": "developer" }, "column": "ready",
                "blocked_by": [1] });
            yours(client, "Import CSV", waits).await;
        },
        async |d, _| tainted(d).await,
    )
    .await;
    assert!(
        told[0].contains("this run read untrusted content"),
        "{told:?}"
    );
    untouched_after_ask(&client).await;
}

/// lead's run reads something from outside.
async fn tainted(d: &Daemon) {
    let taint = |tx: &mut forge_store::Tx<'_>| {
        let run = forge_store::runs::by_number(tx.conn(), 1)?.expect("lead's run");
        forge_store::runs::taint(tx, &run.id, "a web page")
    };
    d.store().write(0, taint).await.expect("tainted");
}

/// An OK you gave for the run while it was clean says nothing about a card
/// it moves once it's tainted: that takes a yes of its own.
#[tokio::test(flavor = "multi_thread")]
async fn an_ok_for_the_run_ends_once_the_run_is_tainted() {
    let turns = [
        moving(1, "ready"),
        command("cargo test"),
        moving(2, "ready"),
        done(),
    ];
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"ask\"")).await;
    let (client, mut notes) = d.watcher().await;
    // Nobody's, so neither starts a run that would take lead's next turn.
    for title in ["Export CSV", "Import CSV"] {
        yours(&client, title, json!({})).await;
    }
    let po = post(&client, "all", "@lead start both").await.runs[0].number;
    let first = next_ask(&mut notes).await;
    resolve(&client, first, GrantScope::Run, None)
        .await
        .expect("kept for the run");
    let command = next_ask(&mut notes).await;
    assert_eq!(card(&client, 1).await.column, CardColumn::Ready);
    let number = i64::try_from(po).expect("a run's number");
    d.store()
        .write(0, move |tx| {
            let run = forge_store::runs::by_number(tx.conn(), number)?.expect("lead's run");
            forge_store::runs::taint(tx, &run.id, "a web page")
        })
        .await
        .expect("tainted");
    resolve(&client, command, GrantScope::Once, None)
        .await
        .expect("the answer is taken");

    let second = next_ask(&mut notes).await;
    let shown = approval(&client, second).await;
    let ask = permission(&shown);
    assert!(
        matches!(&ask.target, AskTarget::Move(m) if m.card == 2),
        "{shown:?}"
    );
    assert!(matches!(ask.keep, Keep::OnlyOnce(_)), "{shown:?}");
    assert_eq!(card(&client, 2).await.column, CardColumn::Backlog);
    resolve(&client, second, GrantScope::Deny, None)
        .await
        .expect("the answer is taken");
    completed(&client, po).await;
    assert_eq!(card(&client, 2).await.column, CardColumn::Backlog);
}

/// An OK you keep for a move that starts work keeps `ready_card` and
/// nothing else, on this Mac.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_ok_to_start_a_card_keeps_ready_card_only() {
    let turns = [moving(1, "ready"), done(), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"ask\"")).await;
    let (client, mut notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    post(&client, "all", "@lead move #1 to ready").await;
    let id = next_ask(&mut notes).await;
    resolve(&client, id, GrantScope::Mac, None)
        .await
        .expect("the answer is taken");
    started_by(&client, 1).await;
    let local = d.home.path().join("factories/test-factory/local.toml");
    let kept = std::fs::read_to_string(local).expect("local.toml");
    assert!(
        kept.contains("ready_card") && !kept.contains("move_card"),
        "{kept}"
    );
}

/// A yes for the run covers the other cards it starts on that message, and
/// none that a later message has it start.
#[tokio::test(flavor = "multi_thread")]
async fn an_ok_for_the_run_covers_each_card_it_starts_and_no_later_run() {
    let both = [moving(1, "ready"), moving(2, "ready"), done(), done()];
    let later = [moving(3, "ready"), done()];
    let turns = both.into_iter().chain(later);
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"ask\"")).await;
    let (client, mut notes) = d.watcher().await;
    // Nobody's, so it starts no run that would take lead's next turn.
    yours(&client, "Decide the format", json!({})).await;
    for title in ["Export CSV", "Import CSV"] {
        for_developer(&client, title).await;
    }
    let po = post(&client, "all", "@lead get the first two going")
        .await
        .runs[0]
        .number;
    let first = next_ask(&mut notes).await;
    resolve(&client, first, GrantScope::Run, None)
        .await
        .expect("the answer is taken");
    completed(&client, po).await;
    let working = started_by(&client, 2).await;
    completed(&client, working).await;
    assert_eq!(card(&client, 1).await.column, CardColumn::Ready);
    assert_eq!(asked_by_runs(&client).await.len(), 1, "asked once");

    post(&client, "all", "@lead and the last one").await;
    let second = next_ask(&mut notes).await;
    let shown = approval(&client, second).await;
    let AskTarget::Move(asked) = &permission(&shown).target else {
        panic!("a move's ask: {shown:?}");
    };
    assert_eq!(asked.card, 3);
}
