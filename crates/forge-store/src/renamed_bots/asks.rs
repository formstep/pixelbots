//! Ask references at rename reservation and transactional admission.

use super::*;
use crate::approvals::{self, NewApproval};
use crate::testing::store;
use forge_core::approval::{Ask, PermissionAsk, Resolution, YesNo};

fn plan() -> Pending {
    Pending {
        bot: Slug::new("developer").unwrap(),
        to: Slug::new("backend-developer").unwrap(),
        folder: "bots/developer".into(),
        new_folder: "bots/backend-developer".into(),
        files: vec![],
        local: Identity::default(),
    }
}

fn permission(value: serde_json::Value) -> Ask {
    Ask::Permission(serde_json::from_value::<PermissionAsk>(value).unwrap())
}

fn asks(bot: &str) -> Vec<Ask> {
    let who = format!("bot:{bot}");
    let mut asks = vec![permission(json!({
        "tool": "create_ready_card", "board": "ready_card", "project": "shop",
        "title": "Work", "assignee": bot, "starts": "workflow build",
        "rules": ["board.ready_card"]
    }))];
    for (was, now) in [(Some(&who), None), (None, Some(&who))] {
        asks.push(permission(json!({
            "tool": "edit_card", "board": "edit_card", "editing": {
                "number": 1, "version": 1, "project": "shop", "title": "Work",
                "assignee": {"was": was, "now": now}
            }, "rules": ["board.edit_card"]
        })));
    }
    for (was, now) in [(vec![bot], vec!["qa"]), (vec!["qa"], vec![bot])] {
        asks.push(Ask::ProjectChange(Box::new(
            serde_json::from_value(json!({
                "by": "qa", "project": "shop", "tainted": false,
                "bots": { "was": was, "now": now }
            }))
            .unwrap(),
        )));
    }
    asks
}

fn ask(tx: &mut Tx<'_>, ask: &Ask) -> Result<approvals::Approval> {
    approvals::ask(
        tx,
        NewApproval {
            ask,
            run_id: None,
            call_key: None,
            requested_by: "qa",
            channel: Some("all"),
        },
    )
}

fn project_file(bot: &str) -> Ask {
    permission(json!({
        "tool": "write_file", "file_op": "write", "path": format!("bots/{bot}/bot.toml"),
        "rules": ["files.write"]
    }))
}

#[tokio::test]
async fn ready_edit_assignees_and_project_membership_block_renaming_until_answered() {
    let (_dir, store) = store().await;
    store
        .write(1, |tx| {
            for about in asks("developer") {
                let approval = ask(tx, &about)?;
                let error = begin(tx, &plan()).unwrap_err();
                assert!(matches!(error, StoreError::Conflict(_)), "{error}");
                assert!(error.to_string().contains("ask open"), "{error}");
                assert!(pending(tx.conn())?.is_none());
                assert_eq!(
                    deleted_bots::in_the_way(tx.conn(), &plan().bot, &plan().folder)?,
                    Some(deleted_bots::InTheWay::Asks { id: approval.id })
                );
                approvals::answer(tx, approval.id, &Resolution::yes_no(YesNo::No), "you")?;
            }
            begin(tx, &plan())?;
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn stale_ready_edit_and_project_change_asks_are_refused_during_and_after_renaming() {
    let (_dir, store) = store().await;
    store
        .write(1, |tx| {
            begin(tx, &plan())?;
            for bot in ["developer", "backend-developer"] {
                for about in asks(bot) {
                    let error = ask(tx, &about).unwrap_err();
                    assert!(matches!(error, StoreError::Conflict(_)), "{error}");
                    assert!(
                        error.to_string().contains("rename is unfinished"),
                        "{error}"
                    );
                }
            }
            finish(tx, &plan())?;
            for about in asks("developer") {
                let error = ask(tx, &about).unwrap_err();
                assert!(matches!(error, StoreError::Conflict(_)), "{error}");
                assert!(
                    error.to_string().contains("now called `backend-developer`"),
                    "{error}"
                );
            }
            for about in asks("backend-developer") {
                ask(tx, &about)?;
            }
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn project_file_paths_never_reserve_factory_identities() {
    let (_dir, store) = store().await;
    store
        .write(1, |tx| {
            ask(tx, &project_file("developer"))?;
            assert_eq!(
                deleted_bots::in_the_way(tx.conn(), &plan().bot, &plan().folder)?,
                None
            );
            begin(tx, &plan())?;
            for bot in ["developer", "backend-developer"] {
                ask(tx, &project_file(bot))?;
            }
            finish(tx, &plan())?;
            ask(tx, &project_file("developer"))?;
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn factory_file_asks_block_renaming_and_stale_admission() {
    use forge_core::approval::{TrustAsk, TrustChange};
    use forge_core::trust::DiskState;
    let (_dir, store) = store().await;
    store
        .write(1, |tx| {
            let factory_file = |bot| {
                Ask::Trust(TrustAsk {
                    path: format!("bots/{bot}/bot.toml"),
                    change: TrustChange::Deleted,
                    sha256: DiskState::Deleted,
                })
            };
            let approval = ask(tx, &factory_file("developer"))?;
            assert!(begin(tx, &plan()).is_err());
            approvals::answer(tx, approval.id, &Resolution::yes_no(YesNo::No), "you")?;
            begin(tx, &plan())?;
            for bot in ["developer", "backend-developer"] {
                let error = ask(tx, &factory_file(bot)).unwrap_err();
                assert!(matches!(error, StoreError::Conflict(_)), "{error}");
                assert!(
                    error.to_string().contains("rename is unfinished"),
                    "{error}"
                );
            }
            finish(tx, &plan())?;
            let error = ask(tx, &factory_file("developer")).unwrap_err();
            assert!(
                error.to_string().contains("now called `backend-developer`"),
                "{error}"
            );
            ask(tx, &factory_file("backend-developer"))?;
            Ok(())
        })
        .await
        .unwrap();
}
