//! forged killed while a bot is deleted (ADR 71): it's there whole or it's
//! gone, and its folder goes once forged is back, with nothing to ask you.

use super::copies::until;
use super::{Forged, event, register_and_link, scripted_model, subscribe};
use forge_proto::{ApprovalInfo, BotInfo, method};
use serde_json::{Value, json};

/// How many files its folder has, so that removing it takes a while.
const FILES: usize = 2000;

#[tokio::test(flavor = "multi_thread")]
async fn a_bots_delete_a_kill_cut_off_is_whole_or_not_at_all() {
    let mut gone = 0;
    for point in [
        "asked",
        "deleted",
        "its folder half gone",
        "its folder gone",
    ] {
        let home = tempfile::tempdir().expect("a home");
        let factory = forge_testkit::temp_factory();
        let (_fake, socket) = scripted_model(home.path(), Vec::new());
        let vars = [("FORGE_FAKE_MODEL", socket.as_str())];
        let forged = Forged::start_with(home.path(), &vars).await;
        let mut you = forged.client().await;
        let _folder = register_and_link(&you, factory.path()).await;
        let its = factory.path().join("bots/developer");
        for n in 0..FILES {
            forge_testkit::write(&its, &format!("notes/{n}.md"), "a line\n");
        }
        let card = json!({ "title": "Export", "assignee": { "bot": "developer" } });
        let _: Value = you.call(method::CARD_CREATE, card).await.expect("a card");
        let mut notes = subscribe(&mut you).await;

        let delete = json!({ "bot": "developer" });
        let client = forged.client().await;
        let params = delete.clone();
        let deleting = tokio::spawn(async move {
            let _ = client.call::<_, Value>(method::BOT_DELETE, params).await;
        });
        match point {
            "asked" => tokio::task::yield_now().await,
            "deleted" => {
                event(&mut notes, "bot.deleted").await;
            }
            "its folder half gone" => {
                let left = || std::fs::read_dir(its.join("notes")).map_or(0, Iterator::count);
                until(point, || left() < FILES).await;
            }
            _ => until(point, || !its.exists()).await,
        }
        forged.kill();
        let _ = deleting.await;

        let forged = Forged::start_with(home.path(), &vars).await;
        let you = forged.client().await;
        let bots = you.call::<_, Vec<BotInfo>>(method::BOT_LIST, json!({}));
        let is_there = bots
            .await
            .expect("listed")
            .iter()
            .any(|b| b.id == "developer");
        let card: Value = you
            .call(method::CARD_SHOW, json!({ "number": 1 }))
            .await
            .expect("it's there");
        let has_it = !card["card"]["assignee"].is_null();
        assert_eq!(has_it, is_there, "{point}: its card as itself");
        if is_there {
            assert_eq!(point, "asked", "it was gone already");
            let notes = std::fs::read_dir(its.join("notes")).expect("its folder");
            assert_eq!(notes.count(), FILES, "whole");
            let again = you.call::<_, Value>(method::BOT_DELETE, delete);
            again.await.expect("deleted now");
        }
        gone += usize::from(!is_there);
        assert!(!its.exists(), "{point}: its folder stays");
        assert!(factory.path().join("bots/lead").is_dir());
        let asks = you.call::<_, Vec<ApprovalInfo>>(method::APPROVAL_LIST, json!({ "limit": 9 }));
        assert_eq!(asks.await.expect("the asks"), [], "{point}");
    }
    assert!(gone >= 3, "it was cut off after it was gone");
}
