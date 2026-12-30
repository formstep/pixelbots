//! You're asked whether a card is done once nobody works on it any more
//! (spec §10.1, ADR 65): once, whatever came between the end of its work and
//! that, and with the newest report there is. What the ask itself does is in
//! [`crate::done_asks`].

use crate::arriving::{Shop, done_ask};
use crate::card_work::{FEATURE, export, ready};
use crate::copies::program;
use crate::done_asks::{asked, next_done, whether};
use crate::harness::{
    Daemon, approval, approvals, call, command, event, eventually, next_ask, next_ask_of, post,
    qa_bot, resolve, run_detail, writes,
};
use crate::move_cards::{card, yours};
use crate::routines::{noticed, project};
use crate::workflows::workflow;
use forge::Client;
use forge_core::approval::{Closed, Resolution, YesNo};
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    Actor, ApprovalInfo, ApprovalKind, ApprovalStatus, CardInfo, GrantScope, NotInWhy,
    Notification, RunSummary, Set, method,
};
use serde_json::json;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

const EXPORTED: &str = "Exported. @qa check it";

/// A card of developer's whose work has ended with a request to qa, which
/// has `checks` to do, in the folder `app`.
struct Reviewed {
    d: Daemon,
    _dir: tempfile::TempDir,
    client: Client,
    notes: UnboundedReceiver<Notification>,
    request: u64,
}

impl Reviewed {
    async fn new(checks: impl IntoIterator<Item = FakeTurn>) -> Self {
        let (d, dir) = Daemon::start_in_app([], qa_bot).await;
        d.fake.push_for("Developer", [FakeTurn::text(EXPORTED)]);
        d.fake.push_for("QA", checks);
        let (client, mut notes) = d.watcher().await;
        let first = export(&client).await;
        ready(&client, &first).await;
        let request = next_ask_of(&client, &mut notes, ApprovalKind::RunStart).await;
        event(&mut notes, "run.completed", "run:1").await;
        Self {
            d,
            _dir: dir,
            client,
            notes,
            request: request.id,
        }
    }

    async fn answer(&self, ask: u64, answer: GrantScope) {
        let taken = resolve(&self.client, ask, answer, None).await;
        taken.expect("taken");
    }

    /// qa begins as you say yes, and asks to run its command: that ask.
    async fn begins(&mut self) -> u64 {
        self.answer(self.request, GrantScope::Once).await;
        next_ask(&mut self.notes).await
    }

    /// The one ask there has been, of developer's: the run it's of, and
    /// whose words it shows.
    async fn asks_once(&mut self) -> (Option<u64>, String, String) {
        let ask = next_done(&self.client, &mut self.notes).await;
        assert_eq!(asked(&self.client).await.len(), 1, "one, at the end");
        assert_eq!(ask.requested_by, "developer");
        let said = whether(&ask).said.clone().expect("a report");
        (ask.run, said.bot, said.text)
    }
}

fn of(run: u64, bot: &str, text: &str) -> (Option<u64>, String, String) {
    (Some(run), bot.into(), text.into())
}

