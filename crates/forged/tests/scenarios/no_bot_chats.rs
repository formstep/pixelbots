//! Chats with single bots are over (ADR 51): nothing new is written in one.
//! You reach a bot by its name in the factory's chat, in a project and on a
//! card, and what still waited in its old chat goes on in the factory's.

use crate::harness::{
    Daemon, MAIN, approval_notices, approvals, call, command, event, events, history, next_ask,
    post, qa_bot, refusal, resolve, run_detail, runs,
};
use crate::routines::MANY_LOOKS;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{Ask, CardInfo, GrantScope, RunStatus, code, method};
use serde_json::json;

/// What's written in `place`, each with its author, but for what forge tells
/// of asks.
async fn said_in(client: &Client, place: &str) -> Vec<(String, String)> {
    let written = history(client, place).await.into_iter();
    let written = written.filter(|m| m.approval.is_none());
    written.map(|m| (m.author, m.text)).collect()
}

/// Neither a message, a stop nor what you ran: each is refused with where
/// the bot is reached, and forged makes no such chat.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_you_write_goes_to_a_bots_chat() {
    let d = Daemon::start_with([], qa_bot).await;
    let client = d.client().await;
    let says = |text: &str| json!({ "channel": "@qa", "text": text });
    let ran = json!({ "channel": "@qa", "command": "ls", "cwd": "/", "output": "a",
        "exit_code": 0 });
    for (method, params) in [
        (method::CHANNEL_POST, says("test it")),
        (method::CHANNEL_POST, says("@developer look")),
        (method::CHANNEL_POST, says("stop")),
        (method::CHANNEL_PREVIEW, says("test it")),
        (method::CHANNEL_PREVIEW, says("stop")),
        (method::SHELL_RECORD, ran),
    ] {
        let (code, why) = refusal(&client, method, params).await;
        assert_eq!(code, code::INVALID_PARAMS, "{method}");
        assert_eq!(
            why,
            "chats with single bots are over: write to `@qa` in the factory's chat, in a \
             project or on a card"
        );
    }
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await, []);
    assert_eq!(history(&client, "@qa").await, []);
    let of_a_bots_chat: Vec<_> = events(&client)
        .await
        .into_iter()
        .filter(|e| e.subject.starts_with("channel:@"))
        .collect();
    assert_eq!(of_a_bots_chat, []);
}

/// By its name in each of the three it answers there, asks there, and stops
/// there once you say so.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_is_reached_and_stopped_in_the_factorys_chat_a_project_and_on_a_card() {
    let (d, _dir) = Daemon::start_in_app([], qa_bot).await;
    let (client, mut notes) = d.watcher().await;
    let _: CardInfo = call(&client, method::CARD_CREATE, json!({ "title": "Export" })).await;
    for (place, first) in [("all", 1), (MAIN, 3), ("#1", 5)] {
        d.fake
            .push_for("QA", [FakeTurn::text("Tested."), command("ls")]);
        let posted = post(&client, place, "@qa test it").await;
        let [run] = posted.runs.as_slice() else {
            panic!("{place}: {posted:?}");
        };
        assert_eq!(
            (run.number, run.bot.as_str(), run.channel.as_str()),
            (first, "qa", place)
        );
        event(&mut notes, "run.completed", &format!("run:{first}")).await;

        post(&client, place, "@qa once more").await;
        next_ask(&mut notes).await;
        assert_eq!(approval_notices(&client, place).await.len(), 1, "{place}");
        assert_eq!(post(&client, place, "@qa stop").await.runs, []);
        let stopped = run_detail(&client, first + 1).await.run;
        assert_eq!(stopped.status, RunStatus::Cancelled, "{place}");
        let line = |by: &str, text: &str| (by.to_string(), text.to_string());
        assert_eq!(
            said_in(&client, place).await,
            [
                line("you", "@qa test it"),
                line("qa", "Tested."),
                line("you", "@qa once more"),
                line("you", "@qa stop"),
                line("forge", &format!("Stopped 1 run: qa #{}.", first + 1)),
            ],
            "{place}"
        );
    }
    assert_eq!(history(&client, "@qa").await, []);
}

