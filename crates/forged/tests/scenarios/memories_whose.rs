//! Whose a bot's memory is (spec §5.3, ADR 67): its project's, or every
//! project's if you told the bot so. A run is given those of its own project
//! and the general ones, and never another project's.

use crate::harness::{Daemon, MAC, MAIN, event, last_results, post, project_of, tainted};
use crate::memories::{WHY, create, find, list, recalled, save};
use crate::routines;
use crate::routines_by_hand::by_hand;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{CardInfo, EventRecord, Notification, method};
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;

const SEED: &str = "Seed the test database first; the suite assumes it.";
const SAY: &str = "Say which tests you ran.";

fn save_for_every_project(text: &str) -> FakeTurn {
    let args = json!({ "text": text, "every_project": true, "why": WHY });
    FakeTurn::call("", "save_memory", &args)
}

/// Says `text` in `place` and waits for its run to end; the run's number.
async fn said_in(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    place: &str,
    text: &str,
) -> u64 {
    let number = post(client, place, text).await.runs[0].number;
    ended(notes, number).await;
    number
}

async fn ended(notes: &mut UnboundedReceiver<Notification>, number: u64) -> EventRecord {
    event(notes, "run.completed", &format!("run:{number}")).await
}

/// What was said stays in its project, and so does what its bot learned
/// there. What you told the bot for every project goes with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_has_its_own_projects_memories_and_the_general_ones() {
    let d = Daemon::start([
        save(SEED, &[]),
        FakeTurn::text("Saved."),
        save_for_every_project(SAY),
        FakeTurn::text("The export is done."),
        FakeTurn::text("Seed it."),
        FakeTurn::text("No idea."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    for project in ["csv-export", "web"] {
        project_of(&client, project, &["developer"]).await;
    }
    let first = said_in(
        &client,
        &mut notes,
        "csv-export",
        "@developer remember this",
    )
    .await;
    let asks = "@developer always say which semicolons you use";
    let second = said_in(&client, &mut notes, "csv-export", asks).await;
    let saved = last_results(&d);
    assert_eq!(saved, ["Saved as memory 2, for every project."]);

    let ask = "@developer why do the database tests fail?";
    let its = format!("Memory 1 (saved by you in run #{first}, from csv-export):");
    let general = format!("Memory 2 (saved by you in run #{second}, for every project):");
    said_in(&client, &mut notes, "csv-export", ask).await;
    let given = recalled(&d).expect("both");
    assert!(given.contains(&its) && given.contains(&general), "{given}");

    said_in(&client, &mut notes, "web", ask).await;
    let given = recalled(&d).expect("the general one");
    assert!(given.contains(&general), "{given}");
    let request = d.fake.requests().pop().expect("a request");
    let all = serde_json::to_string(&request.messages).unwrap();
    for elsewhere in [
        "Memory 1",
        SEED,
        "semicolons",
        "The export is done",
        "remember this",
    ] {
        assert!(!all.contains(elsewhere), "{elsewhere}: {all}");
    }
}

/// Forge doesn't guess which project one from before was about: it says so,
/// wherever it fits, and is left out where it doesn't. Yours is general.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_memory_says_that_its_project_isnt_known() {
    let d = Daemon::start([
        save(SEED, &[]),
        FakeTurn::text("Saved."),
        FakeTurn::text("Seed it."),
        FakeTurn::text("Hello."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    project_of(&client, "web", &["developer"]).await;
    let first = said_in(&client, &mut notes, "all", "@developer remember this").await;
    create(&client, "developer", SAY).await.expect("yours");
    let before = |tx: &mut forge_store::Tx<'_>| {
        let sql = "UPDATE memories SET project = NULL WHERE id = 1";
        Ok(tx.conn().execute(sql, [])?)
    };
    d.store().write(1, before).await.expect("as it was");

    let older = format!("Memory 1 (saved by you in run #{first}, project not known):");
    let yours = "Memory 2 (written by the person, for every project):";
    let ask = "@developer why is the database empty?";
    said_in(&client, &mut notes, "web", ask).await;
    let given = recalled(&d).expect("both");
    assert!(given.contains(&older) && given.contains(yours), "{given}");
    said_in(&client, &mut notes, "web", "@developer hello there").await;
    let given = recalled(&d).expect("yours");
    assert!(
        !given.contains("Memory 1") && given.contains(yours),
        "{given}"
    );
}

const NIGHTLY: &str = "[trigger]\non = \"schedule\"\ncron = \"0 3 * * *\"\n\n[action]\n\
                       bot = \"developer\"\ninstruction = \"Look around.\"\n";

/// Only your own words make a memory general: not a card's, a routine's nor
/// what a run read from outside. Each is told to save it for its project.
#[tokio::test(flavor = "multi_thread")]
async fn a_memory_for_every_project_is_refused_unless_you_told_the_bot_so() {
    let tried = || [save_for_every_project(SAY), FakeTurn::text("Not saved.")];
    let mut turns = [tried(), tried()].concat();
    turns.extend([save(SEED, &[]), FakeTurn::text("Saved.")]);
    turns.push(find(&json!({ "number": 1 })));
    turns.extend(tried());
    let d = Daemon::start_with(turns, routines::with(MAC, &[("nightly", NIGHTLY)])).await;
    let (client, mut notes) = d.watcher().await;
    let refused = |why: &str| {
        let said = last_results(&d).pop().expect("a result");
        assert!(said.starts_with("Nothing was saved: "), "{said}");
        assert!(said.contains(why), "{why}: {said}");
        assert!(said.contains("Leave out `every_project`"), "{said}");
    };

    by_hand(&client, "nightly").await.expect("a run");
    ended(&mut notes, 1).await;
    refused("a routine started this run");

    let new = json!({ "title": "Export", "assignee": { "bot": "developer" } });
    let card: CardInfo = client.call(method::CARD_CREATE, new).await.unwrap();
    let ready = json!({ "number": card.number, "version": card.version, "column": "ready" });
    let _: CardInfo = client.call(method::CARD_MOVE, ready).await.unwrap();
    ended(&mut notes, 2).await;
    refused("this run works on a card");
    assert_eq!(list(&client, "developer").await.count, 0);

    // The run reads a marked memory, so it read from outside.
    said_in(&client, &mut notes, MAIN, "@developer remember this").await;
    let mark = |tx: &mut forge_store::Tx<'_>| {
        Ok(tx.conn().execute("UPDATE memories SET tainted = 1", [])?)
    };
    d.store().write(1, mark).await.expect("marked");
    let ask = "@developer the database tests, in every project";
    let marked = said_in(&client, &mut notes, MAIN, ask).await;
    assert!(tainted(&d, marked).await);
    refused("this run read untrusted content");
    assert_eq!(list(&client, "developer").await.count, 1);
}
