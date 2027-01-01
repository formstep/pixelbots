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
        std::collections::BTreeMap::new(),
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
async fn refused_deletions_of_trusted_definitions_and_policies_block_before_reservation() {
    use forge_core::trust::DiskState;
    use forge_store::factory_files;

    for path in ["bots/developer/bot.toml", "policies/developer.toml"] {
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        let policy = "policies/developer.toml";
        let text = "bots = ['developer']\ncommands = [{rule = 'rm …', mode = 'never'}]\n";
        forge_testkit::write(&host.path, policy, text);
        host.write(1, move |tx| {
            trust_yours(tx, &[(policy.into(), text.into())], &[])
        })
        .await
        .unwrap();
        host.reload(&daemon).await.unwrap();
        let before = read(&host.path, path).unwrap();
        std::fs::remove_file(host.path.join(path)).unwrap();
        host.write(2, move |tx| {
            factory_files::refuse(tx, path, &DiskState::Deleted)
        })
        .await
        .unwrap();
        host.reload(&daemon).await.unwrap();
        assert!(
            host.loaded()
                .unwrap()
                .factory
                .bots
                .contains_key(&Slug::new("developer").unwrap())
        );

        let error = rename(&daemon, params(), Caller::Mac)
            .await
            .unwrap_err()
            .into_rpc();
        assert_eq!(error.code, code::CONFLICT);
        assert!(error.message.contains(path), "{}", error.message);
        assert!(error.message.contains("settle"), "{}", error.message);
        assert!(host.path.join("bots/developer").is_dir());
        assert!(!host.path.join("bots/backend-developer").exists());
        assert!(!host.path.join(path).exists());
        assert!(
            host.store
                .read(renamed_bots::pending)
                .await
                .unwrap()
                .is_none()
        );
        assert!(host.store.read(renamed_bots::all).await.unwrap().is_empty());
        let file = host
            .store
            .read(move |c| factory_files::get(c, path))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(file.trusted.unwrap().content(), before.as_bytes());
        assert_eq!(file.refused, Some(DiskState::Deleted));
    }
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

#[tokio::test]
async fn a_skills_large_data_comes_along_but_no_large_file_is_checked_unread() {
    use forge_core::config::MAX_GUARDED;

    let (_home, _daemon, host) = crate::testing::forged_with_factory().await;
    let planned = || {
        plan(
            &host.path,
            "bots/developer",
            "bots/backend-developer",
            Slug::new("developer").unwrap(),
            Slug::new("backend-developer").unwrap(),
            Vec::new(),
            std::collections::BTreeMap::new(),
        )
    };
    let sized = |path: &str, bytes: u64| {
        let path = host.path.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::File::create(path).unwrap().set_len(bytes).unwrap();
    };
    let data = "skills/fonts/data/index.json";
    sized(data, MAX_GUARDED + 1);
    let plan = planned().unwrap();
    assert!(!plan.files.iter().any(|file| file.path == data));

    // What decides about bots, and what a rename rewrites, keeps its limit.
    for path in ["policies/large.toml", "knowledge/large.md"] {
        sized(path, MAX_GUARDED + 1);
        assert!(planned().is_err(), "{path}");
        std::fs::remove_file(host.path.join(path)).unwrap();
    }
    sized(data, 32 * 1024 * 1024 + 1);
    planned().unwrap_err();
    assert!(host.path.join("bots/developer").is_dir());
}
