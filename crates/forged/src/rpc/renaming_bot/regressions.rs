//! Rename regressions at the captured-plan, trust and recovery boundaries.

use super::*;
use forge_core::permissions::{Grant, Mode};

fn params() -> BotRenameParams {
    BotRenameParams {
        factory: None,
        bot: "developer".into(),
        to: "backend-developer".into(),
    }
}

fn captured(host: &FactoryHost) -> Pending {
    plan(
        &host.path,
        "bots/developer",
        "bots/backend-developer",
        Slug::new("developer").unwrap(),
        Slug::new("backend-developer").unwrap(),
        Vec::new(),
    )
    .unwrap()
}

#[tokio::test]
async fn trust_checks_captured_bytes_even_when_disk_was_restored() {
    let (_home, _daemon, host) = crate::testing::forged_with_factory().await;
    let path = "bots/developer/bot.toml";
    let trusted = read(&host.path, path).unwrap();
    let unseen =
        format!("{trusted}\n[permissions]\ncommands = [{{rule = 'rm …', mode = 'always'}}]\n");
    // The fixture has no permissions section. Capture a valid but untrusted
    // plan, then restore trusted disk bytes before the separate trust check.
    forge_testkit::write(&host.path, path, &unseen);
    let plan = captured(&host);
    forge_testkit::write(&host.path, path, &trusted);
    assert!(trusted_plan(&host, &plan).await.is_err());
    assert!(
        host.store
            .read(renamed_bots::pending)
            .await
            .unwrap()
            .is_none()
    );
    assert!(host.path.join("bots/developer").is_dir());
}

#[tokio::test]
async fn a_prospective_factory_that_cannot_load_changes_nothing() {
    let (_home, daemon, host) = crate::testing::forged_with_factory().await;
    let path = "bots/developer/bot.toml";
    let before = read(&host.path, path).unwrap();
    let text = format!("{before}\n[context]\nsystem_prompt = 'linked.md'\n");
    forge_testkit::write(&host.path, path, &text);
    std::os::unix::fs::symlink(
        host.path.join("bots/developer/system.md"),
        host.path.join("bots/developer/linked.md"),
    )
    .unwrap();
    host.write(1, move |tx| trust_yours(tx, &[(path.into(), text)], &[]))
        .await
        .unwrap();
    host.reload(&daemon).await.unwrap();
    let error = rename(&daemon, params(), Caller::Mac)
        .await
        .unwrap_err()
        .into_rpc();
    assert!(error.message.contains("wouldn't load"), "{}", error.message);
    assert!(host.path.join("bots/developer").is_dir());
    assert!(!host.path.join("bots/backend-developer").exists());
    assert!(
        host.store
            .read(renamed_bots::pending)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn inline_steps_and_skill_names_load_after_rename_and_bare_words_are_reported() {
    let (_home, daemon, host) = crate::testing::forged_with_factory().await;
    let path = "workflows/build.toml";
    let text = "step = [{ key = 'work', kind = 'bot', bot = 'developer', instruction = 'Work' }]\n[workflow]\nid = 'build'\nversion = 1\n";
    forge_testkit::write(&host.path, path, text);
    forge_testkit::write(
        &host.path,
        "skills/developer/SKILL.md",
        "---\nname: developer\ndescription: Developer\n---\nAsk @developer or `developer`. Bare developer and https://developer.apple.com stay.\n",
    );
    host.write(1, |tx| trust_yours(tx, &[(path.into(), text.into())], &[]))
        .await
        .unwrap();
    host.reload(&daemon).await.unwrap();
    let renamed = rename(&daemon, params(), Caller::Mac).await.unwrap();
    let skill = read(&host.path, "skills/developer/SKILL.md").unwrap();
    assert!(skill.contains("name: developer"));
    assert!(skill.contains("@backend-developer or `backend-developer`"));
    assert!(skill.contains("https://developer.apple.com"));
    assert!(
        renamed
            .check
            .iter()
            .any(|s| s.contains("skills/developer/SKILL.md"))
    );
    assert!(
        read(&host.path, path)
            .unwrap()
            .contains("backend-developer")
    );
    host.reload(&daemon).await.unwrap();
}

#[tokio::test]
async fn recovery_refuses_intervening_local_identity_entries() {
    for entry in ["grants", "pin"] {
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        let pending = captured(&host);
        let p = pending.clone();
        host.write(1, move |tx| renamed_bots::begin(tx, &p))
            .await
            .unwrap();
        if entry == "grants" {
            host.local
                .grant(
                    &pending.to,
                    Grant::Command {
                        rule: "git push …".into(),
                        mode: Mode::Always,
                    },
                )
                .unwrap();
        } else {
            crate::models::choice(
                &daemon,
                &format!("{}@{}", host.id, pending.to),
                Some(":model claude opus"),
            )
            .await
            .unwrap();
        }
        finish(&daemon, &host)
            .await
            .expect_err("new identity state is never inherited");
        assert_eq!(
            host.store.read(renamed_bots::pending).await.unwrap(),
            Some(pending)
        );
        assert!(host.store.read(renamed_bots::all).await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn unchanged_guarded_files_are_protected_during_recovery_too() {
    let (_home, daemon, host) = crate::testing::forged_with_factory().await;
    let pending = captured(&host);
    let p = pending.clone();
    host.write(1, move |tx| renamed_bots::begin(tx, &p))
        .await
        .unwrap();
    let path = "bots/lead/bot.toml";
    let before = read(&host.path, path).unwrap();
    forge_testkit::write(
        &host.path,
        path,
        &format!("{before}\n# changed after capture\n"),
    );
    finish(&daemon, &host).await.unwrap_err();
    assert!(
        host.path.join("bots/developer").is_dir(),
        "preflight refuses before a move"
    );
    assert_eq!(
        host.store.read(renamed_bots::pending).await.unwrap(),
        Some(pending)
    );
}
