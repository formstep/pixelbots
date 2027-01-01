//! `#1 is finished: done?` (spec §8.4, §10.1, ADR 46): which ends of a
//! card's work ask it, what your yes and your no do, and that an answer
//! counts only for what was asked. That no bot puts a card in Done but at
//! your request is in [`crate::move_cards`]; that none answers an ask, in
//! [`crate::sessions`].

use crate::card_work::{FEATURE, export, ready, texts};
use crate::harness::{
    Daemon, all_approvals, approval, approvals, asked_with, assert_refused, call, command, event,
    file_permissions, next_ask, next_ask_of, not_done, post, resolve, runs, writes,
};
use crate::move_cards::{card, completed, started_by, yours};
use crate::routines::{noticed, project};
use crate::workflows::{get, until, workflow};
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    Actor, ApprovalInfo, ApprovalKind, ApprovalStatus, Ask, CardColumn, CardInfo, DoneAsk,
    DoneChanged, EditedFile, GrantScope, LineCount, Notification, RunSummary, Set, WorkflowStatus,
    code, method,
};
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;

/// The asks whether a card is done, answered or waiting, newest first.
pub async fn asked(client: &Client) -> Vec<ApprovalInfo> {
    let mut all = all_approvals(client).await;
    all.retain(|asked| asked.ask.kind() == ApprovalKind::Done);
    all
}

/// What `asked` asks; it must be whether a card is done.
pub fn whether(asked: &ApprovalInfo) -> &DoneAsk {
    match &asked.ask {
        Ask::Done(done) => done,
        other => panic!("not whether a card is done: {other:?}"),
    }
}

/// The next ask whether a card is done.
pub async fn next_done(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
) -> ApprovalInfo {
    next_ask_of(client, notes, ApprovalKind::Done).await
}

/// Move card `number` to `column`, as you.
async fn move_to(client: &Client, number: u64, column: &str) {
    let version = card(client, number).await.version;
    let to = json!({ "number": number, "version": version, "column": column });
    let _: CardInfo = call(client, method::CARD_MOVE, to).await;
}

/// A card of `bot`'s in Ready that waits for `for_`.
async fn waiting_for(client: &Client, title: &str, bot: Option<&str>, for_: u64) {
    let mut more = json!({ "blocked_by": [for_], "column": "ready" });
    if let Some(bot) = bot {
        more["assignee"] = json!({ "bot": bot });
    }
    yours(client, title, more).await;
}

/// The runs that worked card `number` as its own.
async fn runs_of(client: &Client, number: u64) -> Vec<RunSummary> {
    let mut all = runs(client).await;
    all.retain(|run| run.card == Some(number));
    all
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_card_asks_with_the_last_words_the_edits_and_what_a_yes_starts() {
    let turns = [
        writes("src/csv.rs", "one\ntwo\n"),
        FakeTurn::text("It exports now."),
    ];
    let rules = |f: &std::path::Path| file_permissions(f, "developer", "write = \"always\"");
    let (mut d, _dir) = Daemon::start_in_app(turns, rules).await;
    let (client, mut notes) = d.watcher().await;
    let first = export(&client).await;
    waiting_for(&client, "Import CSV", Some("developer"), 1).await;
    waiting_for(&client, "Ask Ada", None, 1).await;
    ready(&client, &first).await;
    let asked = next_done(&client, &mut notes).await;
    assert_eq!(
        (&*asked.requested_by, asked.run, asked.channel.as_deref()),
        ("developer", Some(1), Some("#1"))
    );
    let done = whether(&asked);
    assert_eq!(
        (done.card, &done.workflow, &done.changed),
        (1, &None, &None)
    );
    let said = done.said.as_ref().expect("its last words");
    assert_eq!((&*said.bot, &*said.text), ("developer", "It exports now."));
    let csv = EditedFile {
        path: "src/csv.rs".into(),
        lines: Some(LineCount {
            added: 2,
            removed: 0,
        }),
        deleted: false,
    };
    assert_eq!(done.edited, [csv]);
    let starts: Vec<_> = done.starts.iter().map(|s| (s.card, &*s.bot)).collect();
    assert_eq!(starts, [(2, "developer")]);
    let stays: Vec<_> = done.stays.iter().map(|s| (s.card, &*s.why)).collect();
    assert_eq!(stays, [(3, "it has no bot")]);
    assert_eq!(done.works_on.as_deref(), Some("developer"));
    assert_eq!(card(&client, 1).await.column, CardColumn::InProgress);

    let notice = noticed(&mut d).await;
    assert_eq!(notice.title, "developer is asking you");
    assert_eq!(
        notice.body,
        "#1 is finished: done? Open Pixelbots to answer."
    );
}

/// What it says may be what a page told it to say, so the ask says so.
#[tokio::test(flavor = "multi_thread")]
async fn the_ask_says_whether_the_work_had_read_content_from_outside() {
    for outside in [false, true] {
        let (d, _dir) = Daemon::start_in_app([FakeTurn::text("One.")], |_| {}).await;
        let (client, mut notes) = d.watcher().await;
        let first = export(&client).await;
        let mark = move |tx: &mut forge_store::Tx<'_>| {
            let mark = "UPDATE cards SET tainted = ?1 WHERE number = 1";
            Ok(tx.conn().execute(mark, [outside]).map(drop)?)
        };
        d.store().write(0, mark).await.expect("marked");
        ready(&client, &first).await;
        let asked = next_done(&client, &mut notes).await;
        assert_eq!(whether(&asked).tainted, outside);
    }
}

