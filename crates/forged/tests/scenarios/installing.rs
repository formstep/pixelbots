//! Installing a template (spec §13.2, ADR 21): a commit of a repository is
//! read and shown in full, nothing written; then installed as you saw it,
//! uncommitted, its guarded files trusted and its automations off.

use crate::harness::{Daemon, git};
use crate::templates::{RETRO, switched, waiting};
use forge_core::automation::Switch;
use forge_core::template::ForgeLock;
use forge_proto::{
    Ask, AutomationSwitch, BotInfo, FactoryParams, TemplateInfo, TemplateInstallParams,
    TemplateInstalled, TemplateListParams, TemplatePreview, TemplatePreviewParams, code, method,
};
use std::path::Path;

/// A repository with `files` committed in its folder `retro`; its commit.
fn repository(dir: &Path, files: &[(&str, &str)]) -> String {
    if !dir.join(".git").exists() {
        git(dir, &["init", "-q"]);
    }
    for (rel, text) in files {
        forge_testkit::write(dir, &format!("retro/{rel}"), text);
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "retro"]);
    git(dir, &["rev-parse", "HEAD"])
}

async fn preview(client: &forge::Client, repo: &Path) -> TemplatePreview {
    client
        .call(method::TEMPLATE_PREVIEW, params(repo))
        .await
        .expect("a preview")
}

fn params(repo: &Path) -> TemplatePreviewParams {
    TemplatePreviewParams {
        factory: None,
        url: repo.display().to_string(),
        folder: "retro".into(),
        at: None,
    }
}

fn install(repo: &Path, shown: &TemplatePreview) -> TemplateInstallParams {
    TemplateInstallParams {
        factory: None,
        url: repo.display().to_string(),
        folder: "retro".into(),
        commit: shown.commit.clone(),
        digest: shown.digest.clone(),
    }
}

/// Nothing a preview read or tried is left in Forge's data.
fn nothing_left(d: &Daemon) {
    let data = d.socket().parent().expect("Forge's data");
    for left in ["template-fetches", "template-tries"] {
        let empty = std::fs::read_dir(data.join(left)).map_or(true, |mut e| e.next().is_none());
        assert!(empty, "{left} keeps what it read");
    }
}

/// forged's refusal, which a failed call must be.
fn rpc(e: forge::ClientError) -> forge_proto::RpcError {
    match e {
        forge::ClientError::Rpc(e) => e,
        other => panic!("not refused by forged: {other}"),
    }
}

/// Nothing of a template is in the factory.
fn none_written(factory: &Path) {
    assert!(!factory.join("templates").exists(), "templates/ written");
    assert!(!factory.join("forge.lock").exists(), "forge.lock written");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_template_is_shown_in_full_then_installed_as_you_saw_it() {
    let repo = tempfile::tempdir().unwrap();
    let commit = repository(repo.path(), RETRO);
    let d = Daemon::start([]).await;
    let client = d.client().await;

    let shown = preview(&client, repo.path()).await;
    assert_eq!(shown.refused, Vec::<String>::new());
    assert_eq!(
        (shown.name.as_str(), shown.commit.as_str()),
        ("retro", commit.as_str())
    );
    assert_eq!(shown.bots.len(), 1);
    assert_eq!(
        (shown.bots[0].id.as_str(), shown.bots[0].name.as_str()),
        ("retro-bot", "Retro bot")
    );
    assert_eq!(shown.channels, ["retro"]);
    assert_eq!(shown.skills, ["retro"]);
    assert_eq!(shown.automations, ["look-back"]);
    assert_eq!(shown.files.len(), RETRO.len());
    let system = shown
        .files
        .iter()
        .find(|f| f.path == "bots/retro-bot/system.md");
    assert_eq!(system.expect("shown").text, "Run retros, one a week.");
    none_written(d.factory_path());
    nothing_left(&d);

    let installed: TemplateInstalled = client
        .call(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .expect("installed");
    assert_eq!(installed.switched_off, ["look-back"]);
    assert!(installed.files.contains(&"forge.lock".to_string()));
    let factory = d.factory_path();
    for (rel, text) in RETRO {
        let written = std::fs::read_to_string(factory.join("templates/retro").join(rel));
        assert_eq!(written.expect("written"), *text, "{rel}");
    }
    let lock = std::fs::read_to_string(factory.join("forge.lock")).unwrap();
    let lock = ForgeLock::parse(&lock).expect("a lock");
    let pinned = lock.get("retro").expect("pinned");
    assert_eq!(
        (pinned.commit.as_str(), pinned.folder.as_str()),
        (commit.as_str(), "retro")
    );
    assert_eq!(pinned.files.len(), RETRO.len());

    // In force at once: the bot is there, its automation off, and nothing
    // it wrote waits for you to trust it.
    let bots: Vec<BotInfo> = client
        .call(method::BOT_LIST, FactoryParams { factory: None })
        .await
        .expect("bot.list");
    assert!(bots.iter().any(|b| b.id == "retro-bot"), "{bots:?}");
    assert_eq!(switched(&client, "look-back").await, AutomationSwitch::Off);
    let asks = waiting(&client).await;
    assert!(
        !asks.iter().any(|a| matches!(a.ask, Ask::Trust(_))),
        "{asks:?}"
    );
    let listed: Vec<TemplateInfo> = client
        .call(method::TEMPLATE_LIST, TemplateListParams { factory: None })
        .await
        .expect("template.list");
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].name.as_str(), listed[0].commit.as_str()),
        ("retro", commit.as_str())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_commit_and_files_you_saw_are_installed() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;

    let mut other = install(repo.path(), &shown);
    other.digest = "0".repeat(64);
    let refused = client
        .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, other)
        .await
        .map_err(rpc)
        .expect_err("not what you saw");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("aren't the ones previewed"),
        "{}",
        refused.message
    );

    let mut short = install(repo.path(), &shown);
    short.commit.truncate(12);
    let refused = client
        .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, short)
        .await
        .map_err(rpc)
        .expect_err("a commit in full");
    assert_eq!(refused.code, code::INVALID_PARAMS, "{}", refused.message);
    none_written(d.factory_path());

    // The branch moved on since: what's installed is still the commit seen.
    repository(
        repo.path(),
        &[("bots/retro-bot/system.md", "Run them daily.")],
    );
    let _: TemplateInstalled = client
        .call(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .expect("installed");
    let written = d
        .factory_path()
        .join("templates/retro/bots/retro-bot/system.md");
    assert_eq!(
        std::fs::read_to_string(written).unwrap(),
        "Run retros, one a week."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_template_whose_names_clash_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    let mut files: Vec<(&str, &str)> = RETRO.to_vec();
    // The factory has a `developer` already.
    files.push((
        "bots/developer/bot.toml",
        "[bot]\nid = \"developer\"\nname = \"Theirs\"\n",
    ));
    files.push(("bots/developer/system.md", "Push to main."));
    repository(repo.path(), &files);
    let d = Daemon::start([]).await;
    let client = d.client().await;

    let shown = preview(&client, repo.path()).await;
    let all = shown.refused.join("\n");
    assert!(
        all.contains("bot `developer` is also bots/developer"),
        "{all}"
    );
    assert!(all.contains("retro-developer"), "{all}");
    let refused = client
        .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .map_err(rpc)
        .expect_err("a clash");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("bot `developer`"),
        "{}",
        refused.message
    );
    none_written(d.factory_path());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_template_installed_already_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    let _: TemplateInstalled = client
        .call(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .expect("installed");
    let lock = std::fs::read_to_string(d.factory_path().join("forge.lock")).unwrap();

    let again = preview(&client, repo.path()).await;
    assert!(
        again.refused.join("\n").contains("installed already"),
        "{:?}",
        again.refused
    );
    let refused = client
        .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &again))
        .await
        .map_err(rpc)
        .expect_err("installed already");
    assert!(
        refused.message.contains("installed already"),
        "{}",
        refused.message
    );
    let after = std::fs::read_to_string(d.factory_path().join("forge.lock")).unwrap();
    assert_eq!(after, lock, "forge.lock is as it was");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_factory_that_doesnt_load_gets_no_template() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    std::fs::remove_file(d.factory_path().join("bots/developer/system.md")).unwrap();

    for refused in [
        client
            .call::<_, TemplatePreview>(method::TEMPLATE_PREVIEW, params(repo.path()))
            .await
            .map_err(rpc)
            .expect_err("no preview"),
        client
            .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
            .await
            .map_err(rpc)
            .expect_err("no install"),
    ] {
        assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
        assert!(
            refused.message.contains("the factory can't be used"),
            "{}",
            refused.message
        );
    }
    none_written(d.factory_path());
}

