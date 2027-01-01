//! The lead's place (spec §14.1): its answer to a message of yours waits for
//! no other bot's run, nor does the answer to a question it asks for it.
//! Every other run waits for one of the factory's places and the Mac's.
//!
//! Each session stops before its first word until its test lets it go on, so
//! a run that has begun holds its place for as long as the test needs.

use crate::harness::{
    Daemon, MAC, MAIN, approvals, call, command, event, eventually, history, next_ask, post,
    qa_bot, resolve, run_detail, runs,
};
use crate::routines::project;
use crate::workflows::{TWO, begin, start, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    CardInfo, GrantScope, Notification, PostResult, RunStatus, RunSummary, Standing, method,
};
use serde_json::{Value, json};
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

/// Runs of developer that a test needs: none ends unless it lets it.
const BUSY: &str = "@developer look";

/// A factory with a third bot, qa, that runs `limit` runs at once, and has a
/// workflow and a routine whose bot is the lead.
fn with_limit(limit: usize) -> impl FnOnce(&Path) {
    move |f| {
        qa_bot(f);
        let toml = format!(
            "{}\n[budgets]\nmax_concurrent_runs = {limit}\n\n[routines]\nhost = \"{MAC}\"\n",
            forge_testkit::FORGE_TOML
        );
        forge_testkit::write(f, "forge.toml", &toml);
        let nightly = "[routine]\nname = \"nightly\"\n\n[trigger]\non = \"schedule\"\n\
                       cron = \"0 2 * * *\"\n\n[action]\nbot = \"lead\"\n\
                       instruction = \"Sum up.\"\n";
        forge_testkit::write(f, "routines/nightly.toml", nightly);
        workflow(f, "two", TWO);
    }
}

/// A daemon whose sessions wait to be let go, in a factory [`with_limit`].
async fn holding(limit: usize) -> Daemon {
    let mut d = Daemon::start_with([], with_limit(limit)).await;
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "unsaved".into())];
    d.restart().await;
    d
}

/// The one run `posted` started.
fn only(posted: PostResult) -> RunSummary {
    let [run] = <[RunSummary; 1]>::try_from(posted.runs).expect("one run");
    run
}

/// Wait until `run` has begun, and so has its place.
async fn begun(d: &Daemon, run: &RunSummary) {
    let held = d.session_dir(&run.id).join("fake-claude.held");
    let what = format!("{}'s #{} ({}) begins", run.bot, run.number, run.mode);
    eventually(&what, async || held.exists().then_some(())).await;
}

/// Let `run` go on once it has begun.
async fn go(d: &Daemon, run: &RunSummary) {
    begun(d, run).await;
    std::fs::write(d.session_dir(&run.id).join("fake-claude.go"), "").expect("let it go");
}

async fn ends(notes: &mut UnboundedReceiver<Notification>, run: &RunSummary) {
    event(notes, "run.completed", &format!("run:{}", run.number)).await;
}

/// Have `count` runs of developer begin.
async fn busy(d: &Daemon, client: &Client, count: usize) -> Vec<RunSummary> {
    let mut all = Vec::new();
    for _ in 0..count {
        let run = only(post(client, "all", BUSY).await);
        begun(d, &run).await;
        all.push(run);
    }
    all
}

/// Your message that names nobody is answered, whatever else runs.
async fn answered(d: &Daemon, client: &Client, notes: &mut UnboundedReceiver<Notification>) {
    d.fake.push_for("Lead", [FakeTurn::text("All well.")]);
    let run = only(post(client, "all", "how's it going?").await);
    assert_eq!(run.bot, "lead");
    go(d, &run).await;
    ends(notes, &run).await;
    let said = history(client, "all").await;
    let last = said.iter().rfind(|m| m.author == "lead");
    assert_eq!(last.expect("an answer").text, "All well.");
}

async fn status(client: &Client, run: &RunSummary) -> RunStatus {
    run_detail(client, run.number).await.run.status
}

/// The newest run of `bot` in `mode` with `authorization`, once there's one.
async fn new_run(client: &Client, bot: &str, mode: &str, authorization: &str) -> RunSummary {
    eventually(&format!("a run of {bot} ({mode})"), async || {
        let wanted = |run: &RunSummary| {
            (run.bot.as_str(), run.mode.as_str()) == (bot, mode)
                && run.authorization == authorization
        };
        runs(client).await.into_iter().find(wanted)
    })
    .await
}

