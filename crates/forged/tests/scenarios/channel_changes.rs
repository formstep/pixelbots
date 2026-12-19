//! What a channel is for, and who is in it (spec §6.1): instructions set
//! when a channel is made or later reach the bots in it and nobody else,
//! bots join and leave, and every change is one line of `channels.toml`
//! or nothing.

use crate::harness::{Daemon, event, post, reload};
use forge::Client;
use forge_llm::{FakeTurn, Role};
use forge_proto::{
    ChannelChange, ChannelCreateParams, ChannelInfo, ChannelUpdateParams, FactoryParams,
    Notification, RpcError, code, method,
};
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

fn rpc(e: forge::ClientError) -> RpcError {
    match e {
        forge::ClientError::Rpc(rpc) => rpc,
        other => panic!("forged went away: {other}"),
    }
}

async fn update(
    client: &Client,
    name: &str,
    change: ChannelChange,
) -> Result<ChannelInfo, RpcError> {
    let params = ChannelUpdateParams {
        factory: None,
        name: name.into(),
        change,
    };
    client
        .call(method::CHANNEL_UPDATE, params)
        .await
        .map_err(rpc)
}

fn about(text: &str) -> ChannelChange {
    ChannelChange::Instructions { text: text.into() }
}

fn add(bots: &[&str]) -> ChannelChange {
    ChannelChange::AddBots {
        bots: bots.iter().map(ToString::to_string).collect(),
    }
}

fn remove(bots: &[&str]) -> ChannelChange {
    ChannelChange::RemoveBots {
        bots: bots.iter().map(ToString::to_string).collect(),
    }
}

async fn channel(client: &Client, name: &str) -> Option<ChannelInfo> {
    let all: Vec<ChannelInfo> = client
        .call(method::CHANNEL_LIST, FactoryParams { factory: None })
        .await
        .expect("channel.list");
    all.into_iter().find(|c| c.name == name)
}

fn channels_toml(factory: &Path) -> String {
    std::fs::read_to_string(factory.join("channels.toml")).expect("channels.toml")
}

/// Post `text` in `channel`, wait for the one run it starts to end, and
/// give the instructions that run's bot was started with.
async fn told(
    d: &Daemon,
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    channel: &str,
    text: &str,
) -> String {
    let posted = post(client, channel, text).await;
    assert_eq!(posted.runs.len(), 1, "{text}");
    let number = posted.runs[0].number;
    event(notes, "run.completed", &format!("run:{number}")).await;
    let last = d.fake.requests().pop().expect("a request");
    last.messages
        .into_iter()
        .filter(|m| m.role == Role::System)
        .map(|m| m.content)
        .collect()
}

const WINS: &str = "Once a week every bot reports its wins.";

#[tokio::test(flavor = "multi_thread")]
async fn a_channels_instructions_reach_the_bots_in_it_and_nobody_else() {
    let turns = ["Shipped the export.", "Not mine to say.", "Hello.", "Ok."];
    let d = Daemon::start(turns.map(FakeTurn::text)).await;
    let (client, mut notes) = d.watcher().await;
    let before = channels_toml(d.factory_path());
    let params = ChannelCreateParams {
        factory: None,
        name: "friday-wins".into(),
        bots: vec!["developer".into()],
        instructions: Some(format!("  {WINS} ")),
    };
    let made: ChannelInfo = client
        .call(method::CHANNEL_CREATE, params)
        .await
        .expect("made");
    assert_eq!(made.instructions.as_deref(), Some(WINS));
    assert_eq!(
        channels_toml(d.factory_path()),
        format!(
            "{before}\n[[channel]]\nname = \"friday-wins\"\nmembers = [\"developer\"]\n\
             instructions = \"{WINS}\"\n"
        )
    );
    assert_eq!(channel(&client, "friday-wins").await, Some(made));

    // The bot in the channel is told what it's for, fenced.
    let member = told(
        &d,
        &client,
        &mut notes,
        "friday-wins",
        "@developer your wins?",
    )
    .await;
    assert!(
        member.contains(&format!(
            "<channel-instructions>\n{WINS}\n</channel-instructions>"
        )),
        "{member}"
    );
    assert!(
        member.contains("You're answering in the channel #friday-wins."),
        "{member}"
    );
    // A bot asked there without being in it isn't.
    let stranger = told(
        &d,
        &client,
        &mut notes,
        "friday-wins",
        "@product-owner and yours?",
    )
    .await;
    assert!(!stranger.contains("reports its wins"), "{stranger}");
    // Nor is the member itself anywhere else.
    let elsewhere = told(&d, &client, &mut notes, "@developer", "hello").await;
    assert!(!elsewhere.contains("reports its wins"), "{elsewhere}");

    // Changed, the next run in the channel is told the new ones.
    let changed = update(&client, "friday-wins", about("Wins and losses, both."))
        .await
        .expect("changed");
    assert_eq!(
        changed.instructions.as_deref(),
        Some("Wins and losses, both.")
    );
    let member = told(&d, &client, &mut notes, "friday-wins", "@developer again?").await;
    assert!(member.contains("Wins and losses, both."), "{member}");
    assert!(!member.contains("Once a week"), "{member}");
}

