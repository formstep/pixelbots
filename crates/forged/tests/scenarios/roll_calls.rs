//! Roll calls (spec §6.2): your `@all` in a channel has each of its bots
//! read the message, and only a bot with something to say writes. A roll
//! call only reads, asks you for nothing, and says one thing or nothing.

use crate::harness::{
    Daemon, all_approvals, all_results, bot_toml, command, file_permissions, history, next_event,
    post, runs,
};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{MessageInfo, Notification, PostResult};
use serde_json::json;
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

const ASKED: &str = "@all how is it going?";
/// How a bot says that it has nothing to say.
const SILENT: &str = "[nothing to add]";

/// A bot in the factory with nothing but a name, which is its id.
fn bot(factory: &Path, id: &str) {
    let toml = format!("[bot]\nid = \"{id}\"\nname = \"{id}\"\n");
    forge_testkit::write(factory, &format!("bots/{id}/bot.toml"), &toml);
    forge_testkit::write(factory, &format!("bots/{id}/system.md"), "Do your part.");
}

/// Wait until every run `posted` started has ended.
async fn all_end(notes: &mut UnboundedReceiver<Notification>, posted: &PostResult) {
    let mut open: Vec<String> = posted
        .runs
        .iter()
        .map(|run| format!("run:{}", run.number))
        .collect();
    while !open.is_empty() {
        let ended = next_event(notes, &format!("end of {open:?}"), |e| {
            open.contains(&e.subject)
                && ["run.completed", "run.failed", "run.cancelled"].contains(&e.kind.as_str())
        })
        .await;
        open.retain(|run| *run != ended.subject);
    }
}

/// What was written in `#all` after your message, as `author: text`, sorted:
/// bots that run at once write in any order.
async fn said(client: &Client) -> Vec<String> {
    let line = |m: &MessageInfo| format!("{}: {}", m.author, m.text);
    let written = history(client, "all").await;
    let mut said: Vec<String> = written
        .iter()
        .filter(|m| m.author != "you")
        .map(line)
        .collect();
    said.sort();
    said
}

/// The morning this is about (card #94): each `@all` used to bring a run's
/// every line, its asks and its mentions.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_bot_with_something_to_say_writes_and_nothing_waits_for_you() {
    let d = Daemon::start_with([], |f| {
        for id in ["qa", "ops", "docs"] {
            bot(f, id);
        }
        file_permissions(f, "docs", "read = \"ask\"");
        bot_toml(f, "ops", "description = \"Keeps it running\"");
    })
    .await;
    let _project = d.new_project(&[("notes.md", "Ship on friday.")]).await;
    let news = "The export is on main; its test failed twice today.";
    d.fake.push_for("Developer", [FakeTurn::text(news)]);
    d.fake.push_for("Lead", [FakeTurn::text(SILENT)]);
    let mentions = "@developer broke the build. @you: roll it back?";
    d.fake.push_for("qa", [FakeTurn::text(mentions)]);
    d.fake
        .push_for("ops", [command("git log"), FakeTurn::text(SILENT)]);
    let read = json!({ "path": "notes.md" });
    d.fake.push_for(
        "docs",
        [
            FakeTurn::call("Let me look.", "read_file", &read),
            FakeTurn::text(SILENT),
        ],
    );

    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", ASKED).await;
    assert_eq!(posted.runs.len(), 5, "one for each bot");
    all_end(&mut notes, &posted).await;

    assert_eq!(
        said(&client).await,
        [format!("developer: {news}"), format!("qa: {mentions}")]
    );
    assert_eq!(all_approvals(&client).await, [], "nothing was ever asked");
    let ran = runs(&client).await;
    assert_eq!(ran.len(), 5, "its mentions started nothing: {ran:?}");
    assert!(ran.iter().all(|r| r.mode == "roll_call"), "{ran:?}");
    let refused = all_results(&d);
    assert_eq!(refused.len(), 2, "{refused:?}");
    for told in refused {
        assert!(told.contains("Answer with what you know"), "{told}");
        assert!(!told.contains("Ship on friday"), "{told}");
    }
}
