//! A yes that comes to nothing (spec §10.1, ADR 65): you're asked again
//! about all there is by then, and a card you've put in Done meanwhile isn't
//! asked about, but you're told that its work isn't in.

use crate::arriving::{Shop, coming, done_ask};
use crate::card_work::texts;
use crate::copies::program;
use crate::done_asks::asked;
use crate::harness::{
    approvals, call, command, event, eventually, file_permissions, next_ask, post, qa_bot, resolve,
    writes,
};
use crate::move_cards::{card, yours};
use crate::routines::{MANY_LOOKS, noticed};
use forge_llm::FakeTurn;
use forge_proto::{
    CardColumn, CardInfo, ComingNow, DoneChanged, GrantScope, NotInWhy, RunStatus, method,
};
use forge_store::card_arrivals::{self, Step};
use serde_json::json;
use std::path::PathBuf;

/// developer writes over `src/lib.rs`, which it has read.
fn exports() -> [FakeTurn; 3] {
    [
        FakeTurn::call("", "read_file", &json!({ "path": "src/lib.rs" })),
        writes("src/lib.rs", "fn card() {}\n"),
        FakeTurn::text("Exported."),
    ]
}

/// Checks that wait until the file it returns is there, and then run `after`.
async fn gated(shop: &Shop, after: &str) -> PathBuf {
    let gate = shop.d.home.path().join("gate");
    let waits = format!("while [ ! -e {} ]; do sleep 0.05; done", gate.display());
    program(shop.at(), "check.sh", &format!("{waits}\n{after}"));
    shop.checks(&["./check.sh"]).await;
    gate
}

/// Card #1, which you said yes to, waits for #2 to come in, which it does
/// once the file it returns is there. qa is to do `checks`.
async fn waits_its_turn(checks: impl IntoIterator<Item = FakeTurn>) -> (Shop, PathBuf) {
    let mut shop = Shop::with([], |f| {
        qa_bot(f);
        file_permissions(f, "qa", "write = \"always\"");
    })
    .await;
    let gate = gated(&shop, "").await;
    shop.d.fake.push_for("Developer", exports());
    let second = [writes("src/csv.rs", "csv\n"), FakeTurn::text("Imported.")];
    shop.d.fake.push_for("Developer", second);
    shop.d.fake.push_for("QA", checks);
    let first = shop.finished().await;
    let more = json!({ "assignee": { "bot": "developer" }, "column": "ready" });
    yours(&shop.client, "Import CSV", more).await;
    let second = shop.asks().await;
    shop.yes(&second).await;
    shop.yes(&first).await;
    eventually("it waits its turn", async || {
        (coming(&shop.client, 1).await == Some(ComingNow::After(2))).then_some(())
    })
    .await;
    (shop, gate)
}

async fn take_back(shop: &Shop) {
    let one = json!({ "number": 1 });
    let _: CardInfo = call(&shop.client, method::CARD_TAKE_BACK, one).await;
}

/// qa reads something from outside after your yes. Whatever keeps that yes
/// from coming in, the next ask knows of qa's run: a yes to it is one to
/// qa's work.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_after_a_yes_that_came_to_nothing_is_about_what_was_done_since_too() {
    for how in ["it commits", "it only reads", "you take it back"] {
        let mut checks = vec![FakeTurn::text("Tested.")];
        if how == "it commits" {
            checks.insert(0, writes("src/qa.rs", "qa\n"));
        }
        let (mut shop, gate) = waits_its_turn(checks).await;
        post(&shop.client, "#1", "@qa is it right?").await;
        event(&mut shop.notes, "run.completed", "run:3").await;
        let mark = |tx: &mut forge_store::Tx<'_>| {
            let mark = "UPDATE runs SET tainted = 1 WHERE number = 3";
            Ok(tx.conn().execute(mark, []).map(drop)?)
        };
        shop.d.store().write(0, mark).await.expect("marked");
        match how {
            "you take it back" => take_back(&shop).await,
            "it only reads" => {
                forge_testkit::write(shop.at(), "src/lib.rs", "fn yours() {}\n");
                std::fs::write(&gate, "").expect("open");
            }
            _ => std::fs::write(&gate, "").expect("open"),
        }
        let again = shop.asks().await;
        let done = done_ask(&again);
        assert_eq!((done.card, again.run), (1, Some(1)), "{how}");
        assert!(done.tainted, "{how}: qa's run was");
        let said = done.said.as_ref().expect("a report");
        assert_eq!((&*said.bot, &*said.text), ("qa", "Tested."), "{how}");
        let edited: Vec<_> = done.edited.iter().map(|file| &*file.path).collect();
        let missed = done.missed.as_ref().map(|missed| &missed.why);
        match how {
            "it commits" => {
                assert_eq!(edited, ["src/lib.rs", "src/qa.rs"]);
                assert_eq!(done.changed, Some(DoneChanged::Commit));
            }
            "it only reads" => {
                assert_eq!(edited, ["src/lib.rs"]);
                assert!(matches!(missed, Some(NotInWhy::InTheWay { .. })));
                // The ask is what tells you of it.
                tokio::time::sleep(MANY_LOOKS).await;
                while let Ok(notice) = shop.d.noticed.try_recv() {
                    assert!(!notice.title.contains("didn't come in"), "{notice:?}");
                }
            }
            _ => assert_eq!((edited, missed), (vec!["src/lib.rs"], None)),
        }
    }
}

