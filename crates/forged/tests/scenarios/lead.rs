//! The factory's lead (spec §6.1, §6.2): it answers your message that names
//! no bot, in `#all` and in every project, whichever bots a project has. A
//! bot is called by its name too.

use crate::harness::{
    Daemon, MAIN, call, chat_seen, event, incidents, post, project_of, projects, qa_bot, resolve,
    runs,
};
use crate::roll_calls::all_end;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Ask, Check, CheckStatus, GrantScope, MeSetParams, MessageInfo, MessageShareParams, PostParams,
    PostPreview, PostResult, ProjectInfo, ShellRecordParams, method,
};
use serde_json::json;
use std::path::Path;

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
}

async fn preview(client: &Client, place: &str, text: &str) -> PostPreview {
    let params = PostParams {
        factory: None,
        channel: place.into(),
        text: text.into(),
    };
    let preview = client.call(method::CHANNEL_PREVIEW, params).await;
    preview.expect("channel.preview")
}

fn started(posted: &PostResult) -> Vec<&str> {
    posted.runs.iter().map(|run| run.bot.as_str()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_names_no_bot_is_answered_once_by_the_lead() {
    let places = [
        ("all", "lead"),
        // Its one bot is another.
        ("night", "lead"),
        // It has none.
        (MAIN, "lead"),
        // A bot's chat is its bot's.
        ("@qa", "qa"),
    ];
    let turns = places.map(|(place, _)| FakeTurn::text(&format!("In {place}.")));
    let d = Daemon::start_with(turns, qa_bot).await;
    let (client, mut notes) = d.watcher().await;
    let night = project_of(&client, "night", &["qa"]).await;
    assert_eq!(night.answers.as_deref(), Some("lead"), "clients are told");
    for (place, answers) in places {
        let text = format!("What's next in {place}?");
        let shown = preview(&client, place, &text).await;
        let asks_its_bot = place == "@qa";
        assert_eq!(shown.mentioned, asks_its_bot, "{place}");
        assert_eq!(shown.runs.len(), 1, "{place}");
        assert_eq!(shown.runs[0].bot, answers, "{place}");

        let posted = post(&client, place, &text).await;
        assert_eq!(started(&posted), [answers], "{place}");
        let run = &posted.runs[0];
        assert_eq!(
            (
                run.channel.as_str(),
                run.mode.as_str(),
                run.authorization.as_str()
            ),
            (place, "interactive", "you_confirmed")
        );
        event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
        let said = crate::harness::history(&client, place).await;
        let answer = said.last().expect("an answer");
        assert_eq!(answer.author, answers);
        assert_eq!(answer.text, format!("In {place}."));
    }
    assert_eq!(runs(&client).await.len(), 4, "once each");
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
async fn without_a_lead_nobody_answers_and_doctor_says_so() {
    let d = Daemon::start_with([FakeTurn::text("On it.")], without_a_lead).await;
    let (client, mut notes) = d.watcher().await;
    assert_eq!(incidents(&client).await.answers, None);
    for place in ["all", "incidents"] {
        let posted = post(&client, place, "what's next?").await;
        assert!(posted.runs.is_empty(), "{place}: {posted:?}");
        assert!(posted.unknown_mentions.is_empty(), "{place}");
    }
    let posted = post(&client, "incidents", "@developer what's next?").await;
    assert_eq!(started(&posted), ["developer"], "asked by name, it does");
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
    assert_eq!(incidents(&client).await.answers.as_deref(), Some("qa"));
    let posted = post(&client, "incidents", "who leads?").await;
    assert_eq!(started(&posted), ["qa"]);
    all_end(&mut notes, &posted).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lead_is_in_every_project_whether_its_named_or_not() {
    let turns = ["Noted.", "At noon.", "Here."];
    let d = Daemon::start_with(turns.map(FakeTurn::text), qa_bot).await;
    let (client, mut notes) = d.watcher().await;
    project_of(&client, "night", &["qa"]).await;
    // It reads the chat, though the project's bots don't name it.
    let posted = post(&client, "night", "@qa the db password rotates at noon").await;
    all_end(&mut notes, &posted).await;
    let posted = post(&client, "night", "when was that?").await;
    all_end(&mut notes, &posted).await;
    let seen = chat_seen(&d);
    assert!(seen.contains("the db password rotates at noon"), "{seen}");

    // Named beside it too, it's asked once; with nobody named, it alone is.
    for (bots, asks) in [
        (&["qa", "lead"][..], &["lead", "qa"][..]),
        (&["qa"], &["lead", "qa"]),
        (&[], &["lead"]),
    ] {
        let named = json!({ "name": "night", "bots": bots });
        let changed: ProjectInfo = call(&client, method::PROJECT_CHANGE, named).await;
        assert_eq!(changed.answers.as_deref(), Some("lead"), "{bots:?}");
        let would = preview(&client, "night", "@all who's here?").await;
        let mut asked: Vec<&str> = would.runs.iter().map(|run| run.bot.as_str()).collect();
        asked.sort_unstable();
        assert_eq!(asked, asks, "{bots:?}");
    }
    assert_eq!(projects(&client).await[1].bots, [] as [&str; 0]);
    let called = post(&client, "night", "@all who's here?").await;
    assert_eq!(started(&called), ["lead"]);
    all_end(&mut notes, &called).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn you_call_a_bot_by_its_name_in_any_case() {
    let turns = ["Yes?", "Yes?", "Yes?"];
    let d = Daemon::start_with(turns.map(FakeTurn::text), |f| {
        named(f, "lead", "Travis");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    incidents(&client).await;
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
