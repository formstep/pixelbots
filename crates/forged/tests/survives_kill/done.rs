//! forged killed as you say a card is done (spec §10.1): the yes, the move
//! to Done and what it starts are written together, so after a restart all
//! of it is so or none, and what it started runs, once.

use super::{Forged, WAIT, event, register_and_link, subscribe};
use forge::Client;
use forge_proto::{
    ApprovalInfo, ApprovalParams, ApprovalResolveParams, ApprovalStatus, CardColumn, CardDetail,
    CardInfo, GrantScope, RunListParams, RunStatus, RunSummary, method,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::timeout;

/// developer's card on `app`'s board, with `more` said of it.
async fn make(you: &Client, title: &str, mut more: Value) {
    more["project"] = "app".into();
    more["title"] = title.into();
    more["column"] = "ready".into();
    more["assignee"] = json!({ "bot": "developer" });
    let made = you.call::<_, CardInfo>(method::CARD_CREATE, more).await;
    made.expect("a card");
}

async fn card(you: &Client, number: u64) -> CardInfo {
    let shown = you.call::<_, CardDetail>(method::CARD_SHOW, json!({ "number": number }));
    shown.await.expect("the card").card
}

/// The runs of card `number`.
async fn runs_of(you: &Client, number: u64) -> Vec<RunSummary> {
    let list = RunListParams {
        factory: None,
        limit: 100,
    };
    let runs = you.call::<_, Vec<RunSummary>>(method::RUN_LIST, list).await;
    let mut runs = runs.expect("the runs");
    runs.retain(|run| run.card == Some(number));
    runs
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_cut_off_by_a_kill_is_all_done_or_not_at_all() {
    let mut taken = 0;
    // How long after your yes was sent it's killed; `None`: once it's
    // answered, before what starts can end.
    for after in [Some(0), Some(1), Some(3), None] {
        let home = tempfile::tempdir().expect("a home");
        let factory = forge_testkit::temp_factory();
        let forged = Forged::start(home.path()).await;
        let mut you = forged.client().await;
        let _project = register_and_link(&you, factory.path()).await;
        let mut notes = subscribe(&mut you).await;
        make(&you, "Export CSV", json!({})).await;
        make(&you, "Import CSV", json!({ "blocked_by": [1] })).await;
        let asked = event(&mut notes, "approval.requested").await;
        assert_eq!(asked.data["kind"], "done");
        let id = asked.data["id"].as_u64().expect("an ask's id");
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
        let get = ApprovalParams { factory: None, id };
        let ask = you.call::<_, ApprovalInfo>(method::APPROVAL_GET, get).await;
        let ask = ask.expect("the ask");
        let (first, next) = (card(&you, 1).await, runs_of(&you, 2).await);
        if ask.status != ApprovalStatus::Approved {
            assert!(after.is_some(), "it was answered");
            assert_eq!(ask.status, ApprovalStatus::Pending);
            assert_eq!(first.column, CardColumn::InProgress);
            assert_eq!(next, []);
            continue;
        }
        taken += 1;
        assert_eq!(first.column, CardColumn::Done, "{after:?}");
        assert_eq!(next.len(), 1, "{after:?}: {next:?}");
        // It runs, unless it was cut off at work, which is yours to resume.
        timeout(WAIT, async {
            loop {
                let next = runs_of(&you, 2).await;
                assert_eq!(next.len(), 1, "{next:?}");
                if [RunStatus::Completed, RunStatus::Interrupted].contains(&next[0].status) {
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
