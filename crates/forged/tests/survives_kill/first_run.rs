//! forged killed as you answer whether a new factory's lead may read your
//! code (spec §13.1): your answer and the lead's first run are written
//! together, so after a restart the ask still waits and nothing has run, or
//! the run is there once and may read what you said it may.

use super::{Forged, WAIT, scripted_model};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalResolveParams, GrantScope, RunListParams, RunStatus, RunSummary, method,
};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use tokio::time::timeout;

async fn asks(you: &Client) -> Vec<ApprovalInfo> {
    let asks = you.call(method::APPROVAL_LIST, json!({})).await;
    asks.expect("the asks")
}

async fn runs(you: &Client) -> Vec<RunSummary> {
    let all = RunListParams {
        factory: None,
        limit: 100,
    };
    you.call(method::RUN_LIST, all).await.expect("the runs")
}

async fn answer(you: &Client, id: u64, answer: GrantScope) -> Result<ApprovalInfo, String> {
    let answer = ApprovalResolveParams {
        factory: None,
        id,
        answer,
        command: None,
        words: None,
    };
    let taken = you.call(method::APPROVAL_RESOLVE, answer).await;
    taken.map_err(|e| e.to_string())
}

/// How many rules this Mac keeps for the lead.
fn kept(home: &Path) -> usize {
    let local = home.join("factories/shop/local.toml");
    let text = std::fs::read_to_string(local).expect("local.toml");
    text.matches("[[grants.lead]]").count()
}

/// The lead's first run once it's over, taken up again if the kill cut it off.
async fn first_run_ends(you: &Client) {
    let ends = async {
        loop {
            let [run] = <[_; 1]>::try_from(runs(you).await).expect("one run");
            match run.status {
                RunStatus::Completed => return,
                RunStatus::Interrupted => {
                    let resume = json!({ "run": run.number });
                    let _: Value = you.call(method::RUN_RESUME, resume).await.expect("resumed");
                }
                _ => {}
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(WAIT, ends).await.expect("the first run ends");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_cut_off_by_a_kill_starts_the_lead_once_with_what_it_may_or_still_waits() {
    let mut taken = 0;
    // How long after your answer was sent it's killed; `None`: once it's kept.
    let kills = [Some(0), Some(1), Some(3), Some(6), Some(10), None];
    for (said, rules) in [(GrantScope::Once, 2), (GrantScope::Deny, 0)] {
        for after in kills {
            let home = tempfile::tempdir().expect("a home");
            let code = tempfile::tempdir().expect("a folder");
            forge_testkit::write(code.path(), "README.md", "# Shop\n");
            let turns = vec![FakeTurn::text("What do you want?"); 3];
            let (_model, socket) = scripted_model(home.path(), turns);
            let model = [("FORGE_FAKE_MODEL", &*socket)];
            let forged = Forged::start_with(home.path(), &model).await;
            let you = forged.client().await;
            let new = json!({
                "id": "shop", "name": "Shop", "path": home.path().join("shop"),
                "folder": { "name": "shop", "path": code.path() }
            });
            let _: Value = you.call(method::FACTORY_INIT, new).await.expect("made");
            let id = asks(&you).await[0].id;
            match after {
                Some(after) => {
                    let _ = timeout(Duration::from_millis(after), answer(&you, id, said)).await;
                }
                None => {
                    answer(&you, id, said).await.expect("taken");
                }
            }
            forged.kill();

            let forged = Forged::start_with(home.path(), &model).await;
            let you = forged.client().await;
            if asks(&you).await.is_empty() {
                taken += 1;
            } else {
                assert!(runs(&you).await.is_empty(), "{after:?}: nothing ran");
                assert_eq!(kept(home.path()), 0, "{after:?}");
                answer(&you, id, said).await.expect("it still waits");
            }
            first_run_ends(&you).await;
            assert_eq!(kept(home.path()), rules, "{said:?}, {after:?}");
        }
    }
    assert!(taken >= 2, "the kept answers at least");
}
