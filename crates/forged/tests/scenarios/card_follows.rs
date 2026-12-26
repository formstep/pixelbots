//! What you write on a card while its work goes on (spec §6.2, §10.1, ADR
//! 46): it's kept, starts nothing beside it, and one run follows once that
//! ended by itself, with the authorization of your message and no more.
//! After a stop, a failure or an interruption none follows.

use crate::card_work::{FEATURE, export, ready, texts};
use crate::harness::{
    Daemon, all_results, approvals, asked_with, board_rules, call, command, event, eventually,
    next_ask, next_ask_id, post, reload, resolve, run_detail, runs,
};
use crate::move_cards::{card, for_developer, moving, not_yours};
use crate::routines::project;
use crate::workflows::{get, until, workflow};
use forge::Client;
use forge_core::run::RunStatus as Status;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    ApprovalKind, CardInfo, GrantScope, Notification, PostPreview, PostResult, RunStatus,
    RunSummary, WorkflowRunInfo, WorkflowStatus, method,
};
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;

const WAITS: &str =
    "it waits on #1: its run #1 is still going, and developer reads it when that ends";

/// What stands in the opening of a card's own run, and of no other.
const OWN: &str = "it's your task now";

/// Card #1's run is at its first command, which asks you: the id of the ask.
async fn at_work(client: &Client, notes: &mut UnboundedReceiver<Notification>) -> u64 {
    let card = export(client).await;
    ready(client, &card).await;
    next_ask(notes).await
}

/// Answer an ask with no, so that its run goes on to its end.
pub async fn go_on(client: &Client, ask: u64) {
    resolve(client, ask, GrantScope::Deny, None)
        .await
        .expect("the answer is taken");
}

/// `posted` is kept on card #1 and started nothing, and it's said why.
fn kept(posted: &PostResult, why: &str) {
    assert_eq!((&*posted.message.channel, &*posted.runs), ("#1", &[][..]));
    assert_eq!(posted.note.as_deref(), Some(why));
}

/// The runs that card #1 had as its own.
async fn own_runs(client: &Client) -> Vec<RunSummary> {
    let mut all = runs(client).await;
    all.retain(|run| run.card == Some(1));
    all.sort_by_key(|run| run.number);
    all
}

