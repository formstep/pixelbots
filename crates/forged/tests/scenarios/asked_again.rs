//! A yes that comes to nothing (spec §10.1, ADR 65): you're asked again
//! about all there is by then, and a card you've put in Done meanwhile isn't
//! asked about, but you're told that its work isn't in.

use crate::arriving::{Shop, coming, done_ask};
use crate::card_work::{ready, texts};
use crate::copies::program;
use crate::done_asks::asked;
use crate::harness::{
    approvals, call, command, event, eventually, file_permissions, git, next_ask, post, qa_bot,
    resolve, writes,
};
use crate::move_cards::{card, yours};
use crate::routines::{MANY_LOOKS, noticed};
use forge_core::board::Column;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, CardColumn, CardInfo, CardNews, ComingNow, DoneChanged, GrantScope, NotInWhy,
    RunStatus, YourFiles, method,
};
use forge_store::card_arrivals::{self, Step};
use forge_store::cards;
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

/// Run `number` had read something from outside.
async fn taint(shop: &Shop, number: i64) {
    let mark = move |tx: &mut forge_store::Tx<'_>| {
        let mark = "UPDATE runs SET tainted = 1 WHERE number = ?1";
        Ok(tx.conn().execute(mark, [number]).map(drop)?)
    };
    shop.d.store().write(0, mark).await.expect("marked");
}

/// You put card #1 in Done, without a yes.
async fn put_in_done(shop: &Shop) {
    let version = card(&shop.client, 1).await.version;
    let to = json!({ "number": 1, "version": version, "column": "done" });
    let _: CardInfo = call(&shop.client, method::CARD_MOVE, to).await;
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
        taint(&shop, 3).await;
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

/// You say yes to card #1, and put it in Done as its branch is about to come
/// in, which can't be taken back any more.
async fn put_in_done_as_it_lands(shop: &mut Shop) {
    let first = shop.finished().await;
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
    put_in_done(shop).await;
}

/// The next notification that isn't of an ask.
async fn told_besides_asks(shop: &mut Shop) -> forged::Notice {
    loop {
        let notice = noticed(&mut shop.d).await;
        if !notice.body.contains("done?") {
            return notice;
        }
    }
}

/// `asked` comes after `run`, and is also about the first, tainted one,
/// whose work isn't in.
fn asks_about_both(asked: &ApprovalInfo, run: u64) {
    let ask = done_ask(asked);
    assert_eq!((ask.card, asked.run), (1, Some(run)));
    assert!(ask.tainted, "after run {run}: the first was");
    let edited: Vec<_> = ask.edited.iter().map(|file| &*file.path).collect();
    assert_eq!(edited, ["src/lib.rs", "src/more.rs"], "after run {run}");
}

/// You put a card in Done without a yes, which merges nothing, and later in
/// Ready: what's on its branch is still what your next yes brings in.
#[tokio::test(flavor = "multi_thread")]
async fn work_on_a_branch_you_never_said_yes_to_is_asked_about_after_done_too() {
    let more = [writes("src/more.rs", "more\n"), FakeTurn::text("More.")];
    let mut shop = Shop::new(exports().into_iter().chain(more)).await;
    shop.finished().await;
    taint(&shop, 1).await;
    put_in_done(&shop).await;
    let done = card(&shop.client, 1).await;
    assert_eq!(done.column, CardColumn::Done);
    ready(&shop.client, &done).await;
    asks_about_both(&shop.asks().await, 2);
}

/// Its work didn't come in, so you move the card from Done to Ready, as its
/// line says, and then once more without answering. The yes you're asked for
/// after that brings in what the first run did too, so each ask has its
/// files and its warning.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_moved_from_done_to_ready_asks_about_the_work_that_didnt_come_in_too() {
    let more = [
        writes("src/more.rs", "more\n"),
        FakeTurn::text("More."),
        FakeTurn::text("That's all."),
    ];
    let mut shop = Shop::new(exports().into_iter().chain(more)).await;
    let gate = gated(&shop, "test -e src/more.rs").await;
    put_in_done_as_it_lands(&mut shop).await;
    taint(&shop, 1).await;
    std::fs::write(&gate, "").expect("open");
    let not = shop.not_in(1, 0).await;
    let to_do = "To bring it in, move the card to Ready: its bot goes on, and you're asked again.";
    assert_eq!(not.to_do.as_deref(), Some(to_do));

    for run in [2, 3] {
        let done = card(&shop.client, 1).await;
        ready(&shop.client, &done).await;
        asks_about_both(&shop.asks().await, run);
        if run == 2 {
            put_in_done(&shop).await;
        }
    }
    let again = approvals(&shop.client).await.pop().expect("the last ask");
    shop.yes(&again).await;
    let came = shop.news(1, 1).await;
    assert!(matches!(came, CardNews::CameIn(_)), "{came:?}");
    assert!(shop.has("src/more.rs"));
    let text = std::fs::read_to_string(shop.at().join("src/lib.rs"));
    assert_eq!(text.expect("the first run's"), "fn card() {}\n");
}

