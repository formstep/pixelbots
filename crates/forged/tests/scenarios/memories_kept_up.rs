//! How a bot keeps its memories up itself (spec §5.3, ADR 67): it replaces
//! and drops them in the run you ask it in, also those of another project,
//! and what's gone is read for 30 days. What a marked run may not do is in
//! `forged::tools::memory`.

use crate::harness::{Daemon, event, eventually, last_results, project_of, run_to_end, tainted};
use crate::memories::{WHY, find, list, save};
use forge_core::Clock;
use forge_core::memory::GONE_KEPT_MS;
use forge_core::memory::score::WEEK_MS;
use forge_llm::FakeTurn;
use forge_proto::{GoneMemory, MemoryWent, MemoryWhose};
use serde_json::json;
use std::time::Duration;

const SEED: &str = "The tests need Postgres up: start it first.";

/// Saves [`SEED`] in the project `shop`, as memory 1.
async fn learned_in_shop(d: &Daemon) {
    let (client, mut notes) = d.watcher().await;
    project_of(&client, "shop", &["developer"]).await;
    d.fake.push([save(SEED, &[]), FakeTurn::text("Saved.")]);
    let posted = crate::harness::post(&client, "shop", "@developer remember this").await;
    let run = posted.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{run}")).await;
    assert_eq!(list(&client, "developer").await.count, 1);
}

/// `@developer forget that …` in the factory's chat, of what it learned in
/// another project: it finds the one you mean and drops it.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_told_to_forget_drops_a_memory_of_another_project() {
    let d = Daemon::start([]).await;
    learned_in_shop(&d).await;
    let (client, mut notes) = d.watcher().await;
    let drops = json!({ "number": 1, "why": "you said they don't need it" });
    d.fake.push([
        find(&json!({ "words": "tests postgres" })),
        FakeTurn::call("", "drop_memory", &drops),
        find(&json!({ "number": 1 })),
        FakeTurn::text("Forgotten: that the tests need Postgres."),
    ]);
    let asks = "@developer forget that the tests need Postgres";
    let run = run_to_end(&client, &mut notes, asks, "completed").await.run;

    let said = last_results(&d);
    let its = format!("Memory 1 (saved by you in run #1, from shop):\n<memory>\n{SEED}\n</memory>");
    assert!(said[0].ends_with(&its), "{}", said[0]);
    assert!(said[1].starts_with("Dropped memory 1."), "{}", said[1]);
    let gone = format!(
        "{its}\n\nLearned from this:\n<why>\n{WHY}\n</why>\n\nIt's gone: you dropped it in run \
         #{}, for this:\n<why>\nyou said they don't need it\n</why>",
        run.number
    );
    assert_eq!(said[2], gone);
    let listed = list(&client, "developer").await;
    assert_eq!((listed.count, listed.gone.len()), (0, 1));
    let how = &listed.gone[0].gone;
    assert_eq!(how.how, MemoryWent::Dropped);
    assert_eq!(how.why.as_deref(), Some("you said they don't need it"));
    assert_eq!((how.place.as_deref(), &how.now), (Some("all"), &None));
    assert!(!tainted(&d, run.number).await);

    // Forge's hourly look lets its words go after 30 days.
    let kept = async || {
        let read = |c: &forge_store::Connection| {
            let body = "SELECT body FROM memories WHERE id = 1";
            Ok(c.query_row(body, [], |r| r.get::<_, String>(0))?)
        };
        d.store().read(read).await.expect("the row stays")
    };
    assert_eq!(kept().await, SEED);
    let days = u64::try_from(GONE_KEPT_MS).expect("a while") + 3_600_000;
    d.clock.sleep(Duration::from_millis(days));
    eventually("its words go", async || {
        kept().await.is_empty().then_some(())
    })
    .await;
    assert_eq!(list(&client, "developer").await.gone, []);
}