/// You take your yes back while qa looks at the card: that's no moment to
/// ask you again, and once qa is done it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_taken_back_while_a_bot_works_there_asks_after_that() {
    let (mut shop, _gate) = waits_its_turn([command("ls"), FakeTurn::text("It's right.")]).await;
    post(&shop.client, "#1", "@qa is it right?").await;
    let ask = next_ask(&mut shop.notes).await;
    take_back(&shop).await;
    let waiting = approvals(&shop.client).await;
    let ids: Vec<_> = waiting.iter().map(|a| a.id).collect();
    assert_eq!(ids, [ask], "qa's alone");
    let no = resolve(&shop.client, ask, GrantScope::Deny, None).await;
    no.expect("taken");
    let again = shop.asks().await;
    assert_eq!(done_ask(&again).card, 1);
}

/// You put the card in Done as its branch is about to come in, which can't
/// be taken back any more, and then it doesn't: the card says why and you're
/// told once, and nothing asks whether a card in Done is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_put_in_done_whose_work_doesnt_come_in_says_so_and_asks_nothing() {
    let commits = "git checkout -qf forge/card-1 && echo x > later.txt && git add -A && \
                   git -c user.name=a -c user.email=a@a commit -qm later";
    for (after, yours_too, says) in [
        ("exit 1", false, "`./check.sh` failed"),
        (
            "",
            true,
            "changes of yours that aren't committed are in the way in src/lib.rs",
        ),
        (
            commits,
            false,
            "its branch has other work than you said yes to",
        ),
    ] {
        let mut shop = Shop::new(exports()).await;
        let gate = gated(&shop, after).await;
        let first = shop.finished().await;
        let main = shop.main();
        shop.yes(&first).await;
        let checks = ComingNow::Checking("./check.sh".into());
        eventually("it's checked", async || {
            (coming(&shop.client, 1).await == Some(checks.clone())).then_some(())
        })
        .await;
        // The branch moves in a moment too short to move the card in.
        let lands = |tx: &mut forge_store::Tx<'_>| {
            let arrival = card_arrivals::coming_of(tx.conn(), 1)?.expect("it comes in");
            let landing = Step::Landing {
                from: "a".into(),
                merge: "b".into(),
                checks: Vec::new(),
            };
            let turn = arrival.turn.expect("its turn");
            card_arrivals::at_step(tx, 1, turn, &landing).map(drop)
        };
        shop.d.store().write(0, lands).await.expect("written");
        let version = card(&shop.client, 1).await.version;
        let to = json!({ "number": 1, "version": version, "column": "done" });
        let _: CardInfo = call(&shop.client, method::CARD_MOVE, to).await;
        if yours_too {
            forge_testkit::write(shop.at(), "src/lib.rs", "fn yours() {}\n");
        }
        std::fs::write(&gate, "").expect("open");

        shop.not_in(1, 0).await;
        let said = texts(&shop.client, "#1").await.pop().expect("its news");
        let whole = format!("its work didn't come in: {says}. Nothing of yours has changed.");
        assert_eq!(said, whole);
        let told = loop {
            let notice = noticed(&mut shop.d).await;
            if !notice.body.contains("done?") {
                break notice;
            }
        };
        assert_eq!(told.title, "#1 didn't come in", "{says}");
        let body = "It's in Done without its work. Open Forge to see why.";
        assert_eq!(told.body, body);
        assert_eq!(card(&shop.client, 1).await.column, CardColumn::Done);
        assert_eq!(shop.main(), main);
        assert_eq!(asked(&shop.client).await.len(), 1, "{says}: the first");
        let runs = crate::harness::runs(&shop.client).await;
        assert!(runs.iter().all(|run| run.status == RunStatus::Completed));
        assert_eq!(runs.len(), 1, "{says}: nobody mends it");
        shop.d.stop().await;
        let more = shop.d.noticed.try_recv();
        assert!(more.is_err(), "{says}: told twice: {more:?}");
    }
}
