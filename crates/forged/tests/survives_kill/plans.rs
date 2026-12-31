//! forged killed as you say yes to a project a bot proposes (spec §8.4, ADR
//! 50): the yes, the project, its cards and what starts are written
//! together, so after a restart there's all of it or nothing, and the first
//! card's run is there once. So are the files of a bot it brings (ADR 51),
//! which are on disk before the yes is stored.

use super::{Forged, WAIT, event, post, register_and_link, scripted_model, subscribe};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalResolveParams, ApprovalStatus, GrantScope, RunListParams, RunStatus,
    RunSummary, method,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::timeout;

async fn get(you: &Client, method: &str, params: Value) -> Value {
    you.call(method, params).await.expect("an answer")
}

/// How many projects and cards there are, but for the main project and
/// what's on it.
async fn made(you: &Client) -> (usize, usize) {
    let projects = get(you, method::PROJECT_LIST, json!({})).await;
    let projects = projects.as_array().expect("a list").len() - 1;
    if projects == 0 {
        return (0, 0);
    }
    let board = json!({ "project": "csv-export" });
    let board = get(you, method::BOARD_SHOW, board).await;
    (projects, board["cards"].as_array().expect("cards").len())
}

async fn runs_of_cards(you: &Client) -> Vec<RunSummary> {
    let list = RunListParams {
        factory: None,
        limit: 100,
    };
    let runs = you.call::<_, Vec<RunSummary>>(method::RUN_LIST, list).await;
    let mut runs = runs.expect("the runs");
    runs.retain(|run| run.card.is_some());
    runs
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_a_plan_cut_off_by_a_kill_makes_all_of_it_or_nothing() {
    let card =
        |title: &str, after: Value| json!({ "title": title, "bot": "developer", "after": after });
    let plan = json!({
        "name": "csv-export", "instructions": "Orders as CSV.", "bots": ["developer"],
        "cards": [card("Endpoint", json!([])), card("Button", json!([1]))]
    });
    let mut with_docs = plan.clone();
    with_docs["new_bots"] = json!([{
        "id": "docs", "name": "Docs", "job": "Writes the documentation",
        "instructions": "Step by step.", "like": "qa"
    }]);
    with_docs["bots"] = json!(["developer", "docs"]);
    let mut taken = 0;
    // How long after your yes was sent it's killed; `None`: once it's
    // answered, before what starts can end.
    let kills = [Some(0), Some(1), Some(3), None];
    let alone = kills.map(|after| (&plan, after));
    let more = [Some(0), Some(1), Some(3), Some(6), Some(10), None];
    for (plan, after) in alone
        .into_iter()
        .chain(more.map(|after| (&with_docs, after)))
    {
        let home = tempfile::tempdir().expect("a home");
        let factory = forge_testkit::temp_factory();
        let toml = factory.path().join("bots/lead/bot.toml");
        let text = std::fs::read_to_string(&toml).expect("the lead");
        let text = format!("{text}\n[permissions]\nprojects = \"ask\"\nbots = \"ask\"\n");
        std::fs::write(&toml, text).expect("its rule");
        let turns = vec![
            FakeTurn::call("", "propose_project", plan),
            FakeTurn::text("Done."),
        ];
        let (_model, socket) = scripted_model(home.path(), turns);
        let model = [("FORGE_FAKE_MODEL", &*socket)];
        let forged = Forged::start_with(home.path(), &model).await;
        let mut you = forged.client().await;
        let _project = register_and_link(&you, factory.path()).await;
        let mut notes = subscribe(&mut you).await;
        post(&you, "orders as CSV").await;
        let asked = event(&mut notes, "approval.requested").await;
        assert_eq!(asked.data["kind"], "plan");
        let id = asked.data["id"].as_u64().expect("an ask's id");
        event(&mut notes, "run.completed").await;
        let yes = ApprovalResolveParams {
            factory: None,
            id,
            answer: GrantScope::Once,
            command: None,
            words: None,
        };
        let yes = you.call::<_, ApprovalInfo>(method::APPROVAL_RESOLVE, yes);
        match after {
            Some(after) => {
                let _ = timeout(Duration::from_millis(after), yes).await;
            }
            None => {
                yes.await.expect("taken");
            }
        }
        forged.kill();

        let forged = Forged::start(home.path()).await;
        let you = forged.client().await;
        let ask = get(&you, method::APPROVAL_GET, json!({ "id": id })).await;
        let ask: ApprovalInfo = serde_json::from_value(ask).expect("the ask");
        let (there, runs) = (made(&you).await, runs_of_cards(&you).await);
        // Its bot is there with the project, whole and in force, or not at all.
        let yes_and_docs = ask.status == ApprovalStatus::Approved && *plan == with_docs;
        let folder = factory.path().join("bots/docs");
        let files = ["bot.toml", "system.md"].map(|file| folder.join(file).is_file());
        assert_eq!(files, [yes_and_docs; 2], "{after:?}");
        assert_eq!(folder.exists(), yes_and_docs, "{after:?}");
        let bots = get(&you, method::BOT_LIST, json!({})).await;
        let bots = bots.as_array().expect("a list");
        let docs = bots.iter().any(|bot| bot["id"] == "docs");
        assert_eq!(docs, yes_and_docs, "{after:?}");
        if ask.status != ApprovalStatus::Approved {
            assert!(after.is_some(), "it was answered");
            assert_eq!(ask.status, ApprovalStatus::Pending);
            assert_eq!((there, runs), ((0, 0), Vec::new()));
            continue;
        }
        taken += 1;
        assert_eq!(there, (1, 2), "{after:?}");
        assert_eq!(runs.len(), 1, "{after:?}: {runs:?}");
        // It runs, unless it was cut off at work, which is yours to resume.
        timeout(WAIT, async {
            loop {
                let runs = runs_of_cards(&you).await;
                assert_eq!(runs.len(), 1, "{runs:?}");
                if [RunStatus::Completed, RunStatus::Interrupted].contains(&runs[0].status) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("it runs after the restart");
    }
    assert!(taken > 0, "one was answered at least");
}