/// As developer's work ends the request to qa waits for you: that's all you
/// are asked. Whatever becomes of it, you're asked whether the card is done
/// after, once, and told so once.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_whose_bot_asks_for_a_review_asks_once_thats_over() {
    let broken = || FakeTurn::Fail(LlmError::Provider("it broke".into()));
    let at_limit = || FakeTurn::Fail(LlmError::RateLimited { retry_after: None });
    let fine = || FakeTurn::text("It's fine.");
    // What it says before it's through is no report.
    let first = || {
        let ls = json!({ "command": "ls" });
        FakeTurn::call("I'll read it first.", "run_command", &ls)
    };
    for (how, checks, said) in [
        ("refused", vec![], ("developer", EXPORTED)),
        ("lapsed", vec![], ("developer", EXPORTED)),
        ("done", vec![command("ls"), fine()], ("qa", "It's fine.")),
        ("failed", vec![first(), broken()], ("developer", EXPORTED)),
        ("stopped", vec![first()], ("developer", EXPORTED)),
        (
            "at your limit",
            vec![at_limit(), fine()],
            ("qa", "It's fine."),
        ),
    ] {
        let mut r = Reviewed::new(checks).await;
        assert_eq!(asked(&r.client).await, [], "{how}: it waits for you");
        match how {
            "refused" => r.answer(r.request, GrantScope::Deny).await,
            "lapsed" => {
                let id = i64::try_from(r.request).expect("an id");
                let lapse = move |tx: &mut forge_store::Tx<'_>| {
                    forge_store::approvals::close(tx, id, Closed::Expired, "forge")
                };
                r.d.store().write(0, lapse).await.expect("closed");
            }
            "at your limit" => {
                r.answer(r.request, GrantScope::Once).await;
                event(&mut r.notes, "run.waiting", "run:2").await;
                assert_eq!(asked(&r.client).await, [], "{how}");
                r.d.clock.sleep(Duration::from_secs(2 * 3600));
            }
            _ => {
                let ask = r.begins().await;
                assert_eq!(asked(&r.client).await, [], "{how}: qa works on it");
                if how == "stopped" {
                    let run = json!({ "run": 2 });
                    let _: RunSummary = call(&r.client, method::RUN_CANCEL, run).await;
                } else {
                    r.answer(ask, GrantScope::Deny).await;
                }
            }
        }
        assert_eq!(r.asks_once().await, of(1, said.0, said.1), "{how}");
        while !noticed(&mut r.d).await.body.contains("done?") {}
        r.d.stop().await;
        while let Ok(notice) = r.d.noticed.try_recv() {
            assert!(!notice.body.contains("done?"), "{how}: told twice");
        }
    }
}

/// forged stops after the review and before you're asked: it asks when it's
/// back.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_between_the_end_of_the_work_and_the_ask_still_asks() {
    let mut r = Reviewed::new([]).await;
    r.d.stop().await;
    let id = i64::try_from(r.request).expect("an id");
    let refused = move |tx: &mut forge_store::Tx<'_>| {
        forge_store::approvals::answer(tx, id, &Resolution::yes_no(YesNo::No), "you")
    };
    r.d.stopped_store()
        .write(0, refused)
        .await
        .expect("answered");
    r.d.boot().await;
    (r.client, r.notes) = r.d.watcher().await;
    assert_eq!(r.asks_once().await, of(1, "developer", EXPORTED));
}

/// developer goes on as you write, while qa still looks at it. Whichever
/// ends last, you're asked then, with that one's words, of developer's
/// newest run; and what either read from outside counts.
#[tokio::test(flavor = "multi_thread")]
async fn two_bots_at_once_ask_after_the_last_of_them() {
    for (last, words) in [("qa", "It's fine."), ("developer", "Fixed.")] {
        let mut r = Reviewed::new([command("ls"), FakeTurn::text("It's fine.")]).await;
        let qas = r.begins().await;
        r.d.fake
            .push_for("Developer", [command("ls"), FakeTurn::text("Fixed.")]);
        let posted = post(&r.client, "#1", "@developer add a header").await;
        assert_eq!((posted.runs[0].number, posted.runs[0].card), (3, Some(1)));
        let developers = next_ask(&mut r.notes).await;
        let mark = |tx: &mut forge_store::Tx<'_>| {
            let mark = "UPDATE runs SET tainted = 1 WHERE number = 2";
            Ok(tx.conn().execute(mark, []).map(drop)?)
        };
        r.d.store().write(0, mark).await.expect("marked");
        let (first, second) = if last == "qa" {
            ((developers, "run:3"), (qas, "run:2"))
        } else {
            ((qas, "run:2"), (developers, "run:3"))
        };
        r.answer(first.0, GrantScope::Deny).await;
        event(&mut r.notes, "run.completed", first.1).await;
        assert_eq!(asked(&r.client).await, [], "{last} still works on it");
        r.answer(second.0, GrantScope::Deny).await;
        assert_eq!(r.asks_once().await, of(3, last, words));
        assert!(!run_detail(&r.client, 3).await.run.tainted);
        assert!(whether(&asked(&r.client).await[0]).tainted, "qa's was");
    }
}