/// Takes the database back to how the Forge before left it, with all that
/// was said in developer's own chat.
const AS_BEFORE: &str = "
    ALTER TABLE proposals DROP COLUMN project;
    ALTER TABLE artifacts DROP COLUMN project;
    DROP TABLE bot_rename_pending;
    DROP TABLE renamed_bots;
    DROP TABLE factory_pause;
    DROP TABLE bots_leaving;
    ALTER TABLE bot_faces DROP COLUMN deleted;
    DROP TABLE memory_judged;
    ALTER TABLE memories DROP COLUMN score;
    ALTER TABLE memories DROP COLUMN weighed_at;
    ALTER TABLE memories DROP COLUMN merged_into;
    DROP TABLE deletes_unfinished;
    DROP TABLE result_pictures;
    DROP TABLE results;
    DROP TABLE phone_requests;
    ALTER TABLE approvals DROP COLUMN via_signature;
    ALTER TABLE approvals DROP COLUMN via_shown;
    ALTER TABLE approvals DROP COLUMN via;
    DROP TABLE finished_cards;
    DROP TABLE report_items;
    DROP TABLE report_cards;
    DROP TABLE report_batches;
    ALTER TABLE messages DROP COLUMN limit_reset_said;
    ALTER TABLE memories DROP COLUMN project;
    ALTER TABLE memories DROP COLUMN general;
    DROP INDEX memories_replaces;
    ALTER TABLE memories DROP COLUMN why;
    ALTER TABLE memories DROP COLUMN replaces;
    ALTER TABLE memories DROP COLUMN same_as;
    ALTER TABLE memories DROP COLUMN gone;
    ALTER TABLE memories DROP COLUMN gone_run_id;
    ALTER TABLE memories DROP COLUMN gone_why;
    ALTER TABLE notes DROP COLUMN finding;
    ALTER TABLE runs ADD COLUMN setup INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE setups (
        bot TEXT PRIMARY KEY,
        state TEXT NOT NULL CHECK (state IN ('waiting', 'started', 'done')),
        run_id TEXT REFERENCES runs(id),
        added_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    INSERT INTO channels (name, source, created_at) VALUES ('@developer', 'bot', 1);
    UPDATE messages SET channel = '@developer' WHERE channel = 'all';
    UPDATE runs SET channel = '@developer';
    UPDATE approvals SET channel = '@developer';
    UPDATE approvals SET payload = json_set(payload, '$.channel', '@developer')
        WHERE kind IN ('mention', 'run_start');
    PRAGMA user_version = 49;
";

/// Starts forged on the database [`AS_BEFORE`], which it brings along.
async fn brought_along(d: &mut Daemon) {
    d.stop().await;
    let back = |tx: &mut forge_store::Tx<'_>| Ok(tx.conn().execute_batch(AS_BEFORE)?);
    d.store().write(0, back).await.expect("as it was");
    d.boot().await;
}

/// What waited in a bot's chat as those ended is in the factory's, where your
/// answer is taken and the run says how it went. What was over stays.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_that_waited_in_a_bots_chat_is_answered_in_the_factorys() {
    let turns = [FakeTurn::text("Hello."), command("echo hi")];
    let (mut d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer hi").await;
    event(&mut notes, "run.completed", "run:1").await;
    post(&client, "all", "@developer look").await;
    let id = next_ask(&mut notes).await;
    drop((client, notes));
    brought_along(&mut d).await;

    let (client, mut notes) = d.watcher().await;
    let waiting = approvals(&client).await;
    let waiting: Vec<_> = waiting
        .iter()
        .map(|a| (a.id, a.channel.as_deref()))
        .collect();
    assert_eq!(waiting, [(id, Some("all"))]);
    let shown = history(&client, "all").await;
    assert!(shown.iter().any(|m| m.approval.is_some()), "{shown:?}");
    d.fake.push([FakeTurn::text("Said hi.")]);
    let answered = resolve(&client, id, GrantScope::Once, None).await;
    answered.expect("the answer is taken");
    event(&mut notes, "run.completed", "run:2").await;

    let line = |by: &str, text: &str| (by.to_string(), text.to_string());
    assert_eq!(
        said_in(&client, "all").await,
        [
            line("you", "@developer look"),
            line("developer", "Said hi.")
        ]
    );
    assert_eq!(
        said_in(&client, "@developer").await,
        [line("you", "@developer hi"), line("developer", "Hello.")],
        "it's kept"
    );
}

/// What a bot asked of another and of you there outlives its run: your yes
/// starts the other in the factory's chat, and nothing is written in the old
/// one.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_waited_in_a_bots_chat_starts_its_bot_in_the_factorys() {
    let said = "Exported. @qa check it, and @you see.";
    let (mut d, _dir) = Daemon::start_in_app([FakeTurn::text(said)], qa_bot).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer export").await;
    event(&mut notes, "run.completed", "run:1").await;
    drop((client, notes));
    brought_along(&mut d).await;

    let (client, mut notes) = d.watcher().await;
    let (mut request, mut mention) = (None, None);
    for waits in approvals(&client).await {
        assert_eq!(waits.channel.as_deref(), Some("all"), "{waits:?}");
        match waits.ask {
            Ask::RunStart(ask) => {
                assert_eq!(ask.channel, "all");
                request = Some(waits.id);
            }
            Ask::Mention(ask) => {
                assert_eq!(ask.channel, "all");
                mention = Some(waits.id);
            }
            other => panic!("nobody asked this: {other:?}"),
        }
    }
    d.fake.push_for("QA", [FakeTurn::text("Checked.")]);
    for id in [request, mention] {
        let id = id.expect("it still waits");
        let answered = resolve(&client, id, GrantScope::Once, None).await;
        answered.expect("the answer is taken");
    }
    event(&mut notes, "run.completed", "run:2").await;
    let run = run_detail(&client, 2).await.run;
    assert_eq!((run.bot.as_str(), run.channel.as_str()), ("qa", "all"));
    assert_eq!(approvals(&client).await, []);

    let line = |by: &str, text: &str| (by.to_string(), text.to_string());
    assert_eq!(
        said_in(&client, "all").await,
        [line("developer", said), line("qa", "Checked.")]
    );
    assert_eq!(
        said_in(&client, "@developer").await,
        [line("you", "@developer export")]
    );
}
