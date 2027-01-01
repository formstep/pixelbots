//! The factory's lead (spec §6.1, §6.2): it answers your message that names
//! no bot, in its own chat (`all`) and in every project, whichever bots a project has. A
//! bot is called by its name too.

use crate::harness::{
    Daemon, MAIN, call, chat_seen, event, history, incidents, load_refused, post, project_of,
    projects, qa_bot, refusal, resolve, rpc, runs,
};
use crate::roll_calls::all_end;
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    Ask, CardInfo, GrantScope, Issue, MeSetParams, MessageInfo, MessageShareParams, PostParams,
    PostPreview, PostResult, ProjectInfo, RunStatus, ShellRecordParams, method,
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

/// A factory [`without_a_lead`] whose lead `bot` is from now on.
fn led_by(factory: &Path, bot: &str) {
    let toml = std::fs::read_to_string(factory.join("forge.toml")).expect("forge.toml");
    let toml = format!("{toml}\n[chat]\ndefault_bot = \"{bot}\"\n");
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
    // The one bot of `night` is another, and the main project has none.
    let places = ["all", "night", MAIN];
    let turns = places.map(|place| FakeTurn::text(&format!("In {place}.")));
    let d = Daemon::start_with(turns, qa_bot).await;
    let (client, mut notes) = d.watcher().await;
    let night = project_of(&client, "night", &["qa"]).await;
    assert_eq!(night.answers.as_deref(), Some("lead"), "clients are told");
    for place in places {
        let text = format!("What's next in {place}?");
        let shown = preview(&client, place, &text).await;
        assert!(!shown.mentioned, "{place}");
        assert_eq!(shown.runs.len(), 1, "{place}");
        assert_eq!(shown.runs[0].bot, "lead", "{place}");

        let posted = post(&client, place, &text).await;
        assert_eq!(started(&posted), ["lead"], "{place}");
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
        assert_eq!(answer.author, "lead");
        assert_eq!(answer.text, format!("In {place}."));
    }
    assert_eq!(runs(&client).await.len(), 3, "once each");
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

/// A factory nobody leads is refused with the line that names a lead, on
/// this Mac already or not, and works again once that line is there and you
/// trust it, as any change of `forge.toml`.
#[tokio::test(flavor = "multi_thread")]
async fn a_factory_without_a_lead_is_refused_with_the_line_that_names_one() {
    // Its lead is only the bot called so: no word of it in `forge.toml`.
    let unnamed = |f: &Path| {
        without_a_lead(f);
        named(f, "lead", "Lead");
        forge_testkit::write(f, "bots/lead/system.md", "Lead.");
    };
    let mut d = Daemon::start_with([], unnamed).await;
    d.stop().await;
    without_a_lead(d.factory_path());
    d.boot().await;
    let client = d.client().await;
    let line = "add `default_bot = \"developer\"`";
    let why = load_refused(&client).await;
    assert!(why.starts_with("forge.toml: no bot leads"), "{why}");
    assert!(why.contains(line), "{why}");
    let hi = json!({ "channel": "all", "text": "hi" });
    refusal(&client, method::CHANNEL_POST, hi).await;

    let other = tempfile::tempdir().expect("a folder");
    forge_testkit::write_factory(other.path());
    without_a_lead(other.path());
    let there = json!({ "path": other.path().display().to_string() });
    let registered = client.call::<_, serde_json::Value>(method::FACTORY_REGISTER, there);
    let refused = rpc(registered.await.expect_err("refused"));
    let issues: Vec<Issue> =
        serde_json::from_value(refused.data.expect("the issues")).expect("issues");
    assert!(
        matches!(&*issues, [one] if one.message.contains(line)),
        "{issues:?}"
    );

    led_by(d.factory_path(), "developer");
    load_refused(&client).await;
    // One for the bot that left, one for the line.
    for ask in crate::harness::approvals(&client).await {
        assert!(matches!(ask.ask, Ask::Trust(_)), "{ask:?}");
        let trusted = resolve(&client, ask.id, GrantScope::Once, None).await;
        trusted.expect("trusted");
    }
    d.fake.push([FakeTurn::text("Me.")]);
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "who leads now?").await;
    assert_eq!(started(&posted), ["developer"]);
    all_end(&mut notes, &posted).await;
}