/// The review ends with a request to the card's own bot, whose run is its
/// newest though a message started it.
#[tokio::test(flavor = "multi_thread")]
async fn the_cards_bot_goes_on_after_the_review_and_its_the_one_that_asks() {
    let missing = "The header is missing. @developer add it";
    let mut r = Reviewed::new([FakeTurn::text(missing)]).await;
    r.d.fake.push_for("Developer", [FakeTurn::text("Added.")]);
    r.answer(r.request, GrantScope::Once).await;
    let request = next_ask_of(&r.client, &mut r.notes, ApprovalKind::RunStart).await;
    event(&mut r.notes, "run.completed", "run:2").await;
    assert_eq!(asked(&r.client).await, []);
    r.answer(request.id, GrantScope::Once).await;
    assert_eq!(r.asks_once().await, of(3, "developer", "Added."));
}

/// Nobody has the card any more as the review ends: you're asked all the
/// same, of the bot that did it.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_without_a_bot_asks_too() {
    let mut r = Reviewed::new([command("ls"), FakeTurn::text("It's fine.")]).await;
    let ask = r.begins().await;
    let version = card(&r.client, 1).await.version;
    let nobodys = json!({ "number": 1, "version": version, "assignee": Set::<Actor>::Clear });
    let _: CardInfo = call(&r.client, method::CARD_EDIT, nobodys).await;
    r.answer(ask, GrantScope::Deny).await;
    assert_eq!(r.asks_once().await, of(1, "qa", "It's fine."));
}

/// A workflow's work counts as one: the request of its step holds the ask
/// back as any does, and the ask is of the workflow.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_whose_step_asks_for_a_review_asks_after_it() {
    let setup = |f: &std::path::Path| {
        qa_bot(f);
        workflow(f, "feature", FEATURE);
    };
    let d = Daemon::start_with([FakeTurn::text("Built. @qa check it")], setup).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let first = export(&client).await;
    ready(&client, &first).await;
    let request = next_ask_of(&client, &mut notes, ApprovalKind::RunStart).await;
    event(&mut notes, "workflow.completed", "workflow:1").await;
    assert_eq!(asked(&client).await, []);
    let no = resolve(&client, request.id, GrantScope::Deny, None).await;
    no.expect("taken");
    let ask = next_done(&client, &mut notes).await;
    assert_eq!(whether(&ask).workflow.as_deref(), Some("feature"));
    assert_eq!(asked(&client).await.len(), 1);
}

/// A card of the shop's, with its work on its branch, that you said yes to
/// and that didn't come in as you had changed the same file.
async fn in_the_way(shop: &mut Shop) -> ApprovalInfo {
    let asked = shop.finished().await;
    forge_testkit::write(shop.at(), "src/lib.rs", "fn yours() {}\n");
    shop.yes(&asked).await;
    let again = shop.asks().await;
    assert!(is_in_the_way(&again));
    again
}

fn is_in_the_way(asked: &ApprovalInfo) -> bool {
    let missed = done_ask(asked).missed.as_ref();
    missed.is_some_and(|missed| matches!(missed.why, NotInWhy::InTheWay { .. }))
}

fn exports() -> [FakeTurn; 3] {
    [
        FakeTurn::call("", "read_file", &json!({ "path": "src/lib.rs" })),
        writes("src/lib.rs", "fn card() {}\n"),
        FakeTurn::text("Exported."),
    ]
}

/// Your yes came to nothing, and the ask says why. A question to qa takes
/// that ask away, and it comes back saying the same.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_that_comes_back_still_says_why_the_work_didnt_come_in() {
    let mut shop = Shop::with([], qa_bot).await;
    shop.d.fake.push_for("Developer", exports());
    let checks = [FakeTurn::text("It's right.")];
    shop.d.fake.push_for("QA", checks);
    let before = in_the_way(&mut shop).await;
    post(&shop.client, "#1", "@qa is it right?").await;
    let after = shop.asks().await;
    assert!(is_in_the_way(&after));
    let gone = approval(&shop.client, before.id).await;
    assert_eq!(gone.status, ApprovalStatus::Expired);
    let said = done_ask(&after).said.as_ref().expect("a report");
    assert_eq!((&*said.bot, &*said.text), ("qa", "It's right."));

    // Its bot goes on, so what went wrong may be mended, also where it
    // commits nothing.
    shop.d
        .fake
        .push_for("Developer", [FakeTurn::text("It fits now.")]);
    post(&shop.client, "#1", "@developer look again").await;
    let last = shop.asks().await;
    let said = done_ask(&last).said.as_ref().expect("a report");
    assert_eq!(said.text, "It fits now.");
    assert_eq!(done_ask(&last).missed, None);
}

