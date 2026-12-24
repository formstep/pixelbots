//! The factory's lead (spec §6.1, §6.2): your message in a channel that
//! names no bot starts the channel's default bot, or the lead where it has
//! none. The lead is in every channel, and a bot is called by its name too.

use crate::harness::{
    Daemon, channels, channels_toml, chat_seen, event, post, qa_bot, resolve, rpc, runs,
};
use crate::roll_calls::all_end;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Ask, ChannelChange, ChannelInfo, ChannelUpdateParams, Check, CheckStatus, GrantScope,
    MeSetParams, MessageInfo, MessageShareParams, PostParams, PostPreview, PostResult, RpcError,
    ShellRecordParams, code, method,
};
use std::path::Path;

/// `#night`, which lists only qa and has no default bot.
fn with_night(factory: &Path) {
    qa_bot(factory);
    let night = "\n[[channel]]\nname = \"night\"\nmembers = [\"qa\"]\n";
    let text = format!("{}{night}", channels_toml(factory));
    forge_testkit::write(factory, "channels.toml", &text);
}

/// The testkit's factory with `name` as the name of the bot `id`.
fn named(factory: &Path, id: &str, name: &str) {
    let toml = format!("[bot]\nid = \"{id}\"\nname = \"{name}\"\n");
    forge_testkit::write(factory, &format!("bots/{id}/bot.toml"), &toml);
}

/// Without the lead, and without a word of it in the factory's files.
fn without_a_lead(factory: &Path) {
    std::fs::remove_dir_all(factory.join("bots/lead")).expect("no lead");
    let toml = forge_testkit::FORGE_TOML.replace("[chat]\ndefault_bot = \"lead\"\n", "");
    forge_testkit::write(factory, "forge.toml", &toml);
    let text = channels_toml(factory).replace("default_bot = \"lead\"\n", "");
    forge_testkit::write(factory, "channels.toml", &text);
}

async fn preview(client: &Client, channel: &str, text: &str) -> PostPreview {
    let params = PostParams {
        factory: None,
        channel: channel.into(),
        text: text.into(),
    };
    let preview = client.call(method::CHANNEL_PREVIEW, params).await;
    preview.expect("channel.preview")
}