/// With each of the factory's places taken, and with each of the Mac's.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_answers_you_while_every_place_is_taken() {
    for (limit, taken) in [(2, 2), (10, 6)] {
        let d = holding(limit).await;
        let (client, mut notes) = d.watcher().await;
        busy(&d, &client, taken).await;
        let waits = only(post(&client, "all", BUSY).await);
        answered(&d, &client, &mut notes).await;
        assert_eq!(
            status(&client, &waits).await,
            RunStatus::Queued,
            "none of {taken} was free"
        );
    }
}

/// One place, not one more: also while the factory has others free.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_message_to_the_lead_waits_for_the_first() {
    let d = holding(3).await;
    let (client, mut notes) = d.watcher().await;
    let first = only(post(&client, "all", "how's it going?").await);
    begun(&d, &first).await;
    let second = only(post(&client, "@lead", "and the export?").await);
    // Asked after it, and there's room for it.
    busy(&d, &client, 1).await;
    assert_eq!(status(&client, &second).await, RunStatus::Queued);

    go(&d, &first).await;
    ends(&mut notes, &first).await;
    go(&d, &second).await;
    ends(&mut notes, &second).await;
}

/// While it waits for you the next has the place, and it waits for that one
/// to go on.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_gives_its_place_back_while_it_waits_for_you() {
    let d = holding(1).await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    busy(&d, &client, 1).await;
    d.fake.push_for("Lead", [command("ls")]);
    let first = only(post(&client, "all", "what's in the folder?").await);
    go(&d, &first).await;
    let asked = next_ask(&mut notes).await;
    let second = only(post(&client, "all", "how's it going?").await);
    begun(&d, &second).await;

    let once = resolve(&client, asked, GrantScope::Once, None).await;
    once.expect("answered");
    d.fake
        .push_for("Lead", ["All well.", "Nothing."].map(FakeTurn::text));
    go(&d, &second).await;
    ends(&mut notes, &second).await;
    ends(&mut notes, &first).await;
}

/// With your answer given, a run waits for nobody but the one that has its
/// place: it's queued, as before it began, and that time is none of its own.
/// A forged that stops meanwhile goes on with it.
#[tokio::test(flavor = "multi_thread")]
async fn an_answered_run_is_queued_until_its_turn_and_that_time_doesnt_count() {
    for restarts in [false, true] {
        let mut d = holding(1).await;
        let _project = d.new_project(&[]).await;
        let (client, mut notes) = d.watcher().await;
        d.fake.push([command("ls")]);
        let began = std::time::Instant::now();
        let first = only(post(&client, "all", BUSY).await);
        go(&d, &first).await;
        let asked = next_ask(&mut notes).await;
        assert_eq!(status(&client, &first).await, RunStatus::Waiting);
        let second = busy(&d, &client, 1).await.remove(0);

        let once = resolve(&client, asked, GrantScope::Once, None).await;
        once.expect("answered");
        let queued = async || {
            let run = run_detail(&client, first.number).await.run;
            (run.standing == Standing::Queued).then_some(run)
        };
        let queued = eventually("it waits for its turn", queued).await;
        assert_eq!(
            (queued.status, queued.wait_reason),
            (RunStatus::Queued, None)
        );
        let since = std::time::Instant::now();
        d.fake.push(["Listed.", "Nothing."].map(FakeTurn::text));
        let client = if restarts {
            d.restart().await;
            d.client().await
        } else {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            client
        };
        let waited = since.elapsed();
        if restarts {
            tokio::join!(go(&d, &second), go(&d, &first));
        } else {
            go(&d, &second).await;
        }
        for run in [&second, &first] {
            eventually("it's done", async || {
                (status(&client, run).await == RunStatus::Completed).then_some(())
            })
            .await;
        }
        let all = began.elapsed();
        let id = first.id.clone();
        let run = d
            .store()
            .read(move |c| forge_store::runs::get(c, &id))
            .await;
        let ran = run.expect("read").expect("the run").running_ms;
        let ran = std::time::Duration::from_millis(ran.try_into().expect("a time"));
        // Two clocks, and a forged that's back may go on with it before its
        // client is there to end the wait.
        let slack = std::time::Duration::from_millis(20);
        assert!(
            ran + waited <= all + slack,
            "{ran:?} of {all:?}, {waited:?} of it queued"
        );
    }
}

