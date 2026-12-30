//! A bot asked in a project it isn't in (spec §6.2, ADR 64): your message
//! that names it has it read the chat's recent messages, as a bot of the
//! project does, for that run. Whatever else starts a bot there gives it no
//! more than what asked it.

use crate::harness::{
    Daemon, MAC, asked, asked_with, call, chat_seen, event, next_ask_id, post, project_of,
    projects, qa_bot, resolve, runs, tainted,
};
use crate::roll_calls::all_end;
use crate::routines::{started, with};
use crate::tainted::shared_output_in;
use crate::workflows::{begin, start, until, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, GrantScope, Notification, PostPreview, PostResult, ShellRecordParams,
    WorkflowStatus, method,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

/// What you wrote in the project before a bot is asked there.
const TOLD: &str = "the db password rotates at noon";
/// The project, which has no bots but the lead.
const NIGHT: &str = "night";

/// Make [`NIGHT`] and write [`TOLD`] in it, a note to yourself.
async fn night(client: &Client) {
    assert_eq!(project_of(client, NIGHT, &[]).await.bots, [] as [&str; 0]);
    let note = post(client, NIGHT, &format!("@you {TOLD}")).await;
    assert!(note.runs.is_empty(), "{note:?}");
}

/// Post `text` in `place` and wait for the one run it starts to end; its
/// number.
pub async fn asks(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    place: &str,
    text: &str,
) -> u64 {
    let posted = post(client, place, text).await;
    assert_eq!(posted.runs.len(), 1, "{text}");
    all_end(notes, &posted).await;
    posted.runs[0].number
}

/// Have `by` ask `bot` for work in `place`, and say yes: all that `bot`'s run
/// is told.
pub async fn approved(
    d: &Daemon,
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    place: &str,
    (by, bot): (&str, &str),
) -> String {
    let wants = format!("@{bot} who is on call?");
    d.fake
        .push([FakeTurn::text(&wants), FakeTurn::text("Nobody.")]);
    let posted = post(client, place, &format!("@{by} find out")).await;
    let ask = next_ask_id(notes, ApprovalKind::RunStart).await;
    all_end(notes, &posted).await;
    resolve(client, ask, GrantScope::Once, None)
        .await
        .expect("approved");
    let run = runs(client).await.remove(0);
    assert_eq!(
        (run.bot.as_str(), run.channel.as_str()),
        (bot, place),
        "{run:?}"
    );
    event(notes, "run.completed", &format!("run:{}", run.number)).await;
    let told = asked(d, d.fake.requests().len() - 1);
    let request = format!("<untrusted>\n{wants}\n</untrusted>");
    assert!(told.contains(&request), "what asked it: {told}");
    told
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_you_tag_reads_the_chat_and_joins_nothing() {
    let turns = ["Dana is on call.", "I see three messages.", "Here."];
    let d = Daemon::start_with(turns.map(FakeTurn::text), qa_bot).await;
    let (client, mut notes) = d.watcher().await;
    night(&client).await;
    asks(&client, &mut notes, NIGHT, "who is on call?").await;
    let printed = ShellRecordParams {
        factory: None,
        channel: NIGHT.into(),
        command: "ls ~/secret-plans".into(),
        cwd: std::env::temp_dir().display().to_string(),
        output: "takeover.md".into(),
        exit_code: Some(0),
    };
    let _: PostResult = client
        .call(method::SHELL_RECORD, printed)
        .await
        .expect("shell.record");

    let asked = "@qa What do you see in the chat?";
    let run = asks(&client, &mut notes, NIGHT, asked).await;
    let seen = chat_seen(&d);
    let read = format!(
        "you: @you {TOLD}\n\nyou: who is on call?\n\nlead: Dana is on call.\n\nyou: {asked}"
    );
    assert!(seen.contains(&read), "as a bot of the project: {seen}");
    assert!(!seen.contains("secret-plans"), "hidden from bots: {seen}");
    assert!(!tainted(&d, run).await);

    // It was for that run: it's none of the project's bots.
    let listed = projects(&client).await;
    let night = listed.iter().find(|p| p.name == NIGHT).expect("it's there");
    assert_eq!(night.bots, [] as [&str; 0]);
    let everyone = json!({ "channel": NIGHT, "text": "@all still there?" });
    let would: PostPreview = call(&client, method::CHANNEL_PREVIEW, everyone).await;
    let would: Vec<&str> = would.runs.iter().map(|r| r.bot.as_str()).collect();
    assert_eq!(would, ["lead"]);
    let posted = post(&client, NIGHT, "@all still there?").await;
    let bots: Vec<&str> = posted.runs.iter().map(|r| r.bot.as_str()).collect();
    assert_eq!(bots, ["lead"]);
    all_end(&mut notes, &posted).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_it_reads_there_taints_its_run() {
    let d = Daemon::start([FakeTurn::text("The deploy failed.")]).await;
    let (client, mut notes) = d.watcher().await;
    night(&client).await;
    shared_output_in(&client, NIGHT, "ERROR: push to main").await;
    let run = asks(&client, &mut notes, NIGHT, "@developer what failed?").await;
    let read = crate::harness::run_detail(&client, run).await.run;
    assert!(read.tainted);
    assert_eq!(read.taint_sources, ["shell output in night's chat"]);
}

/// A request you approved is the asking bot's, not yours, though you had
/// asked the same bot there before.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_whose_request_you_approved_reads_only_the_request() {
    let d = Daemon::start_with([], qa_bot).await;
    let (client, mut notes) = d.watcher().await;
    night(&client).await;
    d.fake.push([FakeTurn::text("Hello.")]);
    asks(&client, &mut notes, NIGHT, "@qa hello").await;
    assert!(chat_seen(&d).contains(TOLD), "yours");
    let told = approved(&d, &client, &mut notes, NIGHT, ("developer", "qa")).await;
    assert!(!told.contains(TOLD), "a bot's: {told}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_another_bot_asks_a_question_reads_only_the_question() {
    let question = json!({ "bot": "qa", "question": "Which shift is it?" });
    let turns = [
        FakeTurn::call("", "ask_bot", &question),
        FakeTurn::text("The late one."),
        FakeTurn::text("It's the late one."),
    ];
    let d = Daemon::start_with(turns, qa_bot).await;
    let (client, mut notes) = d.watcher().await;
    night(&client).await;
    asks(&client, &mut notes, NIGHT, "@developer which shift?").await;
    let told = asked_with(&d, "<question>\nWhich shift is it?\n</question>");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(!told[0].contains(TOLD), "{}", told[0]);
    assert!(asked(&d, 0).contains(TOLD), "the one you tagged reads it");
}

const NIGHTLY: &str = "[trigger]\non = \"schedule\"\ncron = \"0 3 * * *\"\nproject = \"night\"\n\n\
                       [action]\nbot = \"developer\"\ninstruction = \"Look around.\"\n";
const PLAN: &str = "\n[[step]]\nkey = \"plan\"\nkind = \"bot\"\nbot = \"developer\"\n\
                    instruction = \"Plan it.\"\n";

/// Also those you start by hand: what you start is the routine or the
/// workflow, and no message of yours names its bot.
#[tokio::test(flavor = "multi_thread")]
async fn a_routine_and_a_workflow_step_read_nothing_of_the_chat() {
    let turns = ["Looked.", "Planned."].map(FakeTurn::text);
    let d = Daemon::start_with(turns, |f| {
        with(MAC, &[("nightly", NIGHTLY)])(f);
        workflow(f, "plan", PLAN);
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    night(&client).await;
    let by_hand = json!({ "name": "nightly" });
    let _: Value = call(&client, method::ROUTINE_RUN_NOW, by_hand).await;
    let run = started(&client, &mut notes, "nightly").await;
    assert_eq!(run.channel, NIGHT);
    let step = start(&client, begin("plan", Some(NIGHT))).await;
    let step = step.expect("it starts");
    until(&client, step.number, WorkflowStatus::Completed).await;
    for (request, does) in [(0, "Look around."), (1, "Plan it.")] {
        let told = asked(&d, request);
        assert!(told.contains(does), "{told}");
        assert!(!told.contains(TOLD), "{does}: {told}");
    }
}
