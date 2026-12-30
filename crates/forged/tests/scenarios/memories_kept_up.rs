//! How a bot keeps its memories up itself (spec §5.3, ADR 67): it replaces
//! and drops them in the run you ask it in, also those of another project,
//! and what's gone is read for 30 days. What a marked run may not do is in
//! `forged::tools::memory`.

use crate::harness::{Daemon, event, eventually, last_results, project_of, run_to_end, tainted};
use crate::memories::{WHY, find, list, save};
use forge_core::memory::GONE_KEPT_MS;
use forge_llm::FakeTurn;
use forge_proto::{MemoryWent, MemoryWhose};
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
    let how = listed.gone[0].gone.as_ref().expect("how it went");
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
    let [old] = listed.gone.as_slice() else {
        panic!("{:?}", listed.gone);
    };
    let shop = MemoryWhose::Project("shop".into());
    assert_eq!((old.text.as_str(), &old.whose), (SEED, &shop));
    assert_eq!(old.place.as_deref(), Some("shop"), "where it was learned");
    let gone = old.gone.as_ref().expect("how it went");
    assert_eq!(gone.how, MemoryWent::Replaced);
    assert_eq!(gone.why.as_deref(), Some("you said so"), "the newer one's");
    assert_eq!(gone.place.as_deref(), Some("all"));
    let now = "The tests need MySQL up: start it first.";
    assert_eq!(gone.now.as_deref(), Some(now));
}
