//! Setups (spec §6.3, ADR 23): a bot added with a setup waits for it until
//! you start it, one at a time. It stays open across the runs your answers
//! start in its chat, each told it again, until the bot says it's done
//! (`finish_setup`) or you put it off; then its chat is told which is next,
//! and nothing starts it.

use crate::harness::{Daemon, event, history, next_ask, next_event, post, reload, rpc, runs};
use crate::installing::{install, preview, repository};
use forge_llm::FakeTurn;
use forge_proto::{
    RunParams, RunSummary, SetupInfo, SetupLaterParams, SetupList, SetupListParams,
    SetupStartParams, SetupStarted, SetupState, TemplateInstalled, code, method,
};
use serde_json::json;
use std::path::Path;

/// A bot of a template, with its own setup skill.
fn bot_with_setup(id: &str) -> [(String, String); 3] {
    [
        (
            format!("bots/{id}/bot.toml"),
            format!(
                "[bot]\nid = \"{id}\"\nname = \"{id}\"\n[context]\nskills = [\"{id}-setup\"]\n\
                 [setup]\nskill = \"{id}-setup\"\n"
            ),
        ),
        (format!("bots/{id}/system.md"), format!("You are {id}.")),
        (
            format!("skills/{id}-setup/SKILL.md"),
            format!(
                "---\nname: {id}-setup\ndescription: How {id} learns your project.\n---\n# Setup\n"
            ),
        ),
    ]
}

/// The testkit's `bot` given a setup, as if you wrote it by hand.
pub fn by_hand(factory: &Path, bot: &str) {
    crate::harness::bot_toml(
        factory,
        bot,
        &format!("[context]\nskills = [\"{bot}-setup\"]\n[setup]\nskill = \"{bot}-setup\"\n"),
    );
    forge_testkit::write(
        factory,
        &format!("skills/{bot}-setup/SKILL.md"),
        &format!("---\nname: {bot}-setup\ndescription: How {bot} learns.\n---\n# Setup\n"),
    );
}

async fn list(client: &forge::Client) -> Vec<(String, SetupState, Option<u64>)> {
    let list: SetupList = client
        .call(method::SETUP_LIST, SetupListParams::default())
        .await
        .expect("setup.list");
    list.setups
        .into_iter()
        .map(
            |SetupInfo {
                 bot, state, run, ..
             }| (bot, state, run),
        )
        .collect()
}

pub async fn start(client: &forge::Client, bot: &str) -> Result<RunSummary, forge_proto::RpcError> {
    let params = SetupStartParams {
        factory: None,
        bot: bot.into(),
    };
    client
        .call::<_, SetupStarted>(method::SETUP_START, params)
        .await
        .map(|s| s.run)
        .map_err(rpc)
}

pub async fn later(client: &forge::Client, bot: &str) -> Result<SetupList, forge_proto::RpcError> {
    let params = SetupLaterParams {
        factory: None,
        bot: bot.into(),
    };
    client.call(method::SETUP_LATER, params).await.map_err(rpc)
}

/// Whether the model was offered `finish_setup` in its `n`th request.
fn offered_finish(d: &Daemon, n: usize) -> bool {
    d.fake.requests()[n]
        .tools
        .iter()
        .any(|t| t.name == "finish_setup")
}

