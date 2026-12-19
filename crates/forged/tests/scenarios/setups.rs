//! Setup runs (spec §6.3, ADR 23): a bot added with a setup waits for it
//! until you start it, one at a time; when one ends, its chat is told which
//! is next, and nothing starts it.

use crate::harness::{Daemon, event, history, next_ask, run_detail};
use crate::installing::{install, preview, repository, rpc};
use forge_llm::FakeTurn;
use forge_proto::{
    FactoryParams, RunParams, RunSummary, SetupInfo, SetupList, SetupListParams, SetupStartParams,
    SetupStarted, SetupState, TemplateInstalled, code, method,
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
fn by_hand(factory: &Path, bot: &str) {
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

async fn start(client: &forge::Client, bot: &str) -> Result<RunSummary, forge_proto::RpcError> {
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

async fn runs(client: &forge::Client) -> Vec<RunSummary> {
    client
        .call(method::RUN_LIST, json!({ "limit": 50 }))
        .await
        .expect("run.list")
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

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_starts_only_when_you_start_it_and_offers_the_next() {
    let mut d = Daemon::start(vec![FakeTurn::text("What do you test first?")]).await;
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
    let _: forge_proto::FactorySummary = client
        .call(method::FACTORY_RELOAD, FactoryParams { factory: None })
        .await
        .expect("reload");
    d.restart().await;
    let (client, mut notes) = {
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

    // You start qa's: forged's own run, in qa's chat, told to interview you.
    let run = start(&client, "qa").await.expect("started");
    assert_eq!(
        (run.authorization.as_str(), run.channel.as_str()),
        ("system", "@qa")
    );
    assert_eq!(run.mode, "interactive");
    event(&mut notes, "setup.ended", "qa").await;
    assert_eq!(
        run_detail(&client, run.number).await.run.status.as_str(),
        "completed"
    );
    let asked = d.fake.requests()[0].messages.clone();
    let told = asked.last().expect("its task").content.clone();
    assert!(
        told.contains("Read your `qa-setup` skill with read_skill")
            && told.contains("one question"),
        "{told}"
    );
    assert_eq!(
        said(&client, "qa").await,
        [
            format!(
                "forge started qa's setup as run #{}: it follows its `qa-setup` skill and asks \
                 you one question at a time. Answer it here.",
                run.number
            ),
            format!(
                "qa's setup run #{} finished. Next: `/setup ops` starts ops's setup when you're \
                 ready.",
                run.number
            ),
        ]
    );
    assert_eq!(
        list(&client).await,
        [
            ("ops".into(), SetupState::Waiting, None),
            ("qa".into(), SetupState::Done, Some(run.number)),
        ]
    );

    // Done is kept, and the next isn't started: not after a restart either.
    d.restart().await;
    let client = d.client().await;
    assert_eq!(runs(&client).await.len(), 1, "only the one you started");
    assert_eq!(list(&client).await[1].1, SetupState::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_setup_at_a_time_and_one_that_ends_early_waits_again() {
    // Its setup asks to run a command: it asks you, as a run you start
    // would, and waits.
    let echo = FakeTurn::call("", "run_command", &json!({ "command": "echo hi" }));
    let d = Daemon::start_with(vec![echo], |f| {
        by_hand(f, "developer");
        by_hand(f, "product-owner");
    })
    .await;
    let project = tempfile::tempdir().expect("a project folder");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    assert_eq!(
        list(&client).await,
        [
            ("developer".into(), SetupState::Never, None),
            ("product-owner".into(), SetupState::Never, None),
        ],
        "written by hand, none waits"
    );

    // Two at once: one starts.
    let other = d.client().await;
    let (a, b) = tokio::join!(start(&client, "developer"), start(&other, "product-owner"));
    let (run, refused) = match (a, b) {
        (Ok(run), Err(e)) | (Err(e), Ok(run)) => (run, e),
        both => panic!("one starts, the other is refused: {both:?}"),
    };
    assert_eq!(refused.code, code::CONFLICT, "{refused:?}");
    let first = run.bot.clone();
    let second = if first == "developer" {
        "product-owner"
    } else {
        "developer"
    };
    assert!(
        refused
            .message
            .contains(&format!("{first}'s setup is under way as run #1")),
        "{refused:?}"
    );

    // Its system authorization gives it nothing a chat run lacks.
    next_ask(&mut notes).await;
    let refused = start(&client, second).await.expect_err("one at a time");
    assert!(refused.message.contains("(waiting)"), "{refused:?}");
    let again = start(&client, &first).await.expect_err("nor itself again");
    assert_eq!(again.code, code::CONFLICT);

    // Cancelled, it waits again, and says how to start it.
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
    event(&mut notes, "setup.ended", &first).await;
    // The other was written by hand, so none is offered next.
    let told = said(&client, &first).await;
    assert_eq!(
        told.last().expect("told"),
        &format!(
            "{first}'s setup run #1 cancelled, so its setup waits again: `/setup {first}` starts \
             it again. No other bot waits for its setup."
        ),
    );
    let now = list(&client).await;
    assert!(
        now.contains(&(first.clone(), SetupState::Waiting, Some(1))),
        "{now:?}"
    );

    // The next may start now.
    d.fake.push([FakeTurn::text("Which cards matter most?")]);
    let next = start(&client, second).await.expect("the next starts");
    assert_eq!(next.number, 2);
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