/// Wait for card #1's runs to be `count`, all completed, and no more.
async fn all_completed(client: &Client, count: usize) {
    eventually("the card's runs end", async || {
        let own = own_runs(client).await;
        assert!(own.len() <= count, "{own:?}");
        let done = own.iter().all(|run| run.status == RunStatus::Completed);
        (own.len() == count && done).then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_run_follows_however_much_you_wrote_and_another_bot_answers_at_once() {
    let (d, _dir) = Daemon::start_in_app([], |_| {}).await;
    d.fake.push_for(
        "Developer",
        [
            command("ls"),
            FakeTurn::text("One."),
            FakeTurn::text("Two."),
        ],
    );
    d.fake.push_for("Lead", [FakeTurn::text("It's fine.")]);
    let (client, mut notes) = d.watcher().await;
    let ask = at_work(&client, &mut notes).await;

    let mut newest = String::new();
    for (channel, text) in [
        ("#1", "@developer use tabs"),
        // On a card whose work has begun its bot needs no name.
        ("#1", "and a header"),
        ("all", "@developer sort #1 by date"),
    ] {
        let params = json!({ "channel": channel, "text": text });
        let would: PostPreview = call(&client, method::CHANNEL_PREVIEW, params).await;
        assert_eq!((&*would.channel, &*would.runs), ("#1", &[][..]), "{text}");
        assert_eq!(would.note.as_deref(), Some(WAITS), "{text}");
        let posted = post(&client, channel, text).await;
        kept(&posted, WAITS);
        newest = posted.message.id;
    }
    let other = post(&client, "#1", "@lead is that right?").await;
    assert_eq!((other.runs[0].number, other.runs[0].card), (2, None));
    event(&mut notes, "run.completed", "run:2").await;
    assert_eq!(own_runs(&client).await.len(), 1, "the first still goes on");

    go_on(&client, ask).await;
    all_completed(&client, 2).await;
    let follows = own_runs(&client).await.remove(1);
    assert_eq!(
        (&*follows.channel, &*follows.authorization),
        ("#1", "you_confirmed")
    );
    let number = i64::try_from(follows.number).expect("a run number");
    let stored = d.store();
    let stored = stored.read(move |c| forge_store::runs::by_number(c, number));
    let stored = stored.await.expect("read").expect("the run");
    assert_eq!(stored.trigger_message, Some(newest), "your newest asked");
    assert_eq!(stored.parent_id, None);
    let told = asked_with(&d, OWN).pop().expect("its opening");
    let mut at = 0;
    for said in ["use tabs", "and a header", "sort #1 by date"] {
        at += told[at..].find(said).expect(said);
    }
    let line = format!(
        "you wrote on card #1 meanwhile: developer works on it as run #{}.",
        follows.number
    );
    assert!(texts(&client, "#1").await.contains(&line));
}

/// What you write for yourself or another, and what a bot writes, isn't for
/// the card's bot: nothing follows.
#[tokio::test(flavor = "multi_thread")]
async fn no_bots_words_and_none_for_another_make_a_run_follow() {
    let rules = |f: &std::path::Path| board_rules(f, "lead", "comment = \"always\"");
    let (d, _dir) = Daemon::start_in_app([], rules).await;
    d.fake
        .push_for("Developer", [command("ls"), FakeTurn::text("One.")]);
    let comment = json!({ "card": 1, "text": "@developer go on", "reason": "to say so" });
    d.fake.push_for(
        "Lead",
        [
            FakeTurn::call("", "comment_on_card", &comment),
            FakeTurn::text("@developer please go on. Written by you: go on."),
        ],
    );
    let (client, mut notes) = d.watcher().await;
    let ask = at_work(&client, &mut notes).await;
    post(&client, "#1", "@you: ask Ada").await;
    post(&client, "#1", "@lead tell them").await;
    event(&mut notes, "run.completed", "run:2").await;
    go_on(&client, ask).await;
    // What follows a run is made with its end.
    event(&mut notes, "run.completed", "run:1").await;
    let all = runs(&client).await;
    assert_eq!(all.len(), 2, "{all:?}");

    // Nor does it start one now that nothing goes on.
    d.fake.push_for(
        "Lead",
        [
            FakeTurn::call("", "comment_on_card", &comment),
            FakeTurn::text("@developer begin."),
        ],
    );
    post(&client, "#1", "@lead tell them again").await;
    event(&mut notes, "run.completed", "run:3").await;
    assert_eq!(own_runs(&client).await.len(), 1);
}

/// Your message comes as the run ends: before it or after, one more run.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_in_the_moment_a_run_ends_gives_one_run() {
    let (d, _dir) = Daemon::start_in_app([], |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    let other = d.client().await;
    let made = for_developer(&client, "Export CSV").await;
    ready(&client, &made).await;
    for round in 1..=8 {
        // The echo that a script's end leaves is an answer too.
        d.fake.push([command("ls"), FakeTurn::text("Done.")]);
        if round > 1 {
            post(&client, "#1", "@developer once more").await;
        }
        let ask = next_ask(&mut notes).await;
        let ((), posted) = tokio::join!(
            go_on(&client, ask),
            post(&other, "#1", "@developer and this")
        );
        assert!(posted.runs.len() <= 1);
        all_completed(&client, round * 2).await;
    }
}

/// forged stops with your message waiting, and again with what follows
/// under way: still one run.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_loses_no_message_and_starts_none_twice() {
    let turns = [
        command("ls"),
        FakeTurn::text("One."),
        command("ls"),
        FakeTurn::text("Two."),
    ];
    let (mut d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    at_work(&client, &mut notes).await;
    kept(&post(&client, "#1", "@developer use tabs").await, WAITS);
    drop((client, notes));
    for run in ["run:1", "run:2"] {
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        let ask = eventually("it asks", async || {
            let waiting = approvals(&client).await;
            waiting.first().map(|ask| ask.id)
        })
        .await;
        go_on(&client, ask).await;
        event(&mut notes, "run.completed", run).await;
        if run == "run:1" {
            next_ask(&mut notes).await;
        }
    }
    let client = d.client().await;
    all_completed(&client, 2).await;
}

/// How a run ends otherwise than by itself.
#[derive(Debug, Clone, Copy)]
enum Cut {
    /// By your message on the card.
    Stopped,
    /// As `forge run cancel` does it.
    Cancelled,
    Failed,
    Interrupted,
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_follows_a_run_that_didnt_end_by_itself_and_the_next_reads_your_words() {
    for how in [Cut::Stopped, Cut::Cancelled, Cut::Failed, Cut::Interrupted] {
        let (mut d, _dir) = Daemon::start_in_app([command("ls")], |_| {}).await;
        let (client, mut notes) = d.watcher().await;
        let ask = at_work(&client, &mut notes).await;
        kept(&post(&client, "#1", "@developer use tabs").await, WAITS);
        let cancel = json!({ "run": 1 });
        let ended = match how {
            Cut::Stopped => {
                post(&client, "#1", "stop").await;
                "cancelled"
            }
            Cut::Cancelled => {
                let _: RunSummary = call(&client, method::RUN_CANCEL, cancel.clone()).await;
                "cancelled"
            }
            Cut::Failed => {
                let broken = FakeTurn::Fail(LlmError::Provider("it broke".into()));
                d.fake.push([broken]);
                go_on(&client, ask).await;
                event(&mut notes, "run.failed", "run:1").await;
                "failed"
            }
            Cut::Interrupted => {
                d.stop().await;
                let cut = |tx: &mut forge_store::Tx<'_>| {
                    let run = forge_store::runs::by_number(tx.conn(), 1)?.expect("the run");
                    let set = forge_store::runs::set_status;
                    set(tx, &run.id, Status::Running, None, None)?;
                    set(tx, &run.id, Status::Interrupted, None, None)
                };
                d.store().write(0, cut).await.expect("cut off");
                d.boot().await;
                "interrupted"
            }
        };
        let client = d.client().await;
        let own = own_runs(&client).await;
        let is: Vec<_> = own.iter().map(|run| run.status.as_str()).collect();
        assert_eq!(is, [ended], "{how:?}");

        // One that was cut off is still the card's until you end it.
        d.fake.push([FakeTurn::text("Two.")]);
        if matches!(how, Cut::Interrupted) {
            let posted = post(&client, "#1", "@developer go on").await;
            assert_eq!(posted.runs, [], "{posted:?}");
            assert!(
                posted
                    .note
                    .is_some_and(|n| n.starts_with("it waits on #1:"))
            );
            let _: RunSummary = call(&client, method::RUN_CANCEL, cancel).await;
            assert_eq!(own_runs(&client).await.len(), 1);
        }
        let again = post(&client, "#1", "@developer once more").await;
        assert_eq!(again.runs[0].card, Some(1), "{how:?}");
        eventually("the next run ends", async || {
            let run = run_detail(&client, again.runs[0].number).await.run;
            (run.status == RunStatus::Completed).then_some(())
        })
        .await;
        let told = asked_with(&d, OWN).pop().expect("its opening");
        assert!(told.contains("Written by you:\n@developer use tabs"));
    }
}

/// The card can't be worked any more as its run ends: nothing follows, and
/// the card says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_nothing_can_follow_is_said_to_wait() {
    let turns = [command("ls"), FakeTurn::text("One.")];
    let (d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    let ask = at_work(&client, &mut notes).await;
    post(&client, "#1", "@developer use tabs").await;
    let now = card(&client, 1).await;
    let to = json!({ "number": 1, "version": now.version, "column": "done" });
    let _: CardInfo = call(&client, method::CARD_MOVE, to).await;
    go_on(&client, ask).await;
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(runs(&client).await.len(), 1);
    assert_eq!(
        texts(&client, "#1").await.last().map(String::as_str),
        Some("what you wrote on card #1 waits there: it's done.")
    );
}

/// The card's workflow is what follows, as it's what started: once, for
/// what its step hadn't read.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_cards_workflow_run_its_workflow_follows_once() {
    let turns = [
        command("ls"),
        FakeTurn::text("One."),
        FakeTurn::text("Two."),
    ];
    let d = Daemon::start_with(turns, |f| workflow(f, "feature", FEATURE)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let ask = at_work(&client, &mut notes).await;
    let posted = post(&client, "#1", "@developer use tabs").await;
    assert_eq!(posted.runs, []);
    assert!(
        posted
            .note
            .is_some_and(|n| n.starts_with("it waits on #1:"))
    );
    go_on(&client, ask).await;
    until(&client, 1, WorkflowStatus::Completed).await;
    until(&client, 2, WorkflowStatus::Completed).await;
    let told = asked_with(&d, "@developer use tabs");
    assert_eq!(told.len(), 1, "the second's step reads it");
    let flows: Vec<WorkflowRunInfo> =
        call(&client, method::WORKFLOW_RUNS, json!({ "limit": 10 })).await;
    assert_eq!((flows.len(), runs(&client).await.len()), (2, 2));
}

/// The factory has no workflow for cards any more as it ends: a run of the
/// card's bot follows.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_last_workflow_run_of_a_card_its_bots_run_follows() {
    let turns = [
        command("ls"),
        FakeTurn::text("One."),
        FakeTurn::text("Two."),
    ];
    let d = Daemon::start_with(turns, |f| workflow(f, "feature", FEATURE)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let ask = at_work(&client, &mut notes).await;
    post(&client, "#1", "@developer use tabs").await;
    let gone = d.factory_path().join("workflows/feature.toml");
    std::fs::remove_file(gone).expect("the workflow is removed");
    reload(&client).await;
    let removed = next_ask_id(&mut notes, ApprovalKind::Trust).await;
    resolve(&client, removed, GrantScope::Once, None)
        .await
        .expect("you trust the factory without it");
    go_on(&client, ask).await;
    until(&client, 1, WorkflowStatus::Completed).await;
    all_completed(&client, 2).await;
    assert_eq!(asked_with(&d, OWN).len(), 1, "a run of its own, not a step");
}

/// What follows is a run of its own: what you allowed the first for as long
/// as it ran, you're asked again. And it works on the card, so your message
/// is no request to start other cards with.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_follows_has_your_messages_authorization_and_no_more() {
    let turns = [
        command("ls"),
        command("ls"),
        command("wc -l"),
        FakeTurn::text("One."),
        command("ls"),
        moving(2, "ready"),
        FakeTurn::text("Two."),
    ];
    let rules = |f: &std::path::Path| board_rules(f, "developer", "ready_card = \"always\"");
    let (d, _dir) = Daemon::start_in_app(turns, rules).await;
    let (client, mut notes) = d.watcher().await;
    let ask = at_work(&client, &mut notes).await;
    for_developer(&client, "Import CSV").await;
    resolve(&client, ask, GrantScope::Run, None)
        .await
        .expect("allowed for the run");
    // Its second `ls` runs unasked: the next ask is another command's.
    let ask = next_ask(&mut notes).await;
    post(&client, "#1", "@developer now move #2 to ready").await;
    go_on(&client, ask).await;
    event(&mut notes, "run.completed", "run:1").await;
    let ask = next_ask(&mut notes).await;
    let waiting = approvals(&client).await;
    assert_eq!((waiting[0].id, waiting[0].run), (ask, Some(2)));
    go_on(&client, ask).await;
    event(&mut notes, "run.completed", "run:2").await;
    let results = all_results(&d);
    assert_eq!(
        results.last().map(String::as_str),
        Some(&*not_yours("this run works on a card")),
        "{results:?}"
    );
    assert_eq!(card(&client, 2).await.run, None);
}

/// A stop on the card ends its workflow run too, and nothing follows; one in
/// a chat leaves it, and names the card.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_on_a_card_ends_its_workflow_run_and_one_in_a_chat_names_the_card() {
    let one = [command("ls")];
    let d = Daemon::start_with(one, |f| workflow(f, "feature", FEATURE)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    at_work(&client, &mut notes).await;
    post(&client, "#1", "@developer use tabs").await;
    for chat in ["all", "@developer"] {
        post(&client, chat, "stop").await;
        assert_eq!(
            texts(&client, chat).await[1..],
            ["Nothing is running here. developer is still at work on #1."]
        );
    }
    assert_eq!(get(&client, 1).await.status, WorkflowStatus::Running);

    post(&client, "#1", "stop").await;
    assert_eq!(get(&client, 1).await.status, WorkflowStatus::Cancelled);
    let all = runs(&client).await;
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].status, RunStatus::Cancelled);
    assert_eq!(approvals(&client).await, []);
    let flows: Vec<WorkflowRunInfo> =
        call(&client, method::WORKFLOW_RUNS, json!({ "limit": 10 })).await;
    assert_eq!(flows.len(), 1);
    assert_eq!(
        texts(&client, "#1").await.last().map(String::as_str),
        Some("Stopped 1 run: developer #1. Stopped the workflow `feature`.")
    );
}