/// The same of a check that couldn't start: both asks say how to mend it, or
/// to try again.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_that_comes_back_still_says_how_to_mend_a_check() {
    let mut shop = Shop::with([], qa_bot).await;
    shop.d.fake.push_for("Developer", exports());
    let checks = [FakeTurn::text("It's right.")];
    shop.d.fake.push_for("QA", checks);
    shop.checks(&["cargo-tset"]).await;
    let asked = shop.finished().await;
    shop.yes(&asked).await;
    let before = shop.asks().await;
    post(&shop.client, "#1", "@qa is it right?").await;
    let after = shop.asks().await;
    let missed = |ask| done_ask(ask).missed.clone().expect("why");
    let NotInWhy::Other(trouble) = missed(&before).why else {
        panic!("{before:?}");
    };
    let to_do = trouble.to_do.expect("what to do");
    assert!(to_do.ends_with(", or try again with `y`."), "{to_do}");
    assert_eq!(missed(&after), missed(&before));
}

/// The bot that is to mend what didn't come in fails: you're asked, with
/// what went wrong.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_fails_to_mend_a_card_leaves_the_ask_to_you() {
    let mut turns = exports().to_vec();
    turns.push(FakeTurn::Fail(LlmError::Provider("it broke".into())));
    let mut shop = Shop::new(turns).await;
    program(shop.at(), "check.sh", "exit 1");
    shop.checks(&["./check.sh"]).await;
    let asked = shop.finished().await;
    shop.yes(&asked).await;
    let again = shop.asks().await;
    let missed = done_ask(&again).missed.as_ref().expect("why");
    assert!(matches!(missed.why, NotInWhy::Check { .. }), "{missed:?}");
    assert_eq!(again.run, Some(1));
}

/// What's kept of #1 doesn't read, as it's looked at or only as it's asked
/// about: #2 is asked about all the same, and #1 once that's mended.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_that_cant_be_asked_about_holds_up_no_other() {
    for (breaks, mends) in [
        (
            "INSERT INTO card_arrivals (card, repository, tip, agreed_at, approval, step)
                 VALUES (1, '/shop', 'a', 1, 1, '?')",
            "DELETE FROM card_arrivals",
        ),
        (
            "UPDATE runs SET taint_sources = '?' WHERE number = 2",
            "UPDATE runs SET taint_sources = '[]' WHERE number = 2",
        ),
    ] {
        let mut r = Reviewed::new([FakeTurn::text("It's fine.")]).await;
        r.answer(r.request, GrantScope::Once).await;
        r.asks_once().await;
        r.d.fake
            .push_for("Developer", [FakeTurn::text("Imported.")]);
        let more = json!({ "assignee": { "bot": "developer" }, "column": "ready" });
        yours(&r.client, "Import CSV", more).await;
        assert_eq!(whether(&next_done(&r.client, &mut r.notes).await).card, 2);
        r.d.stop().await;
        let both_due = move |tx: &mut forge_store::Tx<'_>| {
            for card in [1, 2] {
                forge_store::approvals::close_done(tx, card)?;
            }
            Ok(tx.conn().execute(breaks, []).map(drop)?)
        };
        let broken = r.d.stopped_store().write(0, both_due).await;
        broken.expect("written");
        r.d.boot().await;
        let client = r.d.client().await;
        let asks_about = async |cards: &[u64]| {
            eventually("the asks", async || {
                let waiting = approvals(&client).await;
                let of: Vec<_> = waiting.iter().map(|ask| whether(ask).card).collect();
                (of == cards).then_some(())
            })
            .await;
        };
        asks_about(&[2]).await;
        let mend =
            move |tx: &mut forge_store::Tx<'_>| Ok(tx.conn().execute(mends, []).map(drop)?);
        r.d.store().write(0, mend).await.expect("mended");
        asks_about(&[2, 1]).await;
    }
}
