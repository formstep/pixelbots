//! Channels (spec §6.1, §6.2): a bot reads only the channels it's in, and
//! a channel you make with `/new-channel` is written to `channels.toml`.

use crate::harness::{
    Daemon, bot_toml, chat_seen, event, events, git, next_event, post, reload, resolve,
};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, Ask, BotInfo, ChannelCreateParams, ChannelInfo,
    FactoryParams, GrantScope, Notification, RpcError, code, method,
};
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

/// Make a channel, as `/new-channel` does.
async fn create(client: &Client, name: &str, bots: &[&str]) -> Result<ChannelInfo, RpcError> {
    let params = ChannelCreateParams {
        factory: None,
        name: name.into(),
        bots: bots.iter().map(ToString::to_string).collect(),
        instructions: None,
    };
    client
        .call(method::CHANNEL_CREATE, params)
        .await
        .map_err(|e| match e {
            forge::ClientError::Rpc(rpc) => rpc,
            other => panic!("forged went away: {other}"),
        })
}

async fn channels(client: &Client) -> Vec<ChannelInfo> {
    client
        .call(method::CHANNEL_LIST, FactoryParams { factory: None })
        .await
        .expect("channel.list")
}

async fn channel(client: &Client, name: &str) -> Option<ChannelInfo> {
    channels(client).await.into_iter().find(|c| c.name == name)
}

/// The paths of the trust asks waiting on you.
async fn trust_asks(client: &Client) -> Vec<String> {
    let asks: Vec<ApprovalInfo> = client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: false,
                limit: 100,
            },
        )
        .await
        .expect("approval.list");
    asks.into_iter()
        .filter_map(|a| match a.ask {
            Ask::Trust(t) => Some(t.path),
            _ => None,
        })
        .collect()
}

fn channels_toml(factory: &Path) -> String {
    std::fs::read_to_string(factory.join("channels.toml")).expect("channels.toml")
}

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
    let turns = ["Ask the developer.", "Noted.", "Sure.", "Done."];
    let d = Daemon::start(turns.map(FakeTurn::text)).await;
    let (client, mut notes) = d.watcher().await;

    // #incidents is the developer's alone. A message without a mention
    // starts nothing there: the developer reads it when it's next asked.
    let incidents = "incidents";
    let note = post(&client, incidents, "the db password rotates at noon").await;
    assert!(note.runs.is_empty(), "{note:?}");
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