/// What the model was told in its `n`th request, all of it.
fn told(d: &Daemon, n: usize) -> String {
    let asked = &d.fake.requests()[n].messages;
    asked
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Wait for Forge's next notice in `bot`'s chat, the lead's being `all`.
async fn notice(
    notes: &mut tokio::sync::mpsc::UnboundedReceiver<forge_proto::Notification>,
    bot: &str,
) {
    let channel = match bot {
        "lead" => "channel:all".to_string(),
        other => format!("channel:@{other}"),
    };
    next_event(notes, "a notice", |e| {
        e.kind == "message.posted" && e.subject == channel && e.data["author_kind"] == "forge"
    })
    .await;
}

/// What Forge said in `bot`'s chat.
async fn said(client: &forge::Client, bot: &str) -> Vec<String> {
    history(client, &format!("@{bot}"))
        .await
        .into_iter()
        .filter(|m| m.author_kind == "forge")
        .map(|m| m.text)
        .collect()
}

/// A template adds qa and ops, each with a setup, beside a bot that waited
/// and then left; they wait, and nothing runs, after a reload or a restart
/// either.
async fn qa_and_ops_wait(
    d: &mut Daemon,
) -> (
    forge::Client,
    tokio::sync::mpsc::UnboundedReceiver<forge_proto::Notification>,
) {
    // A bot that waited, then left the factory, isn't listed or offered.
    d.stop().await;
    d.store()
        .write(1, |tx| forge_store::setups::wait_for(tx, "gone"))
        .await
        .expect("a setup of a bot that left");
    d.boot().await;
    let (client, notes) = d.watcher().await;
    let repo = tempfile::tempdir().expect("a repo");
    let template = [(
        "template.toml".to_string(),
        "[template]\nname = \"retro\"\nauthor = \"Forge\"\nversion = \"1.0.0\"\n\
         description = \"Setups.\"\n"
            .to_string(),
    )];
    let files: Vec<(String, String)> = template
        .into_iter()
        .chain(bot_with_setup("qa"))
        .chain(bot_with_setup("ops"))
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    repository(repo.path(), &files);
    let shown = preview(&client, repo.path()).await;
    let done: TemplateInstalled = client
        .call(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .expect("installed");
    assert_eq!(done.setups, ["ops", "qa"]);

    // Added, they wait; nothing runs, after a reload or a restart either.
    reload(&client).await;
    d.restart().await;
    let (client, notes) = {
        drop(notes);
        d.watcher().await
    };
    assert!(runs(&client).await.is_empty(), "nothing started");
    assert_eq!(
        list(&client).await,
        [
            ("ops".into(), SetupState::Waiting, None),
            ("qa".into(), SetupState::Waiting, None),
        ]
    );

    (client, notes)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_stays_open_until_the_bot_says_it_is_done() {
    let mut d = Daemon::start(vec![FakeTurn::text("What do you test first?")]).await;
    let (client, mut notes) = qa_and_ops_wait(&mut d).await;

    // You start qa's: forged's own run, in qa's chat, told to interview you.
    let run = start(&client, "qa").await.expect("started");
    assert_eq!(
        (run.authorization.as_str(), run.channel.as_str()),
        ("system", "@qa")
    );
    assert_eq!(run.mode, "interactive");
    event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
    let first = told(&d, 0);
    assert!(
        first.contains("Read your `qa-setup` skill with read_skill")
            && first.contains("one question")
            && first.contains("call finish_setup"),
        "{first}"
    );
    assert!(offered_finish(&d, 0));
    // Its run asked a question and ended: the setup is still open, and
    // nothing more is said.
    assert_eq!(
        list(&client).await,
        [
            ("ops".into(), SetupState::Waiting, None),
            ("qa".into(), SetupState::Started, Some(run.number)),
        ]
    );
    assert_eq!(
        said(&client, "qa").await,
        [format!(
            "forge started qa's setup as run #{}: it follows its `qa-setup` skill and asks you \
             one question at a time. Answer it here.",
            run.number
        )]
    );
    // Another bot's setup waits for it.
    let refused = start(&client, "ops").await.expect_err("qa's is open");
    assert!(
        refused
            .message
            .contains("qa's setup is open: answer it in @qa, or put it off with `/setup qa later`"),
        "{refused:?}"
    );

    // Your answer starts its next run, told the setup again; it says done.
    d.fake.push([
        FakeTurn::call("", "finish_setup", &json!({})),
        FakeTurn::text("I learned: the login page comes first."),
    ]);
    let answered = post(&client, "@qa", "The login page.").await;
    let answer = answered.runs[0].number;
    event(&mut notes, "setup.closed", "qa").await;
    event(&mut notes, "run.completed", &format!("run:{answer}")).await;
    let again = told(&d, 1);
    assert!(
        again.contains("Your setup is still open, and this is their answer")
            && again.contains("`qa-setup`"),
        "{again}"
    );
    assert!(offered_finish(&d, 1));
    let result = told(&d, 2);
    assert!(result.contains("Your setup is done"), "{result}");
    assert_eq!(
        said(&client, "qa").await.last().expect("told"),
        &format!(
            "qa's setup is done (run #{answer}). Next: `/setup ops` starts ops's setup when \
             you're ready."
        )
    );
    assert_eq!(
        list(&client).await,
        [
            ("ops".into(), SetupState::Waiting, None),
            ("qa".into(), SetupState::Done, Some(answer)),
        ]
    );

    // Done, a run in its chat is a run like any other: not told, not
    // offered it.
    d.fake.push([FakeTurn::text("Hello.")]);
    let hi = post(&client, "@qa", "Hi.").await.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{hi}")).await;
    assert!(!told(&d, 3).contains("Your setup"), "{}", told(&d, 3));
    assert!(!offered_finish(&d, 3));

    // Done is kept, and the next isn't started: not after a restart either.
    d.restart().await;
    let client = d.client().await;
    assert_eq!(runs(&client).await.len(), 3, "only the ones you started");
    assert_eq!(list(&client).await[1].1, SetupState::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_setup_at_a_time_until_it_is_done_or_put_off() {
    // Its setup asks to run a command: it asks you, as a run you start
    // would, and waits.
    let echo = FakeTurn::call("", "run_command", &json!({ "command": "echo hi" }));
    let d = Daemon::start_with(vec![echo], |f| {
        by_hand(f, "developer");
        by_hand(f, "lead");
    })
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    assert_eq!(
        list(&client).await,
        [
            ("developer".into(), SetupState::Never, None),
            ("lead".into(), SetupState::Never, None),
        ],
        "written by hand, none waits"
    );

    // Two at once: one starts.
    let other = d.client().await;
    let (a, b) = tokio::join!(start(&client, "developer"), start(&other, "lead"));
    let (run, refused) = match (a, b) {
        (Ok(run), Err(e)) | (Err(e), Ok(run)) => (run, e),
        both => panic!("one starts, the other is refused: {both:?}"),
    };
    assert_eq!(refused.code, code::CONFLICT, "{refused:?}");
    let first = run.bot.clone();
    let second = if first == "developer" {
        "lead"
    } else {
        "developer"
    };
    assert!(
        refused
            .message
            .contains(&format!("{first}'s setup is open")),
        "{refused:?}"
    );

    // Its system authorization gives it nothing a chat run lacks; while its
    // run waits, it isn't started again.
    next_ask(&mut notes).await;
    let again = start(&client, &first).await.expect_err("not while it runs");
    assert!(
        again
            .message
            .contains(&format!("{first}'s setup is under way as run #1 (waiting)")),
        "{again:?}"
    );

    // Cancelled, its setup is still open, and its chat says how to go on.
    let _: RunSummary = client
        .call(
            method::RUN_CANCEL,
            RunParams {
                factory: None,
                run: 1,
            },
        )
        .await
        .expect("cancel");
    notice(&mut notes, &first).await;
    assert_eq!(
        said(&client, &first).await.last().expect("told"),
        &format!(
            "{first}'s setup run #1 cancelled. Its setup is still open: answer here, `/setup \
             {first}` starts it again, or `/setup {first} later` puts it off."
        ),
    );
    let refused = start(&client, second).await.expect_err("still open");
    assert!(
        refused
            .message
            .contains(&format!("{first}'s setup is open"))
    );

    // Put off, it waits; the other was written by hand, so none is offered.
    let now = later(&client, &first).await.expect("put off");
    let listed: Vec<(String, SetupState)> =
        now.setups.into_iter().map(|s| (s.bot, s.state)).collect();
    assert!(
        listed.contains(&(first.clone(), SetupState::Waiting)),
        "{listed:?}"
    );
    assert_eq!(
        said(&client, &first).await.last().expect("told"),
        &format!(
            "{first}'s setup is put off: `/setup {first}` starts it again when you're ready. No \
             other bot waits for its setup."
        ),
    );
    let not_open = later(&client, &first).await.expect_err("not open now");
    assert_eq!(not_open.code, code::CONFLICT);

    // The next may start now.
    d.fake.push([FakeTurn::text("Which cards matter most?")]);
    let next = start(&client, second).await.expect("the next starts");
    assert_eq!(next.number, 2);
}

/// The lead's setup is in the chat you share with every bot: your answer
/// there is the lead's unless you name another, whose run is no part of it.
#[tokio::test(flavor = "multi_thread")]
async fn the_leads_setup_is_in_its_chat_and_goes_on_with_what_names_nobody() {
    let d = Daemon::start_with([FakeTurn::text("What matters most?")], |f| {
        by_hand(f, "developer");
        by_hand(f, "lead");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let run = start(&client, "lead").await.expect("started");
    assert_eq!(run.channel, "all");
    event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
    let told_there = history(&client, "all").await;
    assert!(
        told_there
            .iter()
            .any(|m| m.text.starts_with("forge started lead's setup as run #1")),
        "{told_there:?}"
    );
    let refused = start(&client, "developer")
        .await
        .expect_err("one at a time");
    let answer_it = "lead's setup is open: answer it in the factory's chat, or";
    assert!(refused.message.contains(answer_it), "{refused:?}");

    for (n, text, part) in [(1, "@developer hi", false), (2, "The export.", true)] {
        d.fake.push([FakeTurn::text("Noted.")]);
        let answer = post(&client, "all", text).await.runs[0].number;
        event(&mut notes, "run.completed", &format!("run:{answer}")).await;
        assert_eq!(offered_finish(&d, n), part, "{text}");
        assert_eq!(told(&d, n).contains("Your setup is still open"), part);
    }
}

/// `finish_setup` changes nothing outside a run that's part of its bot's
/// open setup: not another bot's, not in another chat, not a card's
/// work, not once it's put off. Only its setup's runs are offered it, or told the setup.
#[tokio::test(flavor = "multi_thread")]
async fn finish_setup_changes_nothing_outside_its_setup() {
    let finish = || {
        [
            FakeTurn::call("", "finish_setup", &json!({})),
            FakeTurn::text("Done."),
        ]
    };
    let d = Daemon::start_with(vec![FakeTurn::text("What first?")], |f| {
        by_hand(f, "developer");
        by_hand(f, "lead");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let run = start(&client, "developer").await.expect("started");
    event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
    let open = |bot: &str| (bot.to_string(), SetupState::Started, Some(run.number));

    // Each says done where it isn't part of an open setup; each request
    // after its first is the call's result.
    let tries = [
        ("@lead", "Are you done?"),
        ("all", "@developer are you done?"),
    ];
    let mut n = 1;
    for (channel, text) in tries {
        d.fake.push(finish());
        let number = post(&client, channel, text).await.runs[0].number;
        event(&mut notes, "run.completed", &format!("run:{number}")).await;
        assert!(!offered_finish(&d, n), "{channel}");
        assert!(!told(&d, n).contains("Your setup"), "{channel}");
        let result = told(&d, n + 1);
        assert!(result.contains("Nothing changed"), "{channel}: {result}");
        assert!(
            list(&client).await.contains(&open("developer")),
            "{channel}"
        );
        n += 2;
    }

    // A card's work for it isn't part of it either.
    d.fake.push(finish());
    let new = json!({ "title": "Fix it", "assignee": { "bot": "developer" } });
    let card: forge_proto::CardInfo = client.call(method::CARD_CREATE, new).await.expect("made");
    let to = json!({ "number": card.number, "version": card.version, "column": "ready" });
    let _: forge_proto::CardInfo = client.call(method::CARD_MOVE, to).await.expect("moved");
    let work = runs(&client).await;
    let work = work
        .iter()
        .find(|r| r.card == Some(card.number))
        .expect("its run");
    assert_eq!(work.channel, "#1");
    event(&mut notes, "run.completed", &format!("run:{}", work.number)).await;
    assert!(!offered_finish(&d, n));
    assert!(!told(&d, n).contains("Your setup"));
    assert!(told(&d, n + 1).contains("Nothing changed"));
    assert!(
        list(&client).await.contains(&open("developer")),
        "a card's run"
    );
    n += 2;

    // Put off, its own chat's runs are runs like any other.
    later(&client, "developer").await.expect("put off");
    d.fake.push(finish());
    let number = post(&client, "@developer", "Are you done?").await.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    assert!(!offered_finish(&d, n));
    assert!(told(&d, n + 1).contains("Nothing changed"));
    let now = list(&client).await;
    assert!(
        now.contains(&("developer".into(), SetupState::Waiting, Some(run.number))),
        "{now:?}"
    );
    let events = crate::harness::events(&client).await;
    assert!(
        !events
            .iter()
            .any(|e| e.kind == "setup.closed" && e.data["state"] == "done")
    );
}

/// A bot that left the factory while its setup was open holds no lock:
/// another bot's starts, and the one that left waits, unlisted.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_left_mid_setup_blocks_no_other() {
    let mut d = Daemon::start_with(vec![FakeTurn::text("What first?")], |f| {
        by_hand(f, "developer");
    })
    .await;
    d.stop().await;
    d.store()
        .write(1, |tx| {
            tx.conn().execute(
                "INSERT INTO setups (bot, state, run_id, added_at, updated_at)
                 VALUES ('gone', 'started', NULL, 1, 1)",
                [],
            )?;
            Ok(())
        })
        .await
        .expect("an open setup of a bot that left");
    d.boot().await;
    let client = d.client().await;
    let run = start(&client, "developer").await.expect("not blocked");
    assert_eq!(run.bot, "developer");
    assert_eq!(
        list(&client).await,
        [("developer".into(), SetupState::Started, Some(run.number))]
    );
    let gone = d.store().read(forge_store::setups::all).await.expect("all");
    assert!(
        gone.iter()
            .any(|s| s.bot == "gone" && s.state == forge_store::setups::State::Waiting),
        "{gone:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_bot_with_a_setup_is_set_up() {
    let d = Daemon::start(vec![]).await;
    let client = d.client().await;
    let none = start(&client, "nobody").await.expect_err("no such bot");
    assert_eq!(none.code, code::NOT_FOUND);
    let no_setup = start(&client, "developer").await.expect_err("it has none");
    assert_eq!(no_setup.code, code::CONFLICT);
    assert!(no_setup.message.contains("has no [setup]"), "{no_setup:?}");
    assert!(list(&client).await.is_empty());
    assert!(runs(&client).await.is_empty());
}