/// The lead's own chat is the one you share with every bot: by either name
/// it's one place, where a message, an answer and a stop are the same.
#[tokio::test(flavor = "multi_thread")]
async fn the_leads_chat_is_one_place_by_either_name() {
    let d = Daemon::start(["One.", "Two."].map(FakeTurn::text)).await;
    let (client, mut notes) = d.watcher().await;
    for place in ["@lead", "all"] {
        assert_eq!(preview(&client, place, "hi").await.channel, "all");
        let posted = post(&client, place, &format!("In {place}.")).await;
        assert_eq!(started(&posted), ["lead"], "{place}");
        assert_eq!(posted.message.channel, "all", "{place}");
        assert_eq!(posted.runs[0].channel, "all", "{place}");
        all_end(&mut notes, &posted).await;
    }
    let read = history(&client, "@lead").await;
    let said: Vec<&str> = read.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(said, ["In @lead.", "One.", "In all.", "Two."]);
    assert_eq!(read, history(&client, "all").await);
    let everyone = preview(&client, "@lead", "@all who's here?").await;
    assert_eq!(everyone.runs.len(), 2, "{everyone:?}");
    let shown = json!({ "channel": "@lead", "command": "ls", "cwd": "/", "output": "a",
        "exit_code": 0 });
    let ran: PostResult = call(&client, method::SHELL_RECORD, shown).await;
    assert!(ran.runs.is_empty(), "hidden from the bots: {ran:?}");
    assert_eq!(ran.message.channel, "all");
}

/// What a factory of before has in the lead's own chat, when it's next
/// loaded.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_said_to_the_lead_alone_stands_in_its_chat_in_time_order() {
    let mut d = Daemon::start([]).await;
    let said = async |d: &Daemon, at: i64, id: &'static str, channel: &'static str| {
        let write = move |tx: &mut forge_store::Tx<'_>| {
            forge_store::channels::ensure(tx, channel, "bot")?;
            let sql = "INSERT INTO messages (id, channel, author, author_kind, trust, text,
                       created_at) VALUES (?1, ?2, 'you', 'you', 'you', ?1, ?3)";
            Ok(tx.conn().execute(sql, (id, channel, at))?)
        };
        d.store().write(at, write).await.expect("said");
    };
    let texts = async |d: &Daemon| -> Vec<String> {
        let read = history(&d.client().await, "all").await;
        read.into_iter().map(|m| m.text).collect()
    };
    // Nothing was said yet, in either.
    d.restart().await;
    assert_eq!(texts(&d).await, [""; 0]);

    d.stop().await;
    let chats = [
        (1, "a", "all"),
        (2, "b", "@lead"),
        (3, "c", "@developer"),
        (4, "d", "all"),
        (5, "e", "@lead"),
    ];
    for (at, id, channel) in chats {
        said(&d, at, id, channel).await;
    }
    d.boot().await;
    assert_eq!(texts(&d).await, ["a", "b", "d", "e"]);
    let developers = history(&d.client().await, "@developer").await;
    assert_eq!(developers.len(), 1, "what was said to it alone is kept");
}