#[tokio::test(flavor = "multi_thread")]
async fn at_all_asks_every_bot_in_the_channel_and_no_mention_asks_none() {
    let d = Daemon::start(["Here.", "Here too.", "Me."].map(FakeTurn::text)).await;
    let (client, mut notes) = d.watcher().await;
    let ran = |posted: &forge_proto::PostResult| -> Vec<String> {
        let mut bots: Vec<String> = posted.runs.iter().map(|r| r.bot.clone()).collect();
        bots.sort();
        bots
    };

    // Like Slack: what you write without a mention is read, not answered.
    let note = post(&client, "all", "the demo moved to 3pm").await;
    assert!(note.runs.is_empty(), "{note:?}");
    assert!(note.unknown_mentions.is_empty());

    // @all asks every bot in #all, each once, and you confirm it first.
    let preview: forge_proto::PostPreview = client
        .call(
            method::CHANNEL_PREVIEW,
            forge_proto::PostParams {
                factory: None,
                channel: "all".into(),
                text: "@all @developer roll call".into(),
            },
        )
        .await
        .expect("channel.preview");
    assert!(preview.mentioned, "there's something to confirm");
    assert_eq!(preview.runs.len(), 2, "{preview:?}");
    let everyone = post(&client, "all", "@all @developer roll call").await;
    assert_eq!(ran(&everyone), ["developer", "product-owner"]);
    assert!(everyone.unknown_mentions.is_empty(), "all isn't a stranger");
    // They run side by side and end in either order: wait for each end.
    let mut open: Vec<String> = everyone
        .runs
        .iter()
        .map(|r| format!("run:{}", r.number))
        .collect();
    while !open.is_empty() {
        let ended = next_event(&mut notes, "both runs' ends", |e| {
            e.kind == "run.completed" && open.contains(&e.subject)
        })
        .await;
        open.retain(|run| *run != ended.subject);
    }
    let seen = chat_seen(&d);
    assert!(
        seen.contains("the demo moved to 3pm"),
        "they read the note: {seen}"
    );

    // In #incidents, every bot is the developer.
    let incidents = post(&client, "incidents", "@all who's on call?").await;
    assert_eq!(ran(&incidents), ["developer"]);
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", incidents.runs[0].number),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_channel_you_make_is_in_channels_toml_and_answers_at_once() {
    let d = Daemon::start([FakeTurn::text("Launch it is.")]).await;
    let (client, mut notes) = d.watcher().await;
    let before = channels_toml(d.factory_path());

    let made = create(&client, "launch", &["developer", "product-owner"])
        .await
        .expect("made");
    assert_eq!(
        made,
        ChannelInfo {
            name: "launch".into(),
            members: vec!["developer".into(), "product-owner".into()],
            default_bot: None,
            instructions: None,
        }
    );
    // Appended: what was there stays as it was.
    let after = channels_toml(d.factory_path());
    assert_eq!(
        after,
        format!(
            "{before}\n[[channel]]\nname = \"launch\"\n\
             members = [\"developer\", \"product-owner\"]\n"
        )
    );
    assert_eq!(channel(&client, "launch").await, Some(made));
    let created = events(&client)
        .await
        .into_iter()
        .any(|e| e.kind == "channel.created" && e.subject == "channel:launch");
    assert!(created, "clients hear of it");

    // Its bots read what you write there; the one you mention answers.
    let posted = post(&client, "launch", "ready when you are").await;
    assert!(posted.runs.is_empty(), "no bot answers without @");
    let posted = post(&client, "launch", "@developer go?").await;
    assert_eq!(posted.runs.len(), 1);
    assert_eq!(posted.runs[0].bot, "developer");
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", posted.runs[0].number),
    )
    .await;
}

/// What one `channel.create` tells clients of the channels: the new
/// channel's `channel.created` names the snapshot of the load that made
/// it, and that load's `factory.loaded` follows, so a client asks for the
/// lists once.
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_made_is_announced_once_by_the_load_that_made_it() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let before = events(&client).await.last().map_or(0, |e| e.seq);

    create(&client, "launch", &["developer"])
        .await
        .expect("made");
    let told: Vec<(String, String, Option<String>)> = events(&client)
        .await
        .into_iter()
        .filter(|e| e.seq > before)
        .filter(|e| matches!(e.kind.as_str(), "channel.created" | "factory.loaded"))
        .map(|e| {
            (
                e.kind,
                e.subject,
                e.data["snapshot"].as_str().map(String::from),
            )
        })
        .collect();
    let snapshot = told.last().and_then(|(_, _, s)| s.clone());
    assert!(snapshot.is_some(), "{told:?}");
    assert_eq!(
        told,
        [
            (
                "channel.created".into(),
                "channel:launch".into(),
                snapshot.clone()
            ),
            ("factory.loaded".into(), "factory".into(), snapshot),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_channel_forge_writes_asks_no_trust_and_launders_no_held_change() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    // A change to the developer's bot.toml made outside Forge waits for you.
    bot_toml(d.factory_path(), "developer", "description = \"untrusted\"");
    reload(&client).await;
    assert_eq!(trust_asks(&client).await, ["bots/developer/bot.toml"]);

    create(&client, "night", &["developer"])
        .await
        .expect("made");
    reload(&client).await;
    assert_eq!(
        trust_asks(&client).await,
        ["bots/developer/bot.toml"],
        "nothing new to trust, and the held change still waits"
    );
    let bots: Vec<BotInfo> = client
        .call(method::BOT_LIST, FactoryParams { factory: None })
        .await
        .expect("bot.list");
    let developer = bots
        .iter()
        .find(|b| b.id == "developer")
        .expect("developer");
    assert_ne!(developer.description, "untrusted", "still held");
}

/// The trust ask waiting on you about `channels.toml`, if one is.
async fn channels_toml_ask(client: &Client) -> Option<u64> {
    let asks: Vec<ApprovalInfo> = client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: false,
                limit: 100,
            },
        )
        .await
        .expect("approval.list");
    asks.into_iter()
        .find(|a| matches!(&a.ask, Ask::Trust(t) if t.path == "channels.toml"))
        .map(|a| a.id)
}

