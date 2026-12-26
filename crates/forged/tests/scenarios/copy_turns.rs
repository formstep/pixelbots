//! One run at a time writes in a card's copy (spec §7.1), however each was
//! started: by the card's move, your message on it, your message that names
//! it and its bot, or a bot's request you approved. Another waits for its
//! turn, and a workflow run does too.

use crate::card_follows::go_on;
use crate::card_work::{FEATURE, WAYS, begin, export, ready, texts};
use crate::copies::{log, on_the_branch};
use crate::harness::{
    Daemon, asked_with, call, command, event, events, eventually, file_permissions, git, may_write,
    next_ask, next_ask_of, post, qa_bot, resolve, run_detail, runs, writes,
};
use crate::move_cards::for_developer;
use crate::routines::project;
use crate::workflows::{until, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, GrantScope, RunStatus, RunSummary, WorkflowStatus, method};
use serde_json::json;
use std::collections::BTreeSet;
use std::path::Path;

/// developer and qa, who write files unasked.
fn both_write(factory: &Path) {
    may_write(factory);
    qa_bot(factory);
    file_permissions(factory, "qa", "read = \"always\"\nwrite = \"always\"");
}

/// Wait until card #1 says that run `number` of `bot` waits for `by`, which
/// it does once.
async fn waits(client: &Client, (bot, number): (&str, u64), by: &str) {
    let line = format!(
        "{bot} waits as run #{number}: {by} works in this card's copy, and one run at a time does."
    );
    let said = eventually(&line, async || {
        let said = texts(client, "#1").await;
        let count = said.iter().filter(|text| **text == line).count();
        (count > 0).then_some(count)
    })
    .await;
    assert_eq!(said, 1, "{line}");
    let run = run_detail(client, number).await.run;
    assert_eq!(run.status, RunStatus::Queued, "{line}");
}

/// The log has each run end before the next begins.
async fn one_at_a_time(client: &Client) {
    let mut at_work = BTreeSet::new();
    for event in events(client).await {
        match event.kind.as_str() {
            "run.running" => {
                at_work.insert(event.subject);
                assert_eq!(at_work.len(), 1, "at once: {at_work:?}");
            }
            "run.completed" | "run.failed" | "run.cancelled" => {
                at_work.remove(&event.subject);
            }
            _ => {}
        }
    }
}

/// Two bots you name wait for the card's own run, and then for each other;
/// what each leaves is committed as its own.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_you_ask_waits_for_the_cards_run_however_it_started() {
    for way in WAYS {
        let d = Daemon::start_with([], both_write).await;
        d.fake.push_for(
            "Developer",
            [
                writes("src/csv.rs", "csv\n"),
                command("ls"),
                FakeTurn::text("Exported."),
            ],
        );
        let tests = [writes("src/tests.rs", "tests\n"), FakeTurn::text("Tested.")];
        d.fake.push_for("QA", tests);
        d.fake.push_for("Lead", [FakeTurn::text("It's fine.")]);
        let dir = project();
        d.link(dir.path()).await;
        let (client, mut notes) = d.watcher().await;
        begin(&client, way).await;
        let ask = next_ask(&mut notes).await;

        for (number, bot) in [(2, "qa"), (3, "lead")] {
            let posted = post(&client, "#1", &format!("@{bot} is it right?")).await;
            let run = &posted.runs[0];
            assert_eq!((run.number, run.card), (number, None), "{way:?}");
            waits(&client, (bot, number), "run #1").await;
        }
        go_on(&client, ask).await;
        eventually("all three end", async || {
            let all = runs(&client).await;
            let done = |run: &RunSummary| run.status == RunStatus::Completed;
            (all.len() == 3 && all.iter().all(done)).then_some(())
        })
        .await;
        one_at_a_time(&client).await;
        on_the_branch(dir.path(), 1, "src/tests.rs").await;
        let by = ["log", "--format=%an", "main..forge/card-1"];
        let by = git(dir.path(), &by);
        assert_eq!(by, "qa\ndeveloper", "{way:?}");
        assert_eq!(log(dir.path(), "main"), "change src/lib.rs");
    }
}