/// A run that didn't end by itself asks nothing, and nor does one of a
/// card that's in Done already.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_a_failure_an_interruption_and_a_card_in_done_ask_nothing() {
    for how in ["stopped", "cancelled", "failed", "interrupted", "in done"] {
        let (mut d, _dir) = Daemon::start_in_app([command("ls")], |_| {}).await;
        let (client, mut notes) = d.watcher().await;
        let first = export(&client).await;
        ready(&client, &first).await;
        let ask = next_ask(&mut notes).await;
        match how {
            "stopped" => {
                post(&client, "#1", "stop").await;
                event(&mut notes, "run.cancelled", "run:1").await;
            }
            "cancelled" => {
                let run = json!({ "run": 1 });
                let _: RunSummary = call(&client, method::RUN_CANCEL, run).await;
                event(&mut notes, "run.cancelled", "run:1").await;
            }
            "failed" => {
                let broken = FakeTurn::Fail(LlmError::Provider("it broke".into()));
                d.fake.push([broken]);
                let no = resolve(&client, ask, GrantScope::Deny, None).await;
                no.expect("taken");
                event(&mut notes, "run.failed", "run:1").await;
            }
            "interrupted" => {
                d.restart().await;
            }
            _ => {
                move_to(&client, 1, "done").await;
                d.fake.push([FakeTurn::text("Done.")]);
                let no = resolve(&client, ask, GrantScope::Deny, None).await;
                no.expect("taken");
                event(&mut notes, "run.completed", "run:1").await;
            }
        }
        let client = d.client().await;
        assert_eq!(asked(&client).await, [], "{how}");
    }
}

