//! A bot knows its own other runs (spec §5.2): each run of it opens with
//! those going on in its project, so that it can say what it's working on.

use crate::asked_from_outside::asks;
use crate::harness::{
    Daemon, MAC, MAIN, asked_with, call, chat_seen, history, next_ask_id, post, project_of, qa_bot,
    tainted,
};
use crate::roll_calls::{SILENT, all_end};
use crate::routines::{started, with};
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, CardInfo, method};
use serde_json::{Value, json};

const OPENS: &str = "forge: You have other runs besides this one";
const NIGHTLY: &str = "[trigger]\non = \"schedule\"\ncron = \"0 3 * * *\"\n\n\
                       [action]\nbot = \"developer\"\ninstruction = \"Look around.\"\n";

/// Developer works on card #1 and waits for your answer there, while its
/// other runs come and go: one you ask in a chat, a roll call's, a
/// routine's, one that answers qa, and one in another project.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_at_work_on_a_card_says_so_when_its_asked_what_its_working_on() {
    let d = Daemon::start_with([], |f| {
        qa_bot(f);
        with(MAC, &[("nightly", NIGHTLY)])(f);
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let question = json!({ "about": "the format", "question": "Semicolons or commas?" });
    d.fake
        .push_for("Developer", [FakeTurn::call("", "ask_you", &question)]);
    let card = json!({ "title": "Findings go through the lead", "column": "ready",
        "assignee": { "bot": "developer" } });
    let _: CardInfo = call(&client, method::CARD_CREATE, card).await;
    next_ask_id(&mut notes, ApprovalKind::Question).await;
    assert!(asked_with(&d, OPENS).is_empty(), "it has no other run yet");

    let says = |text: &str| d.fake.push_for("Developer", [FakeTurn::text(text)]);
    let answer = "I'm on #1, which waits for your answer.";
    says(answer);
    let what = "@developer what are you working on right now?";
    let run = asks(&client, &mut notes, MAIN, what).await;
    let seen = chat_seen(&d);
    let line = "- run #1 on card #1 waits for the person's answer; it was asked just now\n";
    assert!(seen.contains(OPENS) && seen.contains(line), "{seen}");
    assert!(
        seen.contains("<untrusted>\ntitle of card #1: Findings go through the lead\n</untrusted>"),
        "{seen}"
    );
    assert!(seen.trim_end().ends_with(what), "yours is last: {seen}");
    assert!(!tainted(&d, run).await);
    let said = history(&client, MAIN).await;
    assert_eq!(said.last().map(|m| m.text.as_str()), Some(answer));

    // A roll call has it with the rest of its bot's work.
    for name in ["Lead", "Developer", "QA"] {
        d.fake.push_for(name, [FakeTurn::text(SILENT)]);
    }
    let posted = post(&client, "all", "@all how is it going?").await;
    all_end(&mut notes, &posted).await;
    let called = asked_with(&d, "What Forge knows of your work now:");
    let called = called.iter().find(|t| t.starts_with("You are Developer,"));
    let called = called.expect("developer's");
    assert!(called.contains(line) && !called.contains(OPENS), "{called}");

    says("Looked.");
    let _: Value = call(
        &client,
        method::ROUTINE_RUN_NOW,
        json!({ "name": "nightly" }),
    )
    .await;
    started(&client, &mut notes, "nightly").await;
    let ask = json!({ "bot": "developer", "question": "Which card is it?" });
    d.fake.push_for(
        "QA",
        [
            FakeTurn::call("", "ask_bot", &ask),
            FakeTurn::text("It's #1."),
        ],
    );
    says("It's #1.");
    asks(&client, &mut notes, MAIN, "@qa ask developer").await;
    for does in ["Look around.", "<question>\nWhich card is it?"] {
        let told = asked_with(&d, does);
        let told = told.iter().find(|t| t.starts_with("You are Developer,"));
        let told = told.expect(does);
        assert!(told.contains(OPENS) && told.contains(line), "{told}");
    }

    // Its card stays in its own project.
    project_of(&client, "night", &[]).await;
    says("Nothing here.");
    asks(&client, &mut notes, "night", what).await;
    let seen = chat_seen(&d);
    assert!(!seen.contains(OPENS), "{seen}");
    assert!(!seen.contains("Findings go through"), "{seen}");

    // And its runs are told to no other bot.
    for told in asked_with(&d, OPENS) {
        assert!(told.starts_with("You are Developer,"), "{told}");
    }
}