/// The run of a bot's request isn't the card's, so nothing of the card's
/// goes on: your message starts its bot's run, which waits all the same,
/// and reads what was found meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn the_cards_run_waits_for_one_that_a_bots_report_started() {
    let d = Daemon::start_with([], both_write).await;
    d.fake.push_for(
        "Developer",
        [
            FakeTurn::text("Exported. @qa check it"),
            FakeTurn::text("Fixed."),
        ],
    );
    let found = "The header is missing.";
    let checks = [command("ls"), FakeTurn::text(found)];
    d.fake.push_for("QA", checks);
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let request = next_ask_of(&client, &mut notes, ApprovalKind::RunStart).await;
    event(&mut notes, "run.completed", "run:1").await;
    let yes = resolve(&client, request.id, GrantScope::Once, None).await;
    yes.expect("approved");
    let ask = next_ask(&mut notes).await;
    assert_eq!(run_detail(&client, 2).await.run.card, None);

    let posted = post(&client, "#1", "@developer fix what it finds").await;
    assert_eq!((posted.runs[0].number, posted.runs[0].card), (3, Some(1)));
    waits(&client, ("developer", 3), "run #2").await;
    go_on(&client, ask).await;
    event(&mut notes, "run.completed", "run:3").await;
    one_at_a_time(&client).await;
    let folder = run_detail(&client, 2).await.workspace;
    assert!(folder.as_ref().is_some_and(|at| at.contains("card-1")));
    assert_eq!(run_detail(&client, 3).await.workspace, folder);
    let told = asked_with(&d, "bots said this on the card since").pop();
    let told = told.expect("it's told what was said");
    let since = told.split("bots said this on the card since").last();
    assert!(since.is_some_and(|since| since.contains(found)), "{told}");
}

/// A run that waits does so after a restart too, and the card has said it.
/// Cancelled, it leaves the copy to the one at work.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_waits_for_its_turn_still_does_after_a_restart() {
    let mut d = Daemon::start_with([], both_write).await;
    let works = [
        writes("src/csv.rs", "csv\n"),
        command("ls"),
        FakeTurn::text("Exported."),
    ];
    d.fake.push_for("Developer", works);
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let ask = next_ask(&mut notes).await;
    post(&client, "#1", "@qa is it right?").await;
    waits(&client, ("qa", 2), "run #1").await;
    drop((client, notes));
    d.restart().await;

    let (client, mut notes) = d.watcher().await;
    // One that has nothing to wait for goes on, so the look at it is over.
    d.fake.push_for("Lead", [FakeTurn::text("Hello.")]);
    post(&client, "all", "hello").await;
    event(&mut notes, "run.completed", "run:3").await;
    waits(&client, ("qa", 2), "run #1").await;
    let cancel = json!({ "run": 2 });
    let _: RunSummary = call(&client, method::RUN_CANCEL, cancel).await;
    event(&mut notes, "run.cancelled", "run:2").await;
    go_on(&client, ask).await;
    event(&mut notes, "run.completed", "run:1").await;
    on_the_branch(dir.path(), 1, "src/csv.rs").await;
}

/// A bot you ask waits for the workflow at work on the card, and the next
/// workflow run starts no step while that bot works there.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_run_and_a_bot_you_ask_wait_for_each_other() {
    let d = Daemon::start_with([], |f| {
        both_write(f);
        workflow(f, "feature", FEATURE);
    })
    .await;
    let ls = || command("ls");
    let builds = [
        ls(),
        FakeTurn::text("One."),
        FakeTurn::text("Imported."),
        FakeTurn::text("Two."),
    ];
    d.fake.push_for("Developer", builds);
    d.fake.push_for("QA", [ls(), FakeTurn::text("Right.")]);
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let builds = next_ask(&mut notes).await;
    post(&client, "#1", "@qa is it right?").await;
    waits(&client, ("qa", 2), "run #1").await;
    go_on(&client, builds).await;

    let looks = next_ask(&mut notes).await;
    until(&client, 1, WorkflowStatus::Completed).await;
    post(&client, "#1", "@developer use tabs").await;
    // Another card's goes through meanwhile, so this one was looked at too.
    let other = for_developer(&client, "Import CSV").await;
    ready(&client, &other).await;
    until(&client, 3, WorkflowStatus::Completed).await;
    let of_the_card = async || {
        let mut all = runs(&client).await;
        all.retain(|run| run.channel == "#1");
        all.len()
    };
    until(&client, 2, WorkflowStatus::Running).await;
    assert_eq!(of_the_card().await, 2, "its step waits for qa");
    go_on(&client, looks).await;
    until(&client, 2, WorkflowStatus::Completed).await;
    assert_eq!(of_the_card().await, 3);
}