/// Its question is answered in its place, and so is the one that leads to.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_the_lead_asks_answers_while_every_place_is_taken() {
    let ask = |bot: &str| {
        let question = json!({ "bot": bot, "question": "How is the export going?" });
        FakeTurn::call("", "ask_bot", &question)
    };
    let d = holding(1).await;
    let (client, mut notes) = d.watcher().await;
    busy(&d, &client, 1).await;
    d.fake
        .push_for("Lead", [ask("qa"), FakeTurn::text("It's on main.")]);
    d.fake
        .push_for("QA", [ask("developer"), FakeTurn::text("On main.")]);
    d.fake.push_for("Developer", [FakeTurn::text("Merged.")]);

    let lead = only(post(&client, "all", "how's the export?").await);
    go(&d, &lead).await;
    for bot in ["qa", "developer"] {
        let asked = new_run(&client, bot, "question", "question").await;
        go(&d, &asked).await;
    }
    ends(&mut notes, &lead).await;
    let said = history(&client, "all").await;
    assert_eq!(said.last().expect("an answer").text, "It's on main.");
}

/// Each other way a run comes to be waits in the ordinary line while the
/// lead's place is free, also where the bot is the lead.
#[tokio::test(flavor = "multi_thread")]
async fn no_other_run_takes_the_leads_place() {
    let d = holding(1).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    // A bot asks for the lead, which waits for your yes.
    d.fake
        .push_for("Developer", [FakeTurn::text("@lead, please plan it.")]);
    let asks = only(post(&client, "all", BUSY).await);
    go(&d, &asks).await;
    ends(&mut notes, &asks).await;
    let wanted = approvals(&client).await.pop().expect("its ask");
    let mut cards = Vec::new();
    for title in ["Export", "Import"] {
        let new = json!({ "title": title, "assignee": { "bot": "lead" } });
        let card: CardInfo = call(&client, method::CARD_CREATE, new).await;
        cards.push(card);
    }
    busy(&d, &client, 1).await;
    let mut waits = async |bot: &str, mode: &str, authorization: &str| {
        let run = new_run(&client, bot, mode, authorization).await;
        // Were it in the lead's place, this would never be answered.
        answered(&d, &client, &mut notes).await;
        assert_eq!(status(&client, &run).await, RunStatus::Queued, "{run:?}");
        // Out of the way of the next one like it.
        let cancel = json!({ "run": run.number });
        let _: RunSummary = call(&client, method::RUN_CANCEL, cancel).await;
    };

    // The lead's run of a card, by your message and from the board.
    let take = format!("@lead take #{}", cards[0].number);
    let posted = only(post(&client, "all", &take).await);
    assert_eq!(posted.card, Some(cards[0].number));
    waits("lead", "interactive", "you_confirmed").await;
    let ready = json!({ "number": cards[1].number, "version": cards[1].version,
        "column": "ready" });
    let _: CardInfo = call(&client, method::CARD_MOVE, ready).await;
    waits("lead", "interactive", "you_confirmed").await;

    post(&client, "all", "@all how is it going?").await;
    waits("lead", "roll_call", "you_confirmed").await;

    let nightly = json!({ "name": "nightly" });
    let _: Value = call(&client, method::ROUTINE_RUN_NOW, nightly).await;
    waits("lead", "automated", "standing_policy").await;

    let step = start(&client, begin("two", Some(MAIN))).await;
    step.expect("it starts");
    waits("lead", "workflow_step", "workflow").await;

    let yes = resolve(&client, wanted.id, GrantScope::Once, None).await;
    yes.expect("approved");
    waits("lead", "interactive", "you_approved").await;

    post(&client, "all", "@qa look").await;
    waits("qa", "interactive", "you_confirmed").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_waited_goes_on_in_the_leads_place_after_a_restart() {
    let mut d = holding(1).await;
    let client = d.client().await;
    let developer = busy(&d, &client, 1).await.remove(0);
    let first = only(post(&client, "all", "how's it going?").await);
    begun(&d, &first).await;
    let second = only(post(&client, "all", "and the export?").await);
    drop(client);

    d.restart().await;
    let client = d.client().await;
    let at_it = async || (status(&client, &developer).await == RunStatus::Running).then_some(());
    eventually("developer has the ordinary place again", at_it).await;
    // One after the other, whichever forged takes up first.
    tokio::join!(go(&d, &first), go(&d, &second));
    for run in [&first, &second] {
        eventually("it's answered", async || {
            (status(&client, run).await == RunStatus::Completed).then_some(())
        })
        .await;
    }
    // Its place wasn't free meanwhile.
    assert_eq!(status(&client, &developer).await, RunStatus::Running);
}