/// `channels.toml` decides which bots read a channel, so an edit made
/// outside Forge waits for you (spec §8.6), and Forge writes nothing over
/// it meanwhile: that would trust it unseen.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_to_channels_toml_outside_forge_waits_for_you() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let path = d.factory_path().join("channels.toml");
    let edited = format!(
        "{}\n[[channel]]\nname = \"night\"\nmembers = [\"developer\"]\n",
        channels_toml(d.factory_path())
    );
    std::fs::write(&path, &edited).expect("write");
    reload(&client).await;
    assert!(channel(&client, "night").await.is_none(), "held");
    assert_eq!(trust_asks(&client).await, ["channels.toml"]);

    let refused = create(&client, "dusk", &["developer"])
        .await
        .expect_err("not over a held change");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("waits for your answer"),
        "{}",
        refused.message
    );
    assert_eq!(channels_toml(d.factory_path()), edited, "unchanged");

    // Trusted, it applies, and Forge writes on it again.
    let ask = channels_toml_ask(&client).await.expect("the ask");
    resolve(&client, ask, GrantScope::Once, None)
        .await
        .expect("trusted");
    reload(&client).await;
    assert!(channel(&client, "night").await.is_some(), "applied");
    create(&client, "dusk", &["developer"])
        .await
        .expect("made once the change is trusted");
    assert!(
        trust_asks(&client).await.is_empty(),
        "Forge's write asks nothing"
    );

    // An edit that wouldn't load waits too: the factory goes on with the
    // version in force instead of breaking.
    let in_force = channels_toml(d.factory_path());
    let broken = format!("{in_force}\n[[channel]]\nname = \"day\"\nmembers = [\"ghost\"]\n");
    std::fs::write(&path, &broken).expect("write");
    reload(&client).await;
    assert_eq!(trust_asks(&client).await, ["channels.toml"]);
    assert!(channel(&client, "dusk").await.is_some());
    assert!(channel(&client, "day").await.is_none());
    let refused = create(&client, "dawn", &["developer"])
        .await
        .expect_err("held");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);

    // Put back as Forge wrote it, nothing waits on it any more.
    std::fs::write(&path, &in_force).expect("write");
    reload(&client).await;
    assert!(trust_asks(&client).await.is_empty(), "the ask is settled");
    create(&client, "dawn", &["developer"])
        .await
        .expect("made on the version in force");
}

/// A change you refused stays on disk, refused: Forge says to put the
/// version in force back rather than write over it.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_to_channels_toml_you_refused_is_put_back_before_forge_writes() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let path = d.factory_path().join("channels.toml");
    let in_force = channels_toml(d.factory_path());
    let edited = format!("{in_force}\n[[channel]]\nname = \"night\"\n");
    std::fs::write(&path, &edited).expect("write");
    reload(&client).await;
    let ask = channels_toml_ask(&client).await.expect("the ask");
    resolve(&client, ask, GrantScope::Deny, None)
        .await
        .expect("refused");

    let refused = create(&client, "dusk", &["developer"])
        .await
        .expect_err("not over a refused change");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("you refused that change"),
        "{}",
        refused.message
    );
    assert_eq!(channels_toml(d.factory_path()), edited, "unchanged");
    assert!(channel(&client, "night").await.is_none());

    std::fs::write(&path, &in_force).expect("write");
    create(&client, "dusk", &["developer"])
        .await
        .expect("made once it's put back");
}