/// A run that's given memories is told to say which held, and what it says
/// moves their scores. What no request needs fades while its bot works, and
/// goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_says_which_memories_held_and_the_unused_ones_fade() {
    let d = Daemon::start([]).await;
    let (client, mut notes) = d.watcher().await;
    d.fake.push([save(SEED, &[]), FakeTurn::text("Saved.")]);
    run_to_end(&client, &mut notes, "@developer remember", "completed").await;
    let told = |n| crate::harness::asked(&d, n);
    assert!(!told(0).contains("judge_memories"), "it was given none");
    let score = async || list(&client, "developer").await.memories[0].score;
    assert_eq!(score().await, Some(70), "you started that run");

    d.fake.push([
        FakeTurn::call("", "judge_memories", &json!({ "held": [1] })),
        FakeTurn::text("They pass."),
    ]);
    let asks = "@developer do the tests pass with Postgres?";
    run_to_end(&client, &mut notes, asks, "completed").await;
    assert!(told(2).contains("judge_memories"), "{}", told(2));
    assert_eq!(last_results(&d), ["Memory 1 held."]);
    assert_eq!(score().await, Some(80));

    // Nearly too low, and a week in which its bot did other work.
    let low = |tx: &mut forge_store::Tx<'_>| {
        Ok(tx.conn().execute("UPDATE memories SET score = 31", [])?)
    };
    d.store().write(d.clock.now_ms(), low).await.expect("low");
    let week = Duration::from_millis(u64::try_from(WEEK_MS).expect("a while"));
    d.clock.sleep(week);
    d.fake.push([FakeTurn::text("Hello.")]);
    run_to_end(&client, &mut notes, "@developer hello", "completed").await;
    d.clock.sleep(week);
    let gone = eventually("it goes", async || {
        list(&client, "developer").await.gone.pop()
    })
    .await;
    assert_eq!(gone.memory.id, 1);
    assert_eq!(gone.gone.how, MemoryWent::Dropped);
    assert_eq!(gone.gone.why.as_deref(), Some("not needed for a while"));
    assert_eq!(gone.gone.place, None);
}

/// Not even in a run you told: what drops it there is `drop_memory`.
#[tokio::test(flavor = "multi_thread")]
async fn a_bots_wrong_alone_never_drops_a_memory_for_every_project() {
    let d = Daemon::start([]).await;
    let (client, mut notes) = d.watcher().await;
    let general = json!({ "text": SEED, "why": WHY, "every_project": true });
    d.fake.push([
        FakeTurn::call("", "save_memory", &general),
        FakeTurn::text("Saved."),
    ]);
    let asks = "@developer remember for every project";
    run_to_end(&client, &mut notes, asks, "completed").await;
    assert_eq!(
        list(&client, "developer").await.memories[0].whose,
        MemoryWhose::EveryProject
    );

    for score in [50, 30, 30] {
        d.fake.push([
            FakeTurn::call("", "judge_memories", &json!({ "wrong": [1] })),
            FakeTurn::text("They don't need it."),
        ]);
        let asks = "@developer do the tests need Postgres?";
        run_to_end(&client, &mut notes, asks, "completed").await;
        let stays = "Memory 1 was wrong. It's for every project, so it stays: say in your reply \
                     that it's wrong, so that the person can tell you to forget it.";
        assert_eq!(last_results(&d), [stays]);
        let listed = list(&client, "developer").await;
        assert_eq!(listed.gone, []);
        assert_eq!(listed.memories[0].score, Some(score));
    }

    let drops = json!({ "number": 1, "why": "you said so" });
    d.fake.push([
        FakeTurn::call("", "drop_memory", &drops),
        FakeTurn::text("Forgotten."),
    ]);
    let asks = "@developer forget that the tests need Postgres";
    run_to_end(&client, &mut notes, asks, "completed").await;
    assert_eq!(list(&client, "developer").await.count, 0);
}

/// The new one is shop's too, though you said it in the factory's chat.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_told_of_a_change_replaces_a_memory_where_it_holds() {
    let d = Daemon::start([]).await;
    learned_in_shop(&d).await;
    let (client, mut notes) = d.watcher().await;
    let newer = json!({ "text": "The tests need MySQL up: start it first.", "why": "you said so" });
    let mut instead = newer.clone();
    instead["replaces"] = json!(1);
    d.fake.push([
        FakeTurn::call("", "save_memory", &newer),
        FakeTurn::call("", "save_memory", &instead),
        FakeTurn::text("It's MySQL now."),
    ]);
    let asks = "@developer the shop's tests need MySQL now";
    run_to_end(&client, &mut notes, asks, "completed").await;
    let said = last_results(&d);
    assert!(
        said[0].starts_with("Nothing was saved yet: "),
        "{}",
        said[0]
    );
    assert!(said[0].contains(SEED), "{}", said[0]);
    assert_eq!(
        said[1],
        "Saved as memory 2, for shop, in place of memory 1."
    );
    let listed = list(&client, "developer").await;
    let kept: Vec<_> = listed.memories.iter().map(|m| m.id).collect();
    assert_eq!(kept, [2]);
    let [GoneMemory { memory: old, gone }] = listed.gone.as_slice() else {
        panic!("{:?}", listed.gone);
    };
    let shop = MemoryWhose::Project("shop".into());
    assert_eq!((old.text.as_str(), &old.whose), (SEED, &shop));
    assert_eq!(old.place.as_deref(), Some("shop"), "where it was learned");
    assert_eq!(gone.how, MemoryWent::Replaced);
    assert_eq!(gone.why.as_deref(), Some("you said so"), "the newer one's");
    assert_eq!(gone.place.as_deref(), Some("all"));
    let now = "The tests need MySQL up: start it first.";
    assert_eq!(gone.now.as_deref(), Some(now));
}
