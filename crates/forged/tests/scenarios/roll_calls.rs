//! Roll calls (spec §6.2): your `@all` in a chat has each of its bots
//! read the message, and only a bot with something to say writes. A roll
//! call only reads, asks you for nothing, and says one thing or nothing.

use crate::harness::{
    Daemon, MAC, WAIT, all_approvals, all_results, asked_with, bot_toml, call, command,
    developer_leads, eventually, file_permissions, history, incidents, may_write, next_event, post,
    runs, writes,
};
use crate::roll_call_ends::held;
use crate::routines;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    BotInfo, BotStatus, FactoryParams, MessageInfo, Notification, PostPreview, PostResult,
    RunStatus, method, notify,
};
use serde_json::json;
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

const ASKED: &str = "@all how is it going?";
/// How a bot says that it has nothing to say.
pub const SILENT: &str = "[nothing to add]";

/// A bot in the factory with nothing but a name, which is its id.
pub fn bot(factory: &Path, id: &str) {
    let toml = format!("[bot]\nid = \"{id}\"\nname = \"{id}\"\n");
    forge_testkit::write(factory, &format!("bots/{id}/bot.toml"), &toml);
    forge_testkit::write(factory, &format!("bots/{id}/system.md"), "Do your part.");
}

/// Wait until every run `posted` started has ended.
pub async fn all_end(notes: &mut UnboundedReceiver<Notification>, posted: &PostResult) {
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

/// What was written in the lead's chat after your message, as `author:
/// text`, sorted: bots that run at once write in any order.
pub async fn said(client: &Client) -> Vec<String> {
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

/// It says one thing, its last: nothing of it is streamed, and what it
/// says beside a call is posted nowhere.
#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_posts_its_last_reply_and_streams_nothing() {
    let d = Daemon::start_with([], |f| {
        developer_leads(f);
        file_permissions(f, "developer", "read = \"always\"");
    })
    .await;
    let _project = d.new_project(&[("notes.md", "Ship on friday.")]).await;
    let read = json!({ "path": "notes.md" });
    d.fake.push([
        FakeTurn::call("Let me look.", "read_file", &read),
        FakeTurn::call("Once more.", "read_file", &read),
        FakeTurn::text("It ships on friday."),
    ]);
    let (client, mut notes) = d.streams().await;
    incidents(&client).await;
    let posted = post(&client, "incidents", ASKED).await;
    let ended = format!("run:{}", posted.runs[0].number);
    let mut seen = 0;
    loop {
        let note = tokio::time::timeout(WAIT, notes.recv()).await;
        let note = note.expect("it ends").expect("a notification");
        assert_ne!(note.method, notify::RUN_DELTA, "{}", note.params);
        seen += 1;
        if note.params["kind"] == "run.completed" && note.params["subject"] == ended.as_str() {
            break;
        }
    }
    assert!(seen > 1, "its events are told");
    let written = history(&client, "incidents").await;
    let texts: Vec<&str> = written.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, [ASKED, "It ships on friday."]);
    assert_eq!(written[1].reply, Some(0));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_silent_answer_is_never_posted_however_its_written() {
    const QUIET: &str = "Nobody had anything to add.";
    for (reply, posted) in [
        (SILENT, QUIET),
        ("  [nothing to add]. ", QUIET),
        ("**[nothing to add]**", QUIET),
        ("**[Nothing to add].**", QUIET),
        ("", QUIET),
        ("The test fails. [nothing to add]", "The test fails."),
        ("[nothing to add]\n\nThe test fails.", "The test fails."),
    ] {
        let d = Daemon::start_with([FakeTurn::text(reply)], developer_leads).await;
        let (client, mut notes) = d.watcher().await;
        incidents(&client).await;
        let called = post(&client, "incidents", ASKED).await;
        all_end(&mut notes, &called).await;
        let written = history(&client, "incidents").await;
        let texts: Vec<&str> = written.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, [ASKED, posted], "{reply:?}");
        let run = &runs(&client).await[0];
        assert_eq!(run.status, RunStatus::Completed, "{reply:?}");
    }
}