/// A `channels.toml` that appears or goes outside Forge waits for you too:
/// Forge writes neither over a new file nobody trusted nor in place of one
/// that was deleted.
#[tokio::test(flavor = "multi_thread")]
async fn a_channels_toml_made_or_deleted_outside_forge_waits_for_you() {
    let d = Daemon::start_with([], |f| {
        std::fs::remove_file(f.join("channels.toml")).expect("remove");
    })
    .await;
    let client = d.client().await;
    let path = d.factory_path().join("channels.toml");
    let made = "[[channel]]\nname = \"night\"\nmembers = [\"developer\"]\n";
    std::fs::write(&path, made).expect("write");
    reload(&client).await;
    assert_eq!(trust_asks(&client).await, ["channels.toml"]);
    assert!(channel(&client, "night").await.is_none(), "held");
    let refused = create(&client, "dusk", &["developer"])
        .await
        .expect_err("not over a new file");
    assert!(
        refused.message.contains("isn't trusted yet"),
        "{}",
        refused.message
    );
    assert_eq!(channels_toml(d.factory_path()), made, "unchanged");

    let d = Daemon::start([]).await;
    let client = d.client().await;
    std::fs::remove_file(d.factory_path().join("channels.toml")).expect("remove");
    reload(&client).await;
    assert_eq!(trust_asks(&client).await, ["channels.toml"]);
    assert!(
        channel(&client, "incidents").await.is_some(),
        "the version in force stays"
    );
    let refused = create(&client, "dusk", &["developer"])
        .await
        .expect_err("not in place of a deleted file");
    assert!(
        refused.message.contains("waits for your answer"),
        "{}",
        refused.message
    );
    assert!(
        !d.factory_path().join("channels.toml").exists(),
        "unwritten"
    );
}