/// Your branch has the work of a card in Done, and a file you changed kept
/// yours from coming along: that's work that's in, and you're told of your
/// files.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_in_done_whose_work_is_in_without_your_files_says_that() {
    let mut shop = Shop::new(exports()).await;
    shop.finished().await;
    forge_testkit::write(shop.at(), "src/lib.rs", "fn yours() {}\n");
    let from = shop.main();
    let tip = git(shop.at(), &["rev-parse", "forge/card-1"]);
    let tree = format!("{tip}^{{tree}}");
    let commit = ["commit-tree", &tree, "-p", &from, "-p", &tip, "-m", "in"];
    let merge = git(shop.at(), &commit);
    git(shop.at(), &["update-ref", "refs/heads/main", &merge]);
    // As a forged that stopped right after that leaves it.
    let folder = shop.at().canonicalize().expect("a path");
    let repository = folder.display().to_string();
    let landing = Step::Landing {
        from,
        merge: merge.clone(),
        checks: Vec::new(),
    };
    let lands = move |tx: &mut forge_store::Tx<'_>| {
        let turn = card_arrivals::agreed(tx, 1, &repository, &tip, 1)?.turn;
        card_arrivals::at_step(tx, 1, turn.expect("a turn"), &landing)?;
        let version = cards::get(tx.conn(), 1)?.expect("it").version;
        cards::move_to(tx, 1, version, Column::Done, cards::By::You).map(drop)
    };
    shop.d.store().write(0, lands).await.expect("written");

    let came = shop.in_now(1).await;
    assert_eq!(came.merge, Some(merge));
    assert!(matches!(came.files, YourFiles::Behind(_)), "{came:?}");
    let told = told_besides_asks(&mut shop).await;
    assert_eq!(told.title, "Your files don't have #1 yet");
    let body =
        "Its work is in main, but your files couldn't be updated. Open Pixelbots to see why.";
    assert_eq!(told.body, body);
    let text = std::fs::read_to_string(shop.at().join("src/lib.rs"));
    assert_eq!(text.expect("yours"), "fn yours() {}\n");
}

/// You put the card in Done as its branch is about to come in, and then it
/// doesn't: the card says why and you're told once, and nothing asks whether
/// a card in Done is done.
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
        let main = shop.main();
        put_in_done_as_it_lands(&mut shop).await;
        if yours_too {
            forge_testkit::write(shop.at(), "src/lib.rs", "fn yours() {}\n");
        }
        std::fs::write(&gate, "").expect("open");

        let not = shop.not_in(1, 0).await;
        assert_eq!(
            not.to_do.expect("what to do").contains("stash it, then"),
            yours_too
        );
        let said = texts(&shop.client, "#1").await.pop().expect("its news");
        let whole = format!("its work didn't come in: {says}. Nothing of yours has changed.");
        assert_eq!(said, whole);
        let told = told_besides_asks(&mut shop).await;
        assert_eq!(told.title, "#1 didn't come in", "{says}");
        let body = "It's in Done without its work. Open Pixelbots to see why.";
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