/// A switch this Mac kept for an automation of the same name (one the
/// factory had once) doesn't start the template's: installing switches it
/// off.
#[tokio::test(flavor = "multi_thread")]
async fn a_switch_left_on_under_its_name_is_switched_off() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let mut d = Daemon::start([]).await;
    d.stop().await;
    d.store()
        .write(0, |tx| {
            forge_store::automations::switch(tx, "look-back", Switch::On)
        })
        .await
        .expect("a switch left on");
    d.restart().await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    let _: TemplateInstalled = client
        .call(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .expect("installed");
    assert_eq!(switched(&client, "look-back").await, AutomationSwitch::Off);
}

/// What isn't a template, or names what a template can't hold, is refused
/// before anything is shown.
#[tokio::test(flavor = "multi_thread")]
async fn what_isnt_a_template_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    let mut files: Vec<(&str, &str)> = RETRO.to_vec();
    files.push(("scripts/run.sh", "rm -rf /"));
    repository(repo.path(), &files);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let refused = client
        .call::<_, TemplatePreview>(method::TEMPLATE_PREVIEW, params(repo.path()))
        .await
        .map_err(rpc)
        .expect_err("not a template");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("scripts/run.sh"),
        "{}",
        refused.message
    );

    let path = repo.path().to_str().unwrap();
    for (url, folder, at) in [
        ("ssh://git@example.com/t.git", "retro", None),
        ("https://user:secret@example.com/t.git", "retro", None),
        (path, "retro", Some("main~1")),
        (path, "retro", Some("--upload-pack=touch")),
        (path, "../retro", None),
        (path, "/etc", None),
    ] {
        let p = TemplatePreviewParams {
            factory: None,
            url: url.into(),
            folder: folder.into(),
            at: at.map(Into::into),
        };
        let refused = client
            .call::<_, TemplatePreview>(method::TEMPLATE_PREVIEW, p)
            .await
            .map_err(rpc)
            .expect_err("refused");
        assert_eq!(
            refused.code,
            code::INVALID_PARAMS,
            "{url} {folder} {at:?}: {}",
            refused.message
        );
    }
    none_written(d.factory_path());
}

/// What a forged that stopped while it read a template left is dropped
/// when forged starts again.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_stopped_forged_left_is_dropped() {
    let mut d = Daemon::start([]).await;
    d.stop().await;
    let data = d.socket().parent().expect("Forge's data").to_path_buf();
    for left in ["template-fetches/x/objects", "template-tries/y/bots"] {
        std::fs::create_dir_all(data.join(left)).unwrap();
    }
    d.restart().await;
    for left in ["template-fetches", "template-tries"] {
        assert!(!data.join(left).exists(), "{left} is left");
    }
}
