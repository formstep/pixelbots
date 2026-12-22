//! Taking a channel out (spec §4.1, `/remove-channel`): its table leaves
//! `channels.toml`, uncommitted and asking no trust; `#all`, a bot's chat,
//! a channel that isn't there and one an automation posts in stay, each
//! saying why. Its messages stay in Forge's data, and a channel made later
//! under its name shows them again.

use crate::harness::{Daemon, chat_seen, event, events, history, post, reload};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ChannelChange, ChannelCreateParams, ChannelInfo, ChannelUpdateParams, FactoryParams, RpcError,
    code, method,
};
use std::path::Path;

/// Take `name` out, as `/remove-channel` does.
async fn remove(client: &Client, name: &str) -> Result<ChannelInfo, RpcError> {
    let params = ChannelUpdateParams {
        factory: None,
        name: name.into(),
        change: ChannelChange::Remove {},
    };
    client
        .call(method::CHANNEL_UPDATE, params)
        .await
        .map_err(|e| match e {
            forge::ClientError::Rpc(rpc) => rpc,
            other => panic!("forged went away: {other}"),
        })
}

async fn names(client: &Client) -> Vec<String> {
    let all: Vec<ChannelInfo> = client
        .call(method::CHANNEL_LIST, FactoryParams { factory: None })
        .await
        .expect("channel.list");
    all.into_iter().map(|c| c.name).collect()
}

fn channels_toml(factory: &Path) -> String {
    std::fs::read_to_string(factory.join("channels.toml")).expect("channels.toml")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_channel_removed_leaves_channels_toml_and_keeps_its_messages() {
    let turns = ["Noted.", "I read: rotate keys."];
    let d = Daemon::start(turns.map(FakeTurn::text)).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "incidents", "rotate keys at noon").await;
    let asked = post(&client, "incidents", "@developer got it?").await;
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", asked.runs[0].number),
    )
    .await;
    let kept = history(&client, "incidents").await;
    assert_eq!(kept.len(), 3, "{kept:?}");
    let before = events(&client).await.last().map_or(0, |e| e.seq);

    let removed = remove(&client, "incidents").await.expect("removed");
    assert_eq!(removed.name, "incidents");
    assert_eq!(removed.members, ["developer"], "as it was");
    assert_eq!(
        channels_toml(d.factory_path()),
        "[[channel]]\nname = \"all\"\ndefault_bot = \"lead\"\n",
        "its table and the blank line before it go; the rest stays"
    );
    assert!(!names(&client).await.contains(&"incidents".to_string()));
    let loaded = events(&client)
        .await
        .into_iter()
        .filter(|e| e.seq > before)
        .any(|e| e.kind == "factory.loaded");
    assert!(loaded, "clients hear the lists changed");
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
    assert!(asks.is_empty(), "what Forge writes asks no trust: {asks:?}");
    reload(&client).await;
    assert!(!names(&client).await.contains(&"incidents".to_string()));

    // Nobody posts there now; what was said stays in Forge's data.
    let refused = client
        .call::<_, forge_proto::PostResult>(
            method::CHANNEL_POST,
            forge_proto::PostParams {
                factory: None,
                channel: "incidents".into(),
                text: "anyone?".into(),
            },
        )
        .await
        .expect_err("not a channel now");
    assert!(
        refused.to_string().contains("there's no channel"),
        "{refused}"
    );
    assert_eq!(history(&client, "incidents").await, kept);

    // Made again under its name, it shows them, to you and to the bots in
    // it now, whoever they are.
    let params = ChannelCreateParams {
        factory: None,
        name: "incidents".into(),
        bots: vec!["lead".into()],
        instructions: None,
    };
    let _: ChannelInfo = client
        .call(method::CHANNEL_CREATE, params)
        .await
        .expect("made again");
    assert_eq!(history(&client, "incidents").await, kept);
    let again = post(&client, "incidents", "@lead what do you see?").await;
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", again.runs[0].number),
    )
    .await;
    assert!(
        chat_seen(&d).contains("rotate keys at noon"),
        "{}",
        chat_seen(&d)
    );
}

/// Removals forged refuses: the name, the code and why.
const REFUSED: &[(&str, i64, &str)] = &[
    (
        "all",
        code::CONFLICT,
        "#all is every bot's and stays; only a channel made for some can be removed",
    ),
    (
        "@developer",
        code::INVALID_PARAMS,
        "@developer is a bot's chat, there as long as the bot is; only a channel can be removed",
    ),
    ("nope", code::NOT_FOUND, "there's no channel #nope"),
    ("../incidents", code::NOT_FOUND, "there's no channel"),
    ("", code::NOT_FOUND, "there's no channel"),
];

#[tokio::test(flavor = "multi_thread")]
async fn all_a_bots_chat_and_a_channel_that_isnt_there_stay_and_say_why() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let before = channels_toml(d.factory_path());
    for (name, code, says) in REFUSED {
        let refused = remove(&client, name).await.expect_err(name);
        assert_eq!(refused.code, *code, "{name}: {}", refused.message);
        assert!(
            refused.message.contains(says),
            "{name}: {}",
            refused.message
        );
    }
    assert_eq!(channels_toml(d.factory_path()), before, "nothing written");
}

/// An automation that posts in a channel keeps it: the removal is refused,
/// naming the automation's file, as the factory wouldn't load after.
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_an_automation_posts_in_stays_and_names_its_file() {
    let d = Daemon::start_with(Vec::<FakeTurn>::new(), |f| {
        let watch = "[trigger]\non = \"commit\"\n\n[action]\nbot = \"developer\"\n\
                     channel = \"incidents\"\ninstruction = \"Look.\"\n";
        crate::automations::with(crate::harness::MAC, &[("watch", watch)])(f);
    })
    .await;
    let client = d.client().await;
    let before = channels_toml(d.factory_path());
    let refused = remove(&client, "incidents")
        .await
        .expect_err("its automation posts there");
    assert_eq!(refused.code, code::CONFLICT);
    assert_eq!(
        refused.message,
        "the automation `watch` posts in #incidents; change its channel in \
         automations/watch.toml first"
    );
    assert_eq!(channels_toml(d.factory_path()), before, "nothing written");
    assert!(names(&client).await.contains(&"incidents".to_string()));
}