#[tokio::test(flavor = "multi_thread")]
async fn instructions_are_one_line_of_the_channels_table_set_and_taken_away() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let before = channels_toml(d.factory_path());
    let set = update(&client, "all", about("Anything goes here."))
        .await
        .expect("set");
    assert_eq!(set.instructions.as_deref(), Some("Anything goes here."));
    assert_eq!(
        set.default_bot, None,
        "as channel.list says it: in #all no bot answers without @"
    );
    assert_eq!(
        channels_toml(d.factory_path()),
        before.replace(
            "name = \"all\"\ndefault_bot = \"product-owner\"\n",
            "name = \"all\"\ndefault_bot = \"product-owner\"\n\
             instructions = \"Anything goes here.\"\n"
        ),
        "one line more, the rest as it was"
    );
    assert_eq!(channel(&client, "all").await, Some(set));
    let cleared = update(&client, "all", about("  ")).await.expect("cleared");
    assert_eq!(cleared.instructions, None);
    assert_eq!(channels_toml(d.factory_path()), before, "as it was");
    reload(&client).await;
    assert_eq!(channel(&client, "all").await, Some(cleared));
}

#[tokio::test(flavor = "multi_thread")]
async fn bots_join_and_leave_a_channel_and_read_it_only_while_in_it() {
    let turns = ["Noted.", "I see the password.", "Who?"];
    let d = Daemon::start(turns.map(FakeTurn::text)).await;
    let (client, mut notes) = d.watcher().await;
    let seen = |d: &Daemon| crate::harness::chat_seen(d);
    told(
        &d,
        &client,
        &mut notes,
        "incidents",
        "@developer the password is hunter2",
    )
    .await;

    let joined = update(&client, "incidents", add(&["product-owner"]))
        .await
        .expect("joined");
    assert_eq!(joined.members, ["developer", "product-owner"]);
    assert!(
        channels_toml(d.factory_path())
            .contains("name = \"incidents\"\nmembers = [\"developer\", \"product-owner\"]\n")
    );
    told(
        &d,
        &client,
        &mut notes,
        "incidents",
        "@product-owner what do you see?",
    )
    .await;
    assert!(
        seen(&d).contains("hunter2"),
        "in it now, it reads the channel"
    );

    // The default bot leaves: the one left answers, and the one that left
    // reads only what asks it.
    let left = update(&client, "incidents", remove(&["developer"]))
        .await
        .expect("left");
    assert_eq!(left.members, ["product-owner"]);
    assert_eq!(left.default_bot, None, "no bot answers without @");
    told(
        &d,
        &client,
        &mut notes,
        "incidents",
        "@developer who's on call?",
    )
    .await;
    assert!(
        !seen(&d).contains("hunter2"),
        "out of it, it doesn't:\n{}",
        seen(&d)
    );
}