/// A bot the message also names by itself does what it's asked: its run
/// is an ordinary one, and it isn't in the roll call.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_named_beside_all_gets_its_ordinary_run_and_no_roll_call() {
    let d = Daemon::start_with([], |f| {
        bot(f, "qa");
        may_write(f);
    })
    .await;
    let project = d.new_project(&[]).await;
    let text = "@all @developer fix the build";
    d.fake.push_for(
        "Developer",
        [writes("fix.txt", "fixed"), FakeTurn::text("Fixed.")],
    );
    for name in ["Lead", "qa"] {
        d.fake.push_for(name, [FakeTurn::text(SILENT)]);
    }
    let (client, mut notes) = d.watcher().await;
    let params = json!({ "channel": "all", "text": text });
    let preview: PostPreview = call(&client, method::CHANNEL_PREVIEW, params).await;
    let would: Vec<&str> = preview.runs.iter().map(|r| r.bot.as_str()).collect();
    assert_eq!(would, ["developer", "lead", "qa"], "each once");

    let posted = post(&client, "all", text).await;
    let modes: Vec<(&str, &str, &str)> = posted
        .runs
        .iter()
        .map(|r| (r.bot.as_str(), r.mode.as_str(), r.authorization.as_str()))
        .collect();
    assert_eq!(
        modes,
        [
            ("developer", "interactive", "you_confirmed"),
            ("lead", "roll_call", "you_confirmed"),
            ("qa", "roll_call", "you_confirmed"),
        ]
    );
    all_end(&mut notes, &posted).await;
    let fixed = std::fs::read_to_string(project.path().join("fix.txt"));
    assert_eq!(fixed.expect("written"), "fixed");
    assert_eq!(
        said(&client).await,
        ["developer: Fixed.", "forge: Nobody had anything to add."]
    );
}

/// What a bot shows is its own work, begun before you asked everyone; one
/// that only reads shows none.
#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_gives_a_bot_no_status_and_hides_none() {
    let mut d = Daemon::start([]).await;
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "unsaved".into())];
    d.restart().await;
    let client = d.client().await;
    let own = post(&client, "all", "@developer fix the build").await;
    held(&d, &own).await;
    let shown = async || -> Vec<(String, BotStatus, Option<u64>)> {
        let factory = FactoryParams { factory: None };
        let bots: Vec<BotInfo> = client
            .call(method::BOT_LIST, factory)
            .await
            .expect("bot.list");
        let each = bots.into_iter().map(|b| (b.id, b.status, b.run));
        each.collect()
    };
    let before = shown().await;
    let work = Some(own.runs[0].number);
    assert_eq!(
        before,
        [
            ("developer".to_string(), BotStatus::Running, work),
            ("lead".to_string(), BotStatus::Idle, None),
        ]
    );

    let called = post(&client, "all", ASKED).await;
    assert_eq!(called.runs.len(), 2);
    held(&d, &called).await;
    assert_eq!(shown().await, before, "both read now too");
}

/// With one run at a time the second starts after the first wrote.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_never_reads_what_the_others_answered() {
    let d = Daemon::start_with([], |f| {
        let toml = format!(
            "{}\n[budgets]\nmax_concurrent_runs = 1\n",
            forge_testkit::FORGE_TOML
        );
        forge_testkit::write(f, "forge.toml", &toml);
    })
    .await;
    d.fake
        .push(["Export is on main.", "Export is on main."].map(FakeTurn::text));
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", ASKED).await;
    all_end(&mut notes, &posted).await;
    assert_eq!(said(&client).await.len(), 2);
    assert_eq!(d.fake.requests().len(), 2);
    assert!(asked_with(&d, ASKED).len() == 2, "both read what you asked");
    assert_eq!(asked_with(&d, "Export is on main.").len(), 0);
}

/// A routine on a bot's end starts from its ordinary run only.
#[tokio::test(flavor = "multi_thread")]
async fn the_end_of_a_roll_call_starts_no_routine() {
    let after = "[trigger]\non = \"run_finished\"\nbot = \"developer\"\n\n[action]\n\
                 bot = \"lead\"\ninstruction = \"Go on.\"\n";
    let d = Daemon::start_with(
        std::iter::repeat_with(|| FakeTurn::text("Done.")).take(4),
        |f| {
            routines::with(MAC, &[("after", after)])(f);
            developer_leads(f);
        },
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    routines::looked(&d).await;
    incidents(&client).await;
    let posted = post(&client, "incidents", ASKED).await;
    all_end(&mut notes, &posted).await;
    // Looked at in order: once the ordinary run's end started one, the roll
    // call's was passed over.
    post(&client, "all", "@developer hi").await;
    let by_routine = async || {
        let all = runs(&client).await;
        let some: Vec<u64> = all
            .iter()
            .filter(|r| r.routine.is_some())
            .map(|r| r.number)
            .collect();
        (!some.is_empty()).then_some(some)
    };
    let started = eventually("the routine starts", by_routine).await;
    assert_eq!(started, [3]);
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