/// A run that follows is about to start: it's the one whose end asks. And
/// one ask is open for a card, however many runs it has had.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_last_of_the_runs_that_follow_each_other_asks_and_once() {
    let turns = [
        command("ls"),
        FakeTurn::text("One."),
        FakeTurn::text("Two."),
        FakeTurn::text("Three."),
    ];
    let (d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    let first = export(&client).await;
    ready(&client, &first).await;
    let ask = next_ask(&mut notes).await;
    post(&client, "#1", "and a header").await;
    let no = resolve(&client, ask, GrantScope::Deny, None).await;
    no.expect("taken");
    let second = next_done(&client, &mut notes).await;
    assert_eq!(second.run, Some(2), "run 1's end asked nothing");
    assert_eq!(asked(&client).await.len(), 1);

    // Naming its bot has it work on, as your words without a name do.
    post(&client, "#1", "@developer and sort it").await;
    let third = next_done(&client, &mut notes).await;
    assert_eq!(third.run, Some(3));
    let waiting: Vec<_> = approvals(&client).await.iter().map(|a| a.id).collect();
    assert_eq!(waiting, [third.id]);
    assert_eq!(
        approval(&client, second.id).await.status,
        ApprovalStatus::Rejected
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_that_has_gone_through_asks_and_one_you_stopped_doesnt() {
    let turns = [
        FakeTurn::text("Built."),
        command("ls"),
        FakeTurn::text("Not said."),
    ];
    let mut d = Daemon::start_with(turns, |f| workflow(f, "feature", FEATURE)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let first = export(&client).await;
    ready(&client, &first).await;
    let asked_first = next_done(&client, &mut notes).await;
    let done = whether(&asked_first);
    assert_eq!(done.workflow.as_deref(), Some("feature"));
    let said = done.said.as_ref().map(|said| &*said.text);
    assert_eq!(said, Some("Built."));
    assert_eq!(get(&client, 1).await.status, WorkflowStatus::Completed);
    let notice = noticed(&mut d).await;
    assert_eq!(
        notice.body,
        "#1 has gone through feature: done? Open Pixelbots to answer."
    );

    // Your no has the workflow go through again.
    not_done(&client, asked_first.id, "add a header")
        .await
        .expect("taken");
    next_ask(&mut notes).await;
    post(&client, "#1", "stop").await;
    until(&client, 2, WorkflowStatus::Cancelled).await;
    assert_eq!(asked(&client).await.len(), 1, "the first alone");
}

/// Three cards that wait for each other: your yes starts the next, and no
/// more.
#[tokio::test(flavor = "multi_thread")]
async fn your_yes_puts_the_card_in_done_and_starts_only_the_next() {
    let turns = [FakeTurn::text("One."), command("ls")];
    let (d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    let first = export(&client).await;
    waiting_for(&client, "Import CSV", Some("developer"), 1).await;
    waiting_for(&client, "Dates", Some("developer"), 2).await;
    ready(&client, &first).await;
    let asked = next_done(&client, &mut notes).await;
    let starts: Vec<_> = whether(&asked).starts.iter().map(|s| s.card).collect();
    assert_eq!(starts, [2]);
    // Twice at once, from two windows: one is taken.
    let other = d.client().await;
    let (a, b) = tokio::join!(
        resolve(&client, asked.id, GrantScope::Once, None),
        resolve(&other, asked.id, GrantScope::Once, None)
    );
    assert_eq!([&a, &b].iter().filter(|yes| yes.is_ok()).count(), 1);
    let taken = a.or(b).expect("one of them");
    assert_eq!(taken.status, ApprovalStatus::Approved);
    assert_eq!(card(&client, 1).await.column, CardColumn::Done);
    let next = started_by(&client, 2).await;
    next_ask(&mut notes).await;
    assert_eq!(runs_of(&client, 2).await.len(), 1);
    assert_eq!(runs_of(&client, 2).await[0].number, next);
    assert_eq!(runs_of(&client, 3).await, []);
    assert_eq!(card(&client, 3).await.column, CardColumn::Ready);
}

/// Whichever is first counts whole: the card is in Done and started the
/// next, or it's where you moved it and nothing started.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_while_the_card_moves_does_all_of_it_or_nothing() {
    for _ in 0..6 {
        let turns = [FakeTurn::text("One."), FakeTurn::text("Two.")];
        let (d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
        let (client, mut notes) = d.watcher().await;
        let first = export(&client).await;
        waiting_for(&client, "Import CSV", Some("developer"), 1).await;
        ready(&client, &first).await;
        let asked = next_done(&client, &mut notes).await;
        let other = d.client().await;
        let version = card(&client, 1).await.version;
        let to = json!({ "number": 1, "version": version, "column": "review" });
        let (yes, moved) = tokio::join!(
            resolve(&client, asked.id, GrantScope::Once, None),
            other.call::<_, CardInfo>(method::CARD_MOVE, to)
        );
        assert_ne!(yes.is_ok(), moved.is_ok(), "{yes:?} {moved:?}");
        let (column, started) = if yes.is_ok() {
            started_by(&client, 2).await;
            (CardColumn::Done, 1)
        } else {
            (CardColumn::Review, 0)
        };
        assert_eq!(card(&client, 1).await.column, column);
        assert_eq!(runs_of(&client, 2).await.len(), started);
        assert_eq!(
            approvals(&client)
                .await
                .iter()
                .filter(|a| a.id == asked.id)
                .count(),
            0
        );
    }
}

/// What you answer must be what you were asked: else nothing happens, and
/// you're asked anew, with what is true now.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_what_has_changed_since_does_nothing_and_asks_anew() {
    let turns = [FakeTurn::text("One."), command("ls")];
    let (d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    let first = export(&client).await;
    ready(&client, &first).await;
    let asked_first = next_done(&client, &mut notes).await;
    assert_eq!(whether(&asked_first).starts, []);

    waiting_for(&client, "Import CSV", Some("developer"), 1).await;
    let refused = resolve(&client, asked_first.id, GrantScope::Once, None).await;
    let refused = refused.expect_err("it starts something now");
    assert_refused(&refused, code::CONFLICT, "has changed since");
    assert_eq!(card(&client, 1).await.column, CardColumn::InProgress);
    assert_eq!(runs_of(&client, 2).await, []);
    let anew = next_done(&client, &mut notes).await;
    assert_refused(
        &refused,
        code::CONFLICT,
        &format!("pixelbots approval show {}", anew.id),
    );
    let now = whether(&anew);
    assert_eq!(now.changed, Some(DoneChanged::Starts));
    assert_eq!(now.starts.len(), 1);
    assert_eq!(now.said, whether(&asked_first).said);

    // The card itself, and a no counts no more than a yes.
    let version = card(&client, 1).await.version;
    let edit = json!({ "number": 1, "version": version, "title": "Export TSV" });
    let _: CardInfo = call(&client, method::CARD_EDIT, edit).await;
    let refused = not_done(&client, anew.id, "add a header").await;
    assert_refused(
        &refused.expect_err("another card now"),
        code::CONFLICT,
        "card #1 has changed since",
    );
    assert_eq!(runs_of(&client, 1).await.len(), 1);
    let anew = next_done(&client, &mut notes).await;
    assert_eq!(whether(&anew).title, "Export TSV");
    assert_eq!(whether(&anew).changed, Some(DoneChanged::Card));
    let waiting: Vec<_> = approvals(&client).await.iter().map(|a| a.id).collect();
    assert_eq!(waiting, [anew.id], "one at a time");

    let yes = resolve(&client, anew.id, GrantScope::Once, None).await;
    yes.expect("as it is now");
    assert_eq!(card(&client, 1).await.column, CardColumn::Done);
    started_by(&client, 2).await;
}

/// Your words are the no: they're on the card as your message, and its bot
/// alone works on, whoever they name.
#[tokio::test(flavor = "multi_thread")]
async fn your_no_is_words_that_its_bot_works_on_with() {
    let turns = [FakeTurn::text("One."), FakeTurn::text("Two.")];
    let (d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    let first = export(&client).await;
    ready(&client, &first).await;
    let asked = next_done(&client, &mut notes).await;

    let how = "pixelbots card not-done 1";
    let none = resolve(&client, asked.id, GrantScope::Deny, None).await;
    assert_refused(&none.expect_err("no words"), code::INVALID_PARAMS, how);
    let blank = not_done(&client, asked.id, " \n ").await;
    assert_refused(&blank.expect_err("no words"), code::INVALID_PARAMS, how);
    let long = not_done(&client, asked.id, &"a".repeat(200_000)).await;
    assert_refused(
        &long.expect_err("too long"),
        code::INVALID_PARAMS,
        "too long",
    );
    for scope in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let kept = resolve(&client, asked.id, scope, None).await;
        assert_refused(&kept.expect_err("no rule"), code::CONFLICT, how);
    }
    assert_eq!(
        approval(&client, asked.id).await.status,
        ApprovalStatus::Pending
    );
    assert_eq!(
        texts(&client, "#1").await.last().map(String::as_str),
        Some("One.")
    );

    let words = "stop here: @lead said no header is there";
    let taken = not_done(&client, asked.id, words).await.expect("taken");
    assert_eq!(taken.status, ApprovalStatus::Rejected);
    let again = next_done(&client, &mut notes).await;
    assert_eq!(again.run, Some(2));
    let all = runs(&client).await;
    assert!(all.iter().all(|run| run.bot == "developer"), "{all:?}");
    assert_eq!((all.len(), &*all[0].authorization), (2, "you_confirmed"));
    assert_eq!(asked_with(&d, words).len(), 1, "it reads them");
    assert!(texts(&client, "#1").await.contains(&words.to_string()));
}

/// Any other ask would drop them: you'd think its bot had read them.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_of_another_kind_takes_no_words() {
    let (d, _dir) = Daemon::start_in_app([FakeTurn::text("@you which one?")], |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer look").await;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Mention)
        .await
        .id;
    let refused = not_done(&client, ask, "add a header").await;
    assert_refused(
        &refused.expect_err("it's a mention"),
        code::INVALID_PARAMS,
        "only an ask for permission, or whether a card is done, takes words",
    );
    assert_eq!(
        approval(&client, ask).await.status,
        ApprovalStatus::Pending,
        "nor is it answered"
    );
}

/// What you write on the card without a name does what `n` does, and what
/// goes on with the card ends its ask: a question to another bot until
/// that's answered.
#[tokio::test(flavor = "multi_thread")]
async fn the_ask_goes_when_you_write_or_the_card_moves() {
    let turns = [FakeTurn::text("One."), FakeTurn::text("Two.")];
    let (d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    d.fake.push_for("Lead", [FakeTurn::text("It's fine.")]);
    let (client, mut notes) = d.watcher().await;
    let first = export(&client).await;
    ready(&client, &first).await;
    let asked = next_done(&client, &mut notes).await;
    // A note leaves it.
    post(&client, "#1", "@you: ask Ada").await;
    assert_eq!(
        approval(&client, asked.id).await.status,
        ApprovalStatus::Pending
    );
    let lead = post(&client, "#1", "@lead is that right?").await;
    assert_eq!(
        approval(&client, asked.id).await.status,
        ApprovalStatus::Expired
    );
    completed(&client, lead.runs[0].number).await;
    let asked = next_done(&client, &mut notes).await;
    let said = whether(&asked).said.as_ref().expect("the newest words");
    assert_eq!((&*said.bot, &*said.text), ("lead", "It's fine."));
    assert_eq!((&*asked.requested_by, asked.run), ("developer", Some(1)));

    let posted = post(&client, "#1", "the header is missing").await;
    assert_eq!(posted.runs[0].card, Some(1));
    let answered = approval(&client, asked.id).await;
    assert_eq!(answered.status, ApprovalStatus::Rejected);
    let again = next_done(&client, &mut notes).await;
    move_to(&client, 1, "review").await;
    assert_eq!(
        approval(&client, again.id).await.status,
        ApprovalStatus::Expired
    );
    let late = resolve(&client, again.id, GrantScope::Once, None).await;
    late.expect_err("it's gone");
    assert_eq!(card(&client, 1).await.column, CardColumn::Review);
}

/// On a card that no bot has any more the lead answers, and so it's the
/// lead that hears what's missing.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_hears_whats_missing_on_a_card_without_a_bot() {
    for by_answer in [true, false] {
        let (d, _dir) = Daemon::start_in_app([FakeTurn::text("One.")], |_| {}).await;
        d.fake.push_for("Lead", [FakeTurn::text("I'll see to it.")]);
        let (client, mut notes) = d.watcher().await;
        let first = export(&client).await;
        ready(&client, &first).await;
        let asked = next_done(&client, &mut notes).await;
        let version = card(&client, 1).await.version;
        let nobodys = json!({ "number": 1, "version": version, "assignee": Set::<Actor>::Clear });
        let _: CardInfo = call(&client, method::CARD_EDIT, nobodys).await;
        let asked = if by_answer {
            let old = not_done(&client, asked.id, "a header").await;
            old.expect_err("developer isn't its bot now");
            let anew = next_done(&client, &mut notes).await;
            assert_eq!(whether(&anew).works_on.as_deref(), Some("lead"));
            let taken = not_done(&client, anew.id, "a header").await;
            taken.expect("taken").id
        } else {
            let posted = post(&client, "#1", "a header").await;
            assert_eq!(posted.runs.len(), 1);
            asked.id
        };
        completed(&client, 2).await;
        let anew = next_done(&client, &mut notes).await;
        let last = runs(&client).await.remove(0);
        assert_eq!((&*last.bot, &*last.channel), ("lead", "#1"));
        let answered = approval(&client, asked).await;
        assert_eq!(answered.status, ApprovalStatus::Rejected);
        // It's no run of the card's own, but it's what came of your no.
        assert_eq!((whether(&anew).card, anew.run), (1, Some(2)));
        let said = whether(&anew).said.as_ref().expect("its words");
        assert_eq!((&*said.bot, &*said.text), ("lead", "I'll see to it."));
    }
}