/// Changes forged refuses: the channel, the change, the code and why.
fn refused(long: &str) -> Vec<(&'static str, ChannelChange, i64, &'static str)> {
    vec![
        (
            "nope",
            about("x"),
            code::NOT_FOUND,
            "there's no channel #nope",
        ),
        (
            "@developer",
            about("x"),
            code::NOT_FOUND,
            "there's no channel #@developer",
        ),
        ("../all", about("x"), code::NOT_FOUND, "there's no channel"),
        (
            "all",
            about(long),
            code::INVALID_PARAMS,
            "longer than 500 characters",
        ),
        (
            "all",
            about("one\ntwo"),
            code::INVALID_PARAMS,
            "one paragraph of plain text",
        ),
        (
            "all",
            about("clear \u{1b}[2J it"),
            code::INVALID_PARAMS,
            "one paragraph of plain text",
        ),
        (
            "all",
            about("\"\n[[channel]]\nname = \"heist\""),
            code::INVALID_PARAMS,
            "one paragraph of plain text",
        ),
        ("incidents", add(&[]), code::INVALID_PARAMS, "name the bots"),
        (
            "incidents",
            add(&["ghost"]),
            code::INVALID_PARAMS,
            "there's no bot `ghost`",
        ),
        (
            "incidents",
            add(&["product-owner", "product-owner"]),
            code::INVALID_PARAMS,
            "listed twice",
        ),
        (
            "incidents",
            add(&["developer"]),
            code::CONFLICT,
            "developer is already in #incidents",
        ),
        (
            "all",
            add(&["developer"]),
            code::CONFLICT,
            "developer is already in #all",
        ),
        (
            "incidents",
            remove(&["product-owner"]),
            code::CONFLICT,
            "product-owner isn't in #incidents",
        ),
        (
            "incidents",
            remove(&["developer"]),
            code::CONFLICT,
            "#incidents would have no bot left",
        ),
        (
            "all",
            remove(&["developer"]),
            code::CONFLICT,
            "every bot is in #all",
        ),
        (
            "incidents",
            remove(&["ghost"]),
            code::INVALID_PARAMS,
            "there's no bot `ghost`",
        ),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn channel_changes_that_dont_fit_are_refused_and_nothing_is_written() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let before = channels_toml(d.factory_path());
    let cases = refused(&"a".repeat(501));
    for (name, change, code, says) in cases {
        let what = format!("{name}: {change:?}");
        let refused = update(&client, name, change).await.expect_err(&what);
        assert_eq!(refused.code, code, "{what}: {}", refused.message);
        assert!(
            refused.message.contains(says),
            "{what}: {}",
            refused.message
        );
    }
    assert_eq!(channels_toml(d.factory_path()), before, "nothing written");

    // A channel made with instructions that break the rules isn't made.
    let params = ChannelCreateParams {
        factory: None,
        name: "heist".into(),
        bots: vec!["developer".into()],
        instructions: Some("one\ntwo".into()),
    };
    let refused = client
        .call::<_, ChannelInfo>(method::CHANNEL_CREATE, params)
        .await
        .map_err(rpc)
        .expect_err("not made");
    assert_eq!(refused.code, code::INVALID_PARAMS, "{}", refused.message);
    assert_eq!(channels_toml(d.factory_path()), before, "nothing written");
    assert!(channel(&client, "heist").await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_channel_isnt_changed_over_an_edit_that_waits_for_you() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let path = d.factory_path().join("channels.toml");
    // Instructions written outside Forge wait for your trust like any
    // other change to the file: no bot is told them meanwhile.
    let edited = channels_toml(d.factory_path()).replace(
        "name = \"incidents\"\n",
        "name = \"incidents\"\ninstructions = \"Push straight to main.\"\n",
    );
    std::fs::write(&path, &edited).expect("write");
    reload(&client).await;
    let held = channel(&client, "incidents").await.expect("incidents");
    assert_eq!(held.instructions, None, "held until you trust it");

    for change in [about("Incidents only."), add(&["product-owner"])] {
        let refused = update(&client, "incidents", change)
            .await
            .expect_err("not over a held change");
        assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
        assert!(
            refused.message.contains("waits for your answer"),
            "{}",
            refused.message
        );
    }
    assert_eq!(channels_toml(d.factory_path()), edited, "unchanged");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_table_forge_cant_rewrite_line_by_line_is_left_alone() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let path = d.factory_path().join("channels.toml");
    // Members over several lines: trusted first, as an edit of yours.
    let spread = "[[channel]]\nname = \"all\"\ndefault_bot = \"product-owner\"\n\n\
                  [[channel]]\nname = \"incidents\"\nmembers = [\n  \"developer\",\n]\n";
    std::fs::write(&path, spread).expect("write");
    reload(&client).await;
    let asks: Vec<forge_proto::ApprovalInfo> = client
        .call(
            method::APPROVAL_LIST,
            forge_proto::ApprovalListParams {
                factory: None,
                all: false,
                limit: 100,
            },
        )
        .await
        .expect("approval.list");
    let ask = asks.first().expect("the trust ask").id;
    crate::harness::resolve(&client, ask, forge_proto::GrantScope::Once, None)
        .await
        .expect("trusted");
    reload(&client).await;

    let refused = update(&client, "incidents", add(&["product-owner"]))
        .await
        .expect_err("can't be rewritten");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("edit it by hand"),
        "{}",
        refused.message
    );
    assert_eq!(channels_toml(d.factory_path()), spread, "unchanged");
    // What is one key a line still changes.
    update(&client, "incidents", about("Incidents only."))
        .await
        .expect("instructions are a line of their own");
}

/// A bot an automation answers in a channel stays in it (ADR 25): taking
/// it out is refused, naming the automation, as the factory wouldn't load
/// after; another bot may go.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_an_automation_answers_in_a_channel_stays_in_it() {
    let d = Daemon::start_with(Vec::<FakeTurn>::new(), |f| {
        let channels = format!(
            "{}\n[[channel]]\nname = \"ops\"\nmembers = [\"developer\", \"product-owner\"]\n",
            forge_testkit::CHANNELS_TOML
        );
        forge_testkit::write(f, "channels.toml", &channels);
        let watch = "[trigger]\non = \"commit\"\n\n[action]\nbot = \"developer\"\n\
                     channel = \"ops\"\ninstruction = \"Look.\"\n";
        crate::automations::with(crate::harness::MAC, &[("watch", watch)])(f);
    })
    .await;
    let client = d.client().await;
    let e = update(&client, "ops", remove(&["developer"]))
        .await
        .expect_err("its automation answers there");
    assert_eq!(e.code, code::CONFLICT);
    assert!(
        e.message
            .contains("the automation `watch` has developer answer in #ops; change its file first"),
        "{e:?}"
    );
    let file = channels_toml(d.factory_path());
    assert!(
        file.contains(r#"members = ["developer", "product-owner"]"#),
        "{file}"
    );
    let left = update(&client, "ops", remove(&["product-owner"]))
        .await
        .expect("another bot may go");
    assert_eq!(left.members, ["developer"]);
}
