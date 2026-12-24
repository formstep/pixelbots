//! Automations you switch off, pause or start yourself (spec §9.1).

use crate::automations::{MANY_LOOKS, REVIEW, commit, name_host, project, seen, started, with};
use crate::harness::{self, Daemon, MAC, history, next_event, runs};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    AutomationFire, AutomationInfo, AutomationList, AutomationStarted, AutomationSwitch,
    AutomationsPaused, FactoryParams, FireOutcome, UsageSummary, method,
};
use serde_json::json;

async fn listed(client: &Client) -> AutomationList {
    let params = FactoryParams { factory: None };
    client
        .call(method::AUTOMATION_LIST, params)
        .await
        .expect("the automations")
}

/// Start `name` by hand.
async fn by_hand(client: &Client, name: &str) -> Result<AutomationStarted, String> {
    let params = json!({ "name": name });
    let run = client.call(method::AUTOMATION_RUN_NOW, params).await;
    run.map_err(|e| e.to_string())
}

#[tokio::test(flavor = "multi_thread")]
async fn you_switch_automations_off_pause_them_and_start_one_by_hand() {
    let nightly = "[trigger]\non = \"schedule\"\ncron = \"0 2 * * *\"\n\n[action]\n\
                   bot = \"developer\"\ninstruction = \"Run the suite.\"\n";
    let files = [("review", REVIEW), ("nightly", nightly)];
    let d = Daemon::start_with(
        std::iter::repeat_with(|| FakeTurn::text("Fine.")).take(10),
        with(MAC, &files),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;

    let list = listed(&client).await;
    assert!(list.here, "{list:?}");
    let [on_schedule, review] = list.automations.as_slice() else {
        panic!("{list:?}");
    };
    assert_eq!(review.when, "on a commit to any branch");
    assert_eq!((review.switch, &review.last), (AutomationSwitch::On, &None));
    assert!(review.next_ms.is_none() && on_schedule.next_ms.is_some());

    // Off, a commit starts nothing, then or once it's on again; by hand it
    // starts all the same.
    let name = json!({ "name": "review" });
    let off: AutomationInfo = client
        .call(method::AUTOMATION_DISABLE, name.clone())
        .await
        .expect("off");
    assert_eq!(off.switch, AutomationSwitch::Off);
    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    tokio::time::sleep(MANY_LOOKS).await;
    let on: AutomationInfo = client
        .call(method::AUTOMATION_ENABLE, name.clone())
        .await
        .expect("on");
    assert_eq!(on.switch, AutomationSwitch::On);
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty());
    by_hand(&client, "review").await.expect("a run");
    let run = started(&client, &mut notes, "review").await;
    let seen = harness::chat_seen(&d);
    assert!(seen.contains("you started it by hand"), "{seen}");
    let used: UsageSummary = client
        .call(method::USAGE_SUMMARY, FactoryParams { factory: None })
        .await
        .expect("what was used");
    let by: Vec<_> = used.by_start.iter().map(|by| by.name.as_deref()).collect();
    assert_eq!((used.today.runs, by), (1, vec![Some("review")]), "{used:?}");
    assert!(used.today.tokens > 0, "{used:?}");
    let params = json!({ "name": "review", "limit": 5 });
    let history: Vec<AutomationFire> = client
        .call(method::AUTOMATION_HISTORY, params)
        .await
        .expect("what happened to it");
    assert_eq!(history.len(), 1, "{history:?}");
    assert_eq!(
        (history[0].event.as_str(), history[0].run.map(|r| r.number)),
        ("by hand", Some(run.number))
    );
    assert_eq!(history[0].outcome, FireOutcome::Started);

    // Paused, nothing starts: not by itself, not by hand, not later.
    let none = FactoryParams { factory: None };
    let paused: AutomationsPaused = client
        .call(method::AUTOMATION_PAUSE_ALL, none.clone())
        .await
        .expect("paused");
    assert_eq!(paused.under_way, [0; 0]);
    let list = listed(&client).await;
    assert!(list.paused_at_ms.is_some());
    assert!(list.automations.iter().all(|a| a.next_ms.is_none()));
    commit(dir.path(), "src/lib.rs", "fn three() {}\n");
    let refused = by_hand(&client, "review").await.expect_err("paused");
    assert!(refused.contains("resume-all"), "{refused}");
    tokio::time::sleep(MANY_LOOKS).await;
    let () = client
        .call(method::AUTOMATION_RESUME_ALL, none)
        .await
        .expect("resumed");
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), 1);
    let sha = commit(dir.path(), "src/lib.rs", "fn four() {}\n");
    started(&client, &mut notes, "review").await;
    assert!(harness::chat_seen(&d).contains(&sha));

    let unknown = by_hand(&client, "revue").await.expect_err("no such one");
    assert!(unknown.contains("no automation `revue`"), "{unknown}");
}

/// On a Mac that doesn't run them you see them, but start none.
#[tokio::test(flavor = "multi_thread")]
async fn a_mac_that_isnt_the_host_starts_none_by_hand_either() {
    for (host, why) in [
        ("another-mac", "run on another-mac"),
        ("", "no Mac runs the factory's automations"),
    ] {
        let d = Daemon::start_with([FakeTurn::text("Fine.")], |factory| {
            if !host.is_empty() {
                name_host(factory, host);
            }
            let text = format!("[automation]\nname = \"review\"\n\n{REVIEW}");
            forge_testkit::write(factory, "automations/review.toml", &text);
        })
        .await;
        let client = d.client().await;
        let list = listed(&client).await;
        assert!(!list.here && list.automations.len() == 1, "{list:?}");
        assert_eq!(list.this_mac.as_deref(), Some(MAC));
        let refused = by_hand(&client, "review").await.expect_err(why);
        assert!(refused.contains(why), "{refused}");
        assert!(runs(&client).await.is_empty());
    }
}

/// Over the factory's tokens of the day nothing starts by itself, whoever
/// used them.
#[tokio::test(flavor = "multi_thread")]
async fn automations_stop_when_the_factory_used_its_tokens_of_the_day() {
    let d = Daemon::start_with(
        [FakeTurn::text("Hi."), FakeTurn::text("Fine.")],
        |factory| {
            let toml = format!(
                "{}\n[budgets]\ndaily_tokens = 1\n\n[automations]\nhost = \"{MAC}\"\n",
                forge_testkit::FORGE_TOML
            );
            forge_testkit::write(factory, "forge.toml", &toml);
            let text = format!("[automation]\nname = \"review\"\n\n{REVIEW}");
            forge_testkit::write(factory, "automations/review.toml", &text);
        },
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer hi").await;
    next_event(&mut notes, "your run's end", |e| e.kind == "run.completed").await;

    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    let fired = next_event(&mut notes, "a fire", |e| e.kind == "automation.fired").await;
    assert_eq!(fired.data["outcome"], "factory_over_budget");
    let refused = by_hand(&client, "review").await.expect_err("over budget");
    assert!(refused.contains("daily_tokens"), "{refused}");
    assert_eq!(runs(&client).await.len(), 1, "yours alone");
    let said = history(&client, "@developer").await;
    assert!(
        said.iter().any(|m| m.text.contains("forge.toml")),
        "{said:#?}"
    );
}
