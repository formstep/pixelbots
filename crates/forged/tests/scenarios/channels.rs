//! Channels (spec §6.1, §6.2): a bot reads only the channels it's in, and
//! a channel you make with `/new-channel` is written to `channels.toml`.

use crate::harness::{Daemon, chat_seen, event, post};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::Notification;
use tokio::sync::mpsc::UnboundedReceiver;

/// Post `text` in `channel` and wait for the one run it starts to end.
async fn asked(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    channel: &str,
    text: &str,
) {
    let posted = post(client, channel, text).await;
    assert_eq!(posted.runs.len(), 1, "{text}");
    let number = posted.runs[0].number;
    event(notes, "run.completed", &format!("run:{number}")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_reads_only_the_channels_it_is_in() {
    let turns = ["On it.", "Ask the developer.", "Noted.", "Sure.", "Done."];
    let d = Daemon::start(turns.map(FakeTurn::text)).await;
    let (client, mut notes) = d.watcher().await;

    // #incidents is the developer's alone: without a mention, it answers.
    let incidents = "incidents";
    asked(
        &client,
        &mut notes,
        incidents,
        "the db password rotates at noon",
    )
    .await;
    // The product owner isn't in it: asked there, it reads what asked it.
    asked(
        &client,
        &mut notes,
        incidents,
        "@product-owner who is on call?",
    )
    .await;
    let seen = chat_seen(&d);
    assert!(
        seen.contains("you: @product-owner who is on call?"),
        "{seen}"
    );
    assert!(
        !seen.contains("password"),
        "a stranger read #incidents:\n{seen}"
    );
    assert!(!seen.contains("On it."), "{seen}");
    // The developer is in it, so it reads the channel, the answer too.
    asked(&client, &mut notes, incidents, "@developer anything new?").await;
    let seen = chat_seen(&d);
    assert!(seen.contains("the db password rotates at noon"), "{seen}");
    assert!(seen.contains("product-owner: Ask the developer."), "{seen}");

    // A bot's chat is its bot's alone.
    asked(&client, &mut notes, "@developer", "my plan: ship friday").await;
    asked(
        &client,
        &mut notes,
        "@developer",
        "@product-owner any thoughts?",
    )
    .await;
    let seen = chat_seen(&d);
    assert!(seen.contains("any thoughts?"), "{seen}");
    assert!(
        !seen.contains("ship friday"),
        "a stranger read a bot's chat:\n{seen}"
    );
}
