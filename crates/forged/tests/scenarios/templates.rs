//! Installed templates (spec §13, ADR 21): a template's bots, skills,
//! channels and automations work as the factory's own do, from its folder
//! under `templates/`, but its automations wait for you to switch them on.

use crate::automations::{MANY_LOOKS, commit, project, runs, seen, started, with};
use crate::harness::{
    Daemon, MAC, chat_seen, command, resolve, run_answering, run_to_end, tool_results,
};
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalStatus, Ask, AutomationInfo, AutomationList,
    AutomationSwitch, ChannelChange, ChannelCreateParams, ChannelInfo, ChannelUpdateParams,
    FactoryParams, GrantScope, method,
};
use serde_json::json;
use std::path::Path;
use std::time::Duration;

/// The `retro` template, installed in `factory`: a bot with its own skill,
/// a channel, and an automation that starts it on each commit.
fn install(factory: &Path) {
    let files = [
        (
            "template.toml",
            "[template]\nname = \"retro\"\nauthor = \"Forge\"\nversion = \"1.0.0\"\n\
             description = \"Retros.\"\n",
        ),
        (
            "bots/retro-bot/bot.toml",
            "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n[context]\nskills = [\"retro\"]\n",
        ),
        ("bots/retro-bot/system.md", "Run retros, one a week."),
        (
            "skills/retro/SKILL.md",
            "---\nname: retro\ndescription: How a retro goes.\n---\n# Retro\n\nWhat went well.\n",
        ),
        (
            "channels.toml",
            "[[channel]]\nname = \"retro\"\nmembers = [\"retro-bot\"]\n",
        ),
        (
            "automations/look-back.toml",
            "[automation]\nname = \"look-back\"\n[trigger]\non = \"commit\"\n\
             [action]\nbot = \"retro-bot\"\ninstruction = \"Look back at the commit.\"\n",
        ),
    ];
    for (rel, text) in files {
        forge_testkit::write(factory, &format!("templates/retro/{rel}"), text);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_templates_bot_has_its_own_prompt_and_reads_its_own_skill() {
    let read = FakeTurn::call("", "read_skill", &json!({ "skill": "retro" }));
    let d = Daemon::start_with([read, FakeTurn::text("Done.")], install).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@retro-bot plan one", "completed").await;

    let requests = d.fake.requests();
    let system = &requests[0].messages[0].content;
    assert!(system.contains("Run retros, one a week."), "{system}");
    assert!(system.contains("- `retro`: How a retro goes."), "{system}");
    let read = tool_results(&requests[1].messages);
    assert!(
        read[0].starts_with("templates/retro/skills/retro/SKILL.md:")
            && read[0].contains("What went well."),
        "{read:?}"
    );
}

/// How the automation `name` is switched, as listed.
async fn switched(client: &forge::Client, name: &str) -> AutomationSwitch {
    let list: AutomationList = client
        .call(method::AUTOMATION_LIST, FactoryParams { factory: None })
        .await
        .expect("the automations");
    let found = list.automations.into_iter().find(|a| a.name == name);
    found.expect("the template's automation is listed").switch
}

async fn switch_on(client: &forge::Client, name: &str) {
    let on: AutomationInfo = client
        .call(method::AUTOMATION_ENABLE, json!({ "name": name }))
        .await
        .expect("on");
    assert_eq!(on.switch, AutomationSwitch::On);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_templates_automation_starts_nothing_until_you_switch_it_on() {
    let d = Daemon::start_with([FakeTurn::text("Looked.")], |f| {
        with(MAC, &[])(f);
        install(f);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    assert_eq!(switched(&client, "look-back").await, AutomationSwitch::Off);

    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(
        runs(&client).await.is_empty(),
        "off, a commit starts nothing"
    );
    assert_eq!(switched(&client, "look-back").await, AutomationSwitch::Off);

    switch_on(&client, "look-back").await;
    let sha = commit(dir.path(), "src/lib.rs", "fn three() {}\n");
    let run = started(&client, &mut notes, "look-back").await;
    assert_eq!(run.status.as_str(), "completed", "{run:?}");
    assert!(chat_seen(&d).contains(&sha));
}

async fn waiting(client: &forge::Client) -> Vec<ApprovalInfo> {
    let params = ApprovalListParams {
        factory: None,
        all: false,
        limit: 100,
    };
    client
        .call(method::APPROVAL_LIST, params)
        .await
        .expect("approval.list")
}

#[tokio::test(flavor = "multi_thread")]
async fn what_you_accept_for_a_templates_bot_goes_in_the_templates_files() {
    let new = "---\nname: retro\ndescription: How a retro goes.\n---\n# Retro\n\nWhat to try.\n";
    let propose = FakeTurn::call(
        "",
        "propose_skill_change",
        &json!({ "skill": "retro", "content": new, "reason": "Say what to try next." }),
    );
    let turns = [
        propose,
        FakeTurn::text("Proposed."),
        command("ls"),
        FakeTurn::text("Done."),
    ];
    let d = Daemon::start_with(turns, install).await;
    let dir = tempfile::tempdir().expect("a project folder");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let factory = d.factory_path();
    let template = factory.join("templates/retro");

    run_to_end(&client, &mut notes, "@retro-bot improve", "completed").await;
    let [change] = waiting(&client).await.try_into().expect("one ask");
    let Ask::SkillChange(ask) = &change.ask else {
        panic!("{change:?}");
    };
    assert_eq!(ask.file, "templates/retro/skills/retro/SKILL.md");
    let accepted = resolve(&client, change.id, GrantScope::Once, None).await;
    assert_eq!(accepted.expect("accepted").status, ApprovalStatus::Approved);
    let skill = std::fs::read_to_string(template.join("skills/retro/SKILL.md")).unwrap();
    assert_eq!(skill, new);
    assert!(!factory.join("skills/retro").exists());

    let team = [(GrantScope::Team, None)];
    run_answering(&client, &mut notes, "@retro-bot ls", &team, "completed").await;
    let [proposal] = waiting(&client).await.try_into().expect("one ask");
    let Ask::Proposal(ask) = &proposal.ask else {
        panic!("{proposal:?}");
    };
    assert_eq!(ask.file, "templates/retro/bots/retro-bot/bot.toml");
    resolve(&client, proposal.id, GrantScope::Once, None)
        .await
        .expect("accepted");
    let bot_toml = std::fs::read_to_string(template.join("bots/retro-bot/bot.toml")).unwrap();
    assert!(bot_toml.contains("rule = \"ls\""), "{bot_toml}");
    assert!(!factory.join("bots/retro-bot").exists());
    assert!(
        waiting(&client).await.is_empty(),
        "Forge's write asks nothing"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_templates_schedule_starts_nothing_until_you_switch_it_on() {
    let hourly = "[automation]\nname = \"hourly\"\n[trigger]\non = \"schedule\"\n\
                  cron = \"30 * * * *\"\n[action]\nbot = \"retro-bot\"\ninstruction = \"Look.\"\n";
    let mut d = Daemon::start_with([FakeTurn::text("Looked.")], |f| {
        with(MAC, &[])(f);
        install(f);
        forge_testkit::write(f, "templates/retro/automations/hourly.toml", hourly);
    })
    .await;
    let client = d.client().await;
    tokio::time::sleep(MANY_LOOKS).await;
    d.clock.sleep(Duration::from_secs(5 * 3600));
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty(), "off, it's never due");
    assert_eq!(switched(&client, "hourly").await, AutomationSwitch::Off);

    drop(client);
    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    d.clock.sleep(Duration::from_secs(3600));
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty(), "nor once forged is back");
    assert_eq!(switched(&client, "hourly").await, AutomationSwitch::Off);

    switch_on(&client, "hourly").await;
    d.clock.sleep(Duration::from_secs(3600));
    let run = started(&client, &mut notes, "hourly").await;
    assert_eq!(run.status.as_str(), "completed", "{run:?}");
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(
        runs(&client).await.len(),
        1,
        "none for the hours it was off"
    );
}

/// A template's automation you never switched on that fails by hand
/// isn't switched off: it is off.
#[tokio::test(flavor = "multi_thread")]
async fn one_never_switched_on_that_fails_by_hand_stays_as_it_was() {
    let broken = || FakeTurn::Fail(LlmError::Provider("it broke".into()));
    let d = Daemon::start_with(std::iter::repeat_with(broken).take(5), |f| {
        with(MAC, &[])(f);
        install(f);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    for n in 0..5 {
        let params = json!({ "name": "look-back" });
        let _: serde_json::Value = client
            .call(method::AUTOMATION_RUN_NOW, params)
            .await
            .expect("started by hand");
        let run = started(&client, &mut notes, "look-back").await;
        assert_eq!(run.status.as_str(), "failed", "{n}");
    }
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(switched(&client, "look-back").await, AutomationSwitch::Off);
    let said = crate::harness::history(&client, "@retro-bot").await;
    assert!(
        !said.iter().any(|m| m.text.contains("switched itself off")),
        "{said:#?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_templates_channel_is_changed_in_its_file_and_keeps_its_name() {
    let d = Daemon::start_with(Vec::<FakeTurn>::new(), install).await;
    let client = d.client().await;
    let factory = d.factory_path();
    let ours = std::fs::read_to_string(factory.join("channels.toml")).unwrap();

    let params = ChannelCreateParams {
        factory: None,
        name: "retro".into(),
        bots: vec!["developer".into()],
        instructions: None,
    };
    let refused = client
        .call::<_, ChannelInfo>(method::CHANNEL_CREATE, params)
        .await
        .expect_err("the template has it");
    assert!(
        refused.to_string().contains("#retro already exists"),
        "{refused}"
    );

    let params = ChannelUpdateParams {
        factory: None,
        name: "retro".into(),
        change: ChannelChange::AddBots {
            bots: vec!["developer".into()],
        },
    };
    let changed: ChannelInfo = client
        .call(method::CHANNEL_UPDATE, params)
        .await
        .expect("changed in the template's file");
    assert_eq!(changed.members, ["retro-bot", "developer"]);
    let theirs = factory.join("templates/retro/channels.toml");
    let theirs = std::fs::read_to_string(theirs).unwrap();
    assert!(theirs.contains("\"retro-bot\", \"developer\""), "{theirs}");
    assert_eq!(
        std::fs::read_to_string(factory.join("channels.toml")).unwrap(),
        ours
    );
    crate::harness::reload(&client).await;
    assert!(
        waiting(&client).await.is_empty(),
        "Forge's write is trusted as yours"
    );
}