/// A factory from before `channels.toml` was guarded has no trusted
/// version of it: the next load asks once about a file that isn't the
/// last commit's, and takes a committed one by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_factory_from_before_channels_toml_was_guarded_asks_once_unless_committed() {
    for committed in [false, true] {
        let d = Daemon::start_with([], |f| {
            let text = format!(
                "{}\n[[channel]]\nname = \"night\"\nmembers = [\"developer\"]\n",
                channels_toml(f)
            );
            std::fs::write(f.join("channels.toml"), text).expect("write");
            if committed {
                git(f, &["init", "-q"]);
                git(f, &["add", "."]);
                git(f, &["commit", "-qm", "factory"]);
            }
        })
        .await;
        let client = d.client().await;
        d.store()
            .write(0, |tx| {
                tx.conn()
                    .execute("DELETE FROM factory_files WHERE path = 'channels.toml'", [])?;
                Ok(())
            })
            .await
            .expect("forget channels.toml, as before it was guarded");
        reload(&client).await;
        if committed {
            assert!(trust_asks(&client).await.is_empty(), "the last commit's");
            assert!(channel(&client, "night").await.is_some());
        } else {
            assert_eq!(trust_asks(&client).await, ["channels.toml"]);
            assert!(channel(&client, "night").await.is_none(), "held");
            assert!(
                channel(&client, "all").await.is_some(),
                "#all is there anyway"
            );
            let refused = create(&client, "dusk", &["developer"])
                .await
                .expect_err("not before you answer");
            assert!(
                refused
                    .message
                    .starts_with("channels.toml isn't trusted yet"),
                "{}",
                refused.message
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn channels_that_cant_be_made_are_refused_and_nothing_is_written() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let before = channels_toml(d.factory_path());
    let cases: &[(&str, &[&str], i64, &str)] = &[
        (
            "Launch",
            &["developer"],
            code::INVALID_PARAMS,
            "can't be a channel's name",
        ),
        (
            "#launch",
            &["developer"],
            code::INVALID_PARAMS,
            "can't be a channel's name",
        ),
        (
            "@developer",
            &["developer"],
            code::INVALID_PARAMS,
            "can't be a channel's name",
        ),
        (
            "../launch",
            &["developer"],
            code::INVALID_PARAMS,
            "can't be a channel's name",
        ),
        ("all", &["developer"], code::CONFLICT, "#all already exists"),
        (
            "incidents",
            &["developer"],
            code::CONFLICT,
            "#incidents already exists",
        ),
        ("launch", &[], code::INVALID_PARAMS, "name its bots too"),
        (
            "launch",
            &["ghost"],
            code::INVALID_PARAMS,
            "there's no bot `ghost`",
        ),
        (
            "launch",
            &["developer", "developer"],
            code::INVALID_PARAMS,
            "listed twice",
        ),
    ];
    for (name, bots, code, says) in cases {
        let refused = create(&client, name, bots).await.expect_err(name);
        assert_eq!(refused.code, *code, "{name}: {}", refused.message);
        assert!(
            refused.message.contains(says),
            "{name}: {}",
            refused.message
        );
    }
    assert_eq!(channels_toml(d.factory_path()), before, "nothing written");
    assert!(channel(&client, "launch").await.is_none());
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_channels_toml_that_isnt_a_plain_file_isnt_written_through() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let outside = tempfile::tempdir().expect("outside");
    let target = outside.path().join("elsewhere.toml");
    std::fs::write(&target, "").expect("write");
    let path = d.factory_path().join("channels.toml");
    std::fs::remove_file(&path).expect("remove");
    std::os::unix::fs::symlink(&target, &path).expect("link");

    let refused = create(&client, "launch", &["developer"])
        .await
        .expect_err("not through a link");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("isn't a plain file"),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "", "untouched");
    assert!(
        std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink()
    );

    std::fs::remove_file(&path).expect("remove");
    std::fs::create_dir(&path).expect("a folder");
    let refused = create(&client, "launch", &["developer"])
        .await
        .expect_err("not a folder");
    assert!(
        refused.message.contains("isn't a plain file"),
        "{}",
        refused.message
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_channels_toml_forge_cant_read_is_left_as_it_is() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let path = d.factory_path().join("channels.toml");
    let refused_with = |bytes: Vec<u8>, says: &'static str| {
        let (client, path) = (&client, &path);
        async move {
            std::fs::write(path, &bytes).expect("write");
            let refused = create(client, "launch", &["developer"])
                .await
                .expect_err(says);
            assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
            assert!(refused.message.contains(says), "{}", refused.message);
            assert_eq!(std::fs::read(path).unwrap(), bytes, "left as it was");
        }
    };
    let big = format!("{}\n", "#".repeat(1024 * 1024)).into_bytes();
    refused_with(big, "too big").await;
    refused_with(b"# caf\xe9\n".to_vec(), "can't read").await;

    std::fs::remove_file(&path).expect("remove");
    nix::unistd::mkfifo(&path, nix::sys::stat::Mode::S_IRWXU).expect("a pipe");
    let refused = create(&client, "launch", &["developer"])
        .await
        .expect_err("not a pipe");
    assert!(
        refused.message.contains("isn't a plain file"),
        "{}",
        refused.message
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_left_where_forge_writes_first_isnt_written_through() {
    // `channels.toml` is written beside it first, then renamed over it. A
    // link put there is replaced, never followed; a folder stops the write.
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let outside = tempfile::tempdir().expect("outside");
    let target = outside.path().join("elsewhere.toml");
    std::fs::write(&target, "").expect("write");
    let next = d.factory_path().join(".channels.toml.forge-new");
    std::os::unix::fs::symlink(&target, &next).expect("link");

    create(&client, "launch", &["developer"])
        .await
        .expect("made");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "", "untouched");
    assert!(channels_toml(d.factory_path()).contains("name = \"launch\""));
    assert!(std::fs::symlink_metadata(&next).is_err(), "nothing left");

    std::fs::create_dir(&next).expect("a folder");
    let before = channels_toml(d.factory_path());
    let failed = create(&client, "ops", &["developer"])
        .await
        .expect_err("can't write");
    assert!(failed.message.contains("can't write"), "{}", failed.message);
    assert_eq!(channels_toml(d.factory_path()), before);
    assert!(channel(&client, "ops").await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_gone_since_the_last_load_is_refused_and_the_factory_still_loads() {
    // A bot whose folder was removed since forged last read the factory is
    // checked against the folder as it is, not as forged last saw it.
    let d = Daemon::start_with([], |f| {
        std::fs::create_dir_all(f.join("bots/qa")).expect("qa");
        std::fs::write(
            f.join("bots/qa/bot.toml"),
            "[bot]\nid = \"qa\"\nname = \"QA\"\n",
        )
        .expect("bot.toml");
        std::fs::write(f.join("bots/qa/system.md"), "Test it.").expect("system.md");
    })
    .await;
    let client = d.client().await;
    assert!(channel(&client, "@qa").await.is_some(), "qa is a bot");
    std::fs::remove_dir_all(d.factory_path().join("bots/qa")).expect("remove qa");
    let before = channels_toml(d.factory_path());

    let refused = create(&client, "launch", &["qa"])
        .await
        .expect_err("qa is gone");
    assert_eq!(refused.code, code::INVALID_PARAMS, "{}", refused.message);
    assert!(
        refused.message.contains("no bot `qa`"),
        "{}",
        refused.message
    );
    assert_eq!(channels_toml(d.factory_path()), before, "nothing written");
    create(&client, "ops", &["developer"])
        .await
        .expect("the factory still loads");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_factory_without_channels_toml_gets_one() {
    let d = Daemon::start_with([], |f| {
        std::fs::remove_file(f.join("channels.toml")).expect("remove");
    })
    .await;
    let client = d.client().await;
    create(&client, "launch", &["developer"])
        .await
        .expect("made");
    assert_eq!(
        channels_toml(d.factory_path()),
        "[[channel]]\nname = \"launch\"\nmembers = [\"developer\"]\n"
    );
    assert!(
        channel(&client, "all").await.is_some(),
        "#all is there anyway"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn channels_made_at_once_are_all_kept() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let made = tokio::join!(
        create(&client, "one", &["developer"]),
        create(&client, "two", &["developer"]),
        create(&client, "three", &["developer"]),
        create(&client, "four", &["developer"]),
    );
    for result in [made.0, made.1, made.2, made.3] {
        result.expect("made");
    }
    let text = channels_toml(d.factory_path());
    for name in ["one", "two", "three", "four"] {
        assert!(
            text.contains(&format!("name = \"{name}\"")),
            "{name} lost:\n{text}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_look_like_a_command_make_no_channel() {
    // A bot's reply that reads as a command is just text, and so is yours
    // posted as a message: commands are your TUI's, never the chat's.
    let d = Daemon::start([FakeTurn::text("/new-channel heist developer")]).await;
    let (client, mut notes) = d.watcher().await;
    let before = channels_toml(d.factory_path());
    let posted = post(&client, "all", "/new-channel heist developer").await;
    assert!(posted.runs.is_empty(), "a message without @ starts nothing");
    let posted = post(&client, "all", "@developer and you?").await;
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", posted.runs[0].number),
    )
    .await;
    assert!(channel(&client, "heist").await.is_none());
    assert_eq!(channels_toml(d.factory_path()), before);
}