/// Which bot leads is `[chat] default_bot`'s to say, whatever its id.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_is_the_bot_forge_toml_names() {
    let d = Daemon::start_with([FakeTurn::text("Me.")], |f| {
        without_a_lead(f);
        qa_bot(f);
        led_by(f, "qa");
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

/// Whom a message starts, by where you write it and whom it names. On a card
/// nobody but its own bot is asked unnamed, and the lead is a bot like the
/// others there.
#[tokio::test(flavor = "multi_thread")]
async fn who_gets_your_message_by_its_place_and_whom_it_names() {
    let d = Daemon::start_with([], qa_bot).await;
    let client = d.client().await;
    project_of(&client, "night", &["developer"]).await;
    let new = json!({ "title": "Export", "assignee": { "bot": "developer" } });
    let _: CardInfo = call(&client, method::CARD_CREATE, new).await;
    let texts = ["look", "@qa look", "@lead look", "@ghost look"];
    let places: [(_, [&[&str]; 4]); 3] = [
        ("all", [&["lead"], &["qa"], &["lead"], &[]]),
        // qa isn't in it, and answers there when you ask it by name.
        ("night", [&["lead"], &["qa"], &["lead"], &[]]),
        ("#1", [&[], &["qa"], &["lead"], &[]]),
    ];
    for (place, asked) in places {
        for (text, bots) in texts.into_iter().zip(asked) {
            let shown = preview(&client, place, text).await;
            assert_eq!(shown.channel, place, "{text}");
            let shown: Vec<&str> = shown.runs.iter().map(|run| run.bot.as_str()).collect();
            assert_eq!(shown, bots, "{text}, in {place}");
        }
        let slip = post(&client, place, "@ghost look").await;
        assert_eq!(slip.unknown_mentions, ["ghost"], "{place}");
        assert!(slip.runs.is_empty(), "{place}: {slip:?}");
    }
    assert!(runs(&client).await.is_empty());
}

/// The lead's model is down. What you wrote stays, Forge says why nothing
/// came of it, nobody answers in the lead's place, and the other bots and
/// what they ask you work on.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_cant_run_stops_nothing_else() {
    let d = Daemon::start([]).await;
    let down = || FakeTurn::Fail(LlmError::Provider("the model is down".into()));
    d.fake.push_for("Lead", [down(), down()]);
    d.fake
        .push_for("Developer", [FakeTurn::text("It's green. @you which one?")]);
    let (client, mut notes) = d.watcher().await;
    incidents(&client).await;
    for place in ["all", "incidents"] {
        let posted = post(&client, place, "what's next?").await;
        assert_eq!(started(&posted), ["lead"], "{place}");
        all_end(&mut notes, &posted).await;
        let said = history(&client, place).await;
        assert_eq!(said[0].text, "what's next?", "{place}");
        let why = said.last().expect("why");
        assert_eq!(why.author, "forge", "{place}");
        assert!(why.text.contains("the model is down"), "{}", why.text);
    }
    let posted = post(&client, "all", "@developer is it green?").await;
    all_end(&mut notes, &posted).await;
    let ran: Vec<_> = runs(&client).await;
    let ran: Vec<_> = ran.iter().map(|run| (&*run.bot, run.status)).collect();
    let failed = ("lead", RunStatus::Failed);
    assert_eq!(ran, [("developer", RunStatus::Completed), failed, failed]);
    let [asked] = &*crate::harness::approvals(&client).await else {
        panic!("developer's question alone waits");
    };
    let answered = resolve(&client, asked.id, GrantScope::Once, None).await;
    answered.expect("answered without the lead");
}

/// The id counts before the name: a lead called `developer` takes nothing
/// from the bot of that id, and is still who answers what names nobody.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_named_as_another_bots_id_is_the_lead_and_not_that_bot() {
    let d = Daemon::start_with([], |f| {
        named(f, "lead", "developer");
        named(f, "developer", "Dev");
    })
    .await;
    let client = d.client().await;
    let answers = incidents(&client).await.answers;
    assert_eq!(answers.as_deref(), Some("lead"), "by its id");
    for place in ["all", "incidents"] {
        for (text, bot) in [
            ("@developer look", "developer"),
            ("@dev look", "developer"),
            ("@lead look", "lead"),
            ("look", "lead"),
        ] {
            let shown = preview(&client, place, text).await;
            let shown: Vec<&str> = shown.runs.iter().map(|run| run.bot.as_str()).collect();
            assert_eq!(shown, [bot], "{text}, in {place}");
        }
    }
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

#[tokio::test(flavor = "multi_thread")]
async fn settings_can_read_and_switch_models_without_starting_a_bot() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let mut current = ":model default";
    for command in [
        ":model codex gpt-6.1-sol",
        ":model claude sonnet",
        ":model default",
    ] {
        let before = history(&client, "all").await;
        let plan = preview(&client, "all", command).await;
        assert!(plan.runs.is_empty());
        let read = preview(&client, "all", ":model").await;
        assert_eq!(read.note.as_deref(), Some(current));
        assert!(read.runs.is_empty());
        assert_eq!(history(&client, "all").await, before);
        let saved = post(&client, "all", command).await;
        assert!(saved.runs.is_empty());
        assert!(saved.message.text.ends_with(" · saved"));
        assert!(!saved.message.text.contains(":model @bot"));
        let query = post(&client, "all", ":model").await;
        assert!(!query.message.text.ends_with(" · saved"));
        assert_eq!(query.note, saved.note);
        current = command;
        assert_eq!(
            preview(&client, "all", ":model").await.note.as_deref(),
            Some(current)
        );
    }
    assert!(runs(&client).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn individual_models_are_scoped_and_never_start_a_bot() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let pin = ":model @developer codex gpt-6.3-astra";
    post(&client, "all", ":model codex gpt-6.1-sol").await;
    assert!(preview(&client, "all", pin).await.runs.is_empty());
    for (text, expected) in [
        (":model @developer", "gpt-6.1-sol · inherits factory"),
        (pin, "gpt-6.3-astra · individual model"),
        (":model @lead", "gpt-6.1-sol · inherits factory"),
        (":model claude sonnet", "sonnet"),
        (":model @developer", "sonnet · gpt-6.3-astra inactive"),
        (":model @lead claude opus", "opus · individual model"),
        (":model codex gpt-6.1-sol", "gpt-6.1-sol"),
        (":model @developer", "gpt-6.3-astra · individual model"),
    ] {
        let reply = post(&client, "all", text).await;
        assert!(reply.runs.is_empty());
        assert!(
            reply.note.as_deref().is_some_and(|s| s.contains(expected)),
            "{reply:?}"
        );
    }
    for text in [
        ":model @unknown codex gpt-x",
        ":model @../lead default",
        ":model @developer codex opus",
        ":model @developer claude gpt-x",
        ":model @developer default extra",
        ":model @developer codex gpt-x --help",
        ":model @developer codex",
    ] {
        refusal(
            &client,
            method::CHANNEL_POST,
            json!({"channel":"all","text":text}),
        )
        .await;
    }
    let read = post(&client, "all", ":model @developer").await;
    assert!(read.message.text.contains("gpt-6.3-astra"));
    assert!(!read.message.text.ends_with(" · saved"));
    let reset = post(&client, "all", ":model @developer default").await;
    assert!(reset.message.text.ends_with(" · saved"));
    assert!(
        reset
            .message
            .text
            .contains("gpt-6.1-sol · inherits factory")
    );
    assert!(runs(&client).await.is_empty());
}