fn started(posted: &PostResult) -> Vec<&str> {
    posted.runs.iter().map(|run| run.bot.as_str()).collect()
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
    let changed = client.call(method::CHANNEL_UPDATE, params).await;
    changed.map_err(rpc)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_names_no_bot_is_answered_once_by_the_right_one() {
    let turns = ["In #all.", "In #incidents.", "In #night."];
    let d = Daemon::start_with(turns.map(FakeTurn::text), with_night).await;
    let (client, mut notes) = d.watcher().await;
    for (channel, answers) in [
        ("all", "lead"),
        // It has a default bot of its own.
        ("incidents", "developer"),
        // It doesn't list the lead.
        ("night", "lead"),
    ] {
        let text = format!("What's next in {channel}?");
        let shown = preview(&client, channel, &text).await;
        assert!(!shown.mentioned, "{channel}: nothing to confirm");
        assert_eq!(shown.runs.len(), 1, "{channel}");
        assert_eq!(shown.runs[0].bot, answers, "{channel}");

        let posted = post(&client, channel, &text).await;
        assert_eq!(started(&posted), [answers], "{channel}");
        let run = &posted.runs[0];
        assert_eq!(
            (
                run.channel.as_str(),
                run.mode.as_str(),
                run.authorization.as_str()
            ),
            (channel, "interactive", "you_confirmed")
        );
        event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
        let said = crate::harness::history(&client, channel).await;
        let answer = said.last().expect("an answer");
        assert_eq!(answer.author, answers);
        assert_eq!(answer.text, format!("In #{channel}."));
    }
    assert_eq!(runs(&client).await.len(), 3, "once each");

    // Clients are told who answers in each.
    let told = channels(&client).await;
    let told = |name: &str| told.iter().find(|c| c.name == name).expect("listed");
    assert_eq!(told("all").default_bot.as_deref(), Some("lead"));
    assert!(told("all").members.is_empty(), "every bot");
    assert_eq!(told("incidents").default_bot.as_deref(), Some("developer"));
    assert_eq!(told("night").default_bot.as_deref(), Some("lead"));
    assert_eq!(told("night").members, ["qa"], "as its file lists them");
}

/// What isn't words of yours for whoever answers starts nobody.
#[tokio::test(flavor = "multi_thread")]
async fn a_slip_a_note_to_yourself_shell_output_and_a_bots_words_start_nobody() {
    let d = Daemon::start([FakeTurn::text("Nobody asked, but it's green.")]).await;
    let (client, mut notes) = d.watcher().await;
    let handle = Some("onur".into());
    let _: forge_proto::MeInfo = client
        .call(method::ME_SET, MeSetParams { handle })
        .await
        .expect("me.set");
    for (text, unknown) in [
        ("@desinger look", &["desinger"][..]),
        ("@Desinger look", &["Desinger"]),
        ("@you and @desinger, look", &["desinger"]),
        ("@you: buy milk", &[]),
        ("@onur: buy milk", &[]),
    ] {
        let shown = preview(&client, "all", text).await;
        assert!(shown.runs.is_empty(), "{text}: {shown:?}");
        let posted = post(&client, "all", text).await;
        assert!(posted.runs.is_empty(), "{text}: {posted:?}");
        assert_eq!(posted.unknown_mentions, unknown, "{text}");
    }

    let ran: PostResult = client
        .call(
            method::SHELL_RECORD,
            ShellRecordParams {
                factory: None,
                channel: "all".into(),
                command: "ls".into(),
                cwd: std::env::temp_dir().display().to_string(),
                output: "what next?".into(),
                exit_code: Some(0),
            },
        )
        .await
        .expect("recorded");
    assert!(ran.runs.is_empty(), "{ran:?}");
    let id = ran.message.id;
    let _: MessageInfo = client
        .call(
            method::MESSAGE_SHARE,
            MessageShareParams { factory: None, id },
        )
        .await
        .expect("shared");
    assert!(runs(&client).await.is_empty(), "none so far");

    // A bot's own words, which name nobody either.
    let posted = post(&client, "all", "@developer is it green?").await;
    all_end(&mut notes, &posted).await;
    assert_eq!(runs(&client).await.len(), 1, "only the one you asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_factory_without_a_lead_works_as_before_and_doctor_says_so() {
    let d = Daemon::start_with([FakeTurn::text("On it.")], without_a_lead).await;
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "what's next?").await;
    assert!(posted.runs.is_empty(), "{posted:?}");
    assert!(posted.unknown_mentions.is_empty());
    // A channel's own default bot needs no lead.
    let posted = post(&client, "incidents", "what's next?").await;
    assert_eq!(started(&posted), ["developer"]);
    all_end(&mut notes, &posted).await;

    let about_leads = |checks: Vec<Check>| -> Vec<Check> {
        let about = checks.into_iter().filter(|c| c.name.starts_with("lead"));
        about.collect()
    };
    let checks: Vec<Check> = client.call(method::DAEMON_DOCTOR, ()).await.expect("said");
    let said = about_leads(checks);
    assert_eq!(said.len(), 1, "one line: {said:?}");
    assert_eq!(said[0].name, "lead of test-factory");
    assert_eq!(said[0].status, CheckStatus::Warn);
    assert!(
        said[0]
            .detail
            .contains("a message that names no bot starts nothing"),
        "{said:?}"
    );

    let with = Daemon::start([]).await;
    let client = with.client().await;
    let checks: Vec<Check> = client.call(method::DAEMON_DOCTOR, ()).await.expect("said");
    assert_eq!(about_leads(checks), [], "nothing to say of a lead there is");
}

/// Which bot leads is `[chat] default_bot`'s to say, whatever its id.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_is_the_bot_forge_toml_names() {
    let d = Daemon::start_with([FakeTurn::text("Me.")], |f| {
        without_a_lead(f);
        qa_bot(f);
        let toml = format!(
            "{}\n[chat]\ndefault_bot = \"qa\"\n",
            std::fs::read_to_string(f.join("forge.toml")).expect("forge.toml")
        );
        forge_testkit::write(f, "forge.toml", &toml);
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "who leads?").await;
    assert_eq!(started(&posted), ["qa"]);
    all_end(&mut notes, &posted).await;
    let stays = update(
        &client,
        "incidents",
        ChannelChange::RemoveBots {
            bots: vec!["qa".into()],
        },
    )
    .await
    .expect_err("qa leads");
    assert!(stays.message.contains("qa is the factory's lead"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lead_is_in_every_channel_and_stays_there() {
    let turns = ["Noted.", "At noon.", "Here.", "Here too."];
    let d = Daemon::start_with(turns.map(FakeTurn::text), with_night).await;
    let (client, mut notes) = d.watcher().await;
    // It reads the channel, though `members` doesn't list it.
    let posted = post(&client, "night", "@qa the db password rotates at noon").await;
    all_end(&mut notes, &posted).await;
    let posted = post(&client, "night", "when was that?").await;
    all_end(&mut notes, &posted).await;
    let seen = chat_seen(&d);
    assert!(seen.contains("the db password rotates at noon"), "{seen}");

    let called = post(&client, "night", "@all who's here?").await;
    let mut asked = started(&called);
    asked.sort_unstable();
    assert_eq!(asked, ["lead", "qa"]);
    all_end(&mut notes, &called).await;

    let before = channels_toml(d.factory_path());
    let lead = || vec!["lead".to_string()];
    let both = || vec!["qa".to_string(), "lead".to_string()];
    for (change, says) in [
        (
            ChannelChange::RemoveBots { bots: lead() },
            "lead is the factory's lead, which is in every channel",
        ),
        (
            ChannelChange::RemoveBots { bots: both() },
            "lead is the factory's lead, which is in every channel",
        ),
        (
            ChannelChange::AddBots { bots: lead() },
            "lead is already in #night",
        ),
    ] {
        let refused = update(&client, "night", change).await.expect_err(says);
        assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
        assert!(refused.message.contains(says), "{}", refused.message);
    }
    assert_eq!(channels_toml(d.factory_path()), before, "nothing written");
}

/// Listed or not, it's the lead: a channel that lists it keeps it too.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_a_channel_lists_isnt_taken_out_either() {
    let d = Daemon::start_with([], |f| {
        let text = channels_toml(f).replace(
            "members = [\"developer\"]",
            "members = [\"lead\", \"developer\"]",
        );
        forge_testkit::write(f, "channels.toml", &text);
    })
    .await;
    let client = d.client().await;
    let bots = vec!["lead".into()];
    let refused = update(&client, "incidents", ChannelChange::RemoveBots { bots })
        .await
        .expect_err("it stays");
    assert_eq!(refused.code, code::CONFLICT);
    assert!(refused.message.contains("lead is the factory's lead"));
}

#[tokio::test(flavor = "multi_thread")]
async fn you_call_a_bot_by_its_name_in_any_case() {
    let turns = ["Yes?", "Yes?", "Yes?"];
    let d = Daemon::start_with(turns.map(FakeTurn::text), |f| {
        named(f, "lead", "Travis");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    for text in ["@travis hi", "@Travis hi", "@TRAVIS, @lead and @travis: hi"] {
        let shown = preview(&client, "incidents", text).await;
        assert!(shown.mentioned, "{text}: you confirm it like any mention");
        let posted = post(&client, "incidents", text).await;
        assert_eq!(started(&posted), ["lead"], "{text}");
        assert!(posted.unknown_mentions.is_empty(), "{text}");
        all_end(&mut notes, &posted).await;
    }
    let stop = post(&client, "incidents", "@Travis stop").await;
    assert!(stop.runs.is_empty(), "a stop, not a question: {stop:?}");
}

/// A name in a bot's words asks as its id does: it waits for you, and a
/// bot that names itself asks nobody.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_a_bot_writes_goes_to_waiting_and_never_starts_itself() {
    let turns = [
        "@Developer should look again. @Travis, please plan it.",
        "Planned.",
    ];
    let d = Daemon::start_with(turns.map(FakeTurn::text), |f| {
        named(f, "lead", "Travis");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "@developer look").await;
    all_end(&mut notes, &posted).await;
    assert_eq!(runs(&client).await.len(), 1, "it starts nobody");
    let waiting = crate::harness::approvals(&client).await;
    let asked: Vec<(u64, &str)> = waiting
        .iter()
        .filter_map(|a| match &a.ask {
            Ask::RunStart(ask) => Some((a.id, ask.bot.as_str())),
            _ => None,
        })
        .collect();
    let [(id, "lead")] = asked[..] else {
        panic!("one ask, for the lead by its id: {asked:?}");
    };
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("approved");
    let all = runs(&client).await;
    let lead = all.iter().find(|run| run.bot == "lead").expect("started");
    assert_eq!(lead.authorization, "you_approved");
}

/// Two bots with one name are called by their ids alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_two_bots_have_is_nobodys() {
    let d = Daemon::start_with([], |f| {
        named(f, "lead", "Travis");
        named(f, "developer", "travis");
    })
    .await;
    let client = d.client().await;
    let posted = post(&client, "all", "@travis hi").await;
    assert!(posted.runs.is_empty(), "{posted:?}");
    assert_eq!(posted.unknown_mentions, ["travis"]);
}
