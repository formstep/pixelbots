//! Installing a template (spec §13.2, ADR 21): a commit of a repository is
//! read and shown in full, nothing written; then installed as you saw it,
//! uncommitted, its guarded files trusted and its routines off.

use crate::bot_refusals::keeps_a_rule_for;
use crate::harness::{Daemon, approvals, git, rpc};
use crate::memories::{kept_by, list};
use crate::starting::{FORGETTING, TRUSTING, cut_off, trusted_after_a_restart};
use crate::templates::{RETRO, switched};
use forge_core::routine::Switch;
use forge_core::template::ForgeLock;
use forge_proto::{
    Ask, BotInfo, FactoryParams, MemoryWent, RoutineSwitch, TemplateInfo, TemplateInstallParams,
    TemplateInstalled, TemplateListParams, TemplatePreview, TemplatePreviewParams, code, method,
};
use std::collections::BTreeMap;
use std::path::Path;

/// A repository with `files` committed in its folder `retro`; its commit.
pub fn repository(dir: &Path, files: &[(&str, &str)]) -> String {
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

pub async fn preview(client: &forge::Client, repo: &Path) -> TemplatePreview {
    client
        .call(method::TEMPLATE_PREVIEW, params(repo))
        .await
        .expect("a preview")
}

pub fn params(repo: &Path) -> TemplatePreviewParams {
    TemplatePreviewParams {
        factory: None,
        url: repo.display().to_string(),
        folder: "retro".into(),
        at: None,
        narrowed: BTreeMap::new(),
    }
}

pub fn install(repo: &Path, shown: &TemplatePreview) -> TemplateInstallParams {
    TemplateInstallParams {
        factory: None,
        url: repo.display().to_string(),
        folder: "retro".into(),
        commit: shown.commit.clone(),
        digest: shown.digest.clone(),
        narrowed: BTreeMap::new(),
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
    assert_eq!(shown.skills, ["retro"]);
    assert_eq!(shown.routines, ["look-back"]);
    assert_eq!(shown.files.len(), RETRO.len());
    let system = shown
        .files
        .iter()
        .find(|f| f.path == "bots/retro-bot/system.md");
    assert_eq!(system.expect("shown").text, "Run retros, one a week.");
    none_written(d.factory_path());
    nothing_left(&d);

    // What a crash left while it wrote is gone, not installed.
    forge_testkit::write(d.factory_path(), "templates/.retro.forge-new/junk.md", "x");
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
    assert!(!factory.join("templates/.retro.forge-new").exists());
    assert!(!factory.join("templates/retro/junk.md").exists());
    let lock = std::fs::read_to_string(factory.join("forge.lock")).unwrap();
    let lock = ForgeLock::parse(&lock).expect("a lock");
    let pinned = lock.get("retro").expect("pinned");
    assert_eq!(
        (pinned.commit.as_str(), pinned.folder.as_str()),
        (commit.as_str(), "retro")
    );
    assert_eq!(pinned.files.len(), RETRO.len());

    // In force at once: the bot is there, its routine off, and nothing
    // it wrote waits for you to trust it.
    let bots: Vec<BotInfo> = client
        .call(method::BOT_LIST, FactoryParams { factory: None })
        .await
        .expect("bot.list");
    assert!(bots.iter().any(|b| b.id == "retro-bot"), "{bots:?}");
    assert_eq!(switched(&client, "look-back").await, RoutineSwitch::Off);
    let asks = approvals(&client).await;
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

/// A switch this Mac kept for a routine of the same name (one the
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
            forge_store::routines::switch(tx, "look-back", Switch::On)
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
    assert_eq!(switched(&client, "look-back").await, RoutineSwitch::Off);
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
            narrowed: BTreeMap::new(),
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

/// What isn't installed as it is: a factory whose `templates/` leads out
/// of it, a `forge.lock` that doesn't read, and a template half there.
#[tokio::test(flavor = "multi_thread")]
async fn a_factory_with_a_template_half_there_or_a_way_out_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    let factory = d.factory_path();
    let install = || {
        client.call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
    };

    // `templates/` a link out of the factory: nothing is written there.
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), factory.join("templates")).unwrap();
    let refused = install().await.map_err(rpc).expect_err("a way out");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(refused.message.contains("templates"), "{}", refused.message);
    assert_eq!(
        std::fs::read_dir(outside.path()).unwrap().count(),
        0,
        "written outside"
    );
    assert!(!factory.join("forge.lock").exists());
    std::fs::remove_file(factory.join("templates")).unwrap();

    // A `forge.lock` that doesn't read: nothing is written over it.
    std::fs::write(factory.join("forge.lock"), "[[template]]\nname = 3\n").unwrap();
    let refused = install()
        .await
        .map_err(rpc)
        .expect_err("a lock that doesn't read");
    assert!(
        refused.message.contains("forge.lock"),
        "{}",
        refused.message
    );
    assert!(!factory.join("templates/retro").exists());
    std::fs::remove_file(factory.join("forge.lock")).unwrap();
    std::fs::create_dir(factory.join("forge.lock")).unwrap();
    let refused = install().await.map_err(rpc).expect_err("a folder");
    let says = "can't read forge.lock: it isn't a plain file in the folder";
    assert_eq!(refused.message, says);

    // Its folder there, but not in `forge.lock`; then in it, with no folder.
    std::fs::remove_dir(factory.join("forge.lock")).unwrap();
    let by_hand = "[template]\nname = \"retro\"\nauthor = \"you\"\nversion = \"0.1.0\"\n\
                   description = \"Yours.\"\n";
    forge_testkit::write(factory, "templates/retro/template.toml", by_hand);
    let refused = install().await.map_err(rpc).expect_err("its folder there");
    assert!(
        refused.message.contains("installed already"),
        "{}",
        refused.message
    );
    // An update of it is refused, so it's not what's suggested.
    assert!(
        refused.message.contains("remove templates/retro"),
        "{}",
        refused.message
    );
    std::fs::remove_dir_all(factory.join("templates/retro")).unwrap();
    let pinned = format!(
        "[[template]]\nname = \"retro\"\nurl = \"x\"\ncommit = \"{}\"\n[template.files]\n",
        shown.commit
    );
    std::fs::write(factory.join("forge.lock"), &pinned).unwrap();
    let refused = install().await.map_err(rpc).expect_err("pinned already");
    assert!(
        refused.message.contains("installed already"),
        "{}",
        refused.message
    );
    assert!(!factory.join("templates/retro").exists());
    assert_eq!(
        std::fs::read_to_string(factory.join("forge.lock")).unwrap(),
        pinned
    );
}

/// A template whose `forge.lock` can't be written isn't left half
/// installed, where it could be neither updated nor installed again.
#[tokio::test(flavor = "multi_thread")]
async fn a_template_that_cant_be_pinned_isnt_installed() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    let install = || {
        client.call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
    };
    // Forge writes the lock beside it first: a folder is in the way.
    let in_the_way = d.factory_path().join(".forge.lock.forge-new");
    std::fs::create_dir(&in_the_way).unwrap();
    let failed = install().await.map_err(rpc).expect_err("not pinned");
    assert!(failed.message.contains("forge.lock"), "{}", failed.message);
    let templates = std::fs::read_dir(d.factory_path().join("templates")).unwrap();
    assert_eq!(templates.count(), 0, "none of it is left");
    assert_eq!(approvals(&client).await.len(), 0, "nothing to trust");

    std::fs::remove_dir(&in_the_way).unwrap();
    install().await.map_err(rpc).expect("installed now");
}

/// Templates never hold secrets: one that looks like it does is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_template_that_holds_a_secret_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    let mut files: Vec<(&str, &str)> = RETRO.to_vec();
    files.push((
        "skills/retro/token.md",
        "Use ghp_0123456789abcdefghijABCDEFGHIJ012345 to push.",
    ));
    repository(repo.path(), &files);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    let all = shown.refused.join("\n");
    assert!(
        all.contains("`skills/retro/token.md` holds what looks like a secret"),
        "{all}"
    );
    let refused = client
        .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .map_err(rpc)
        .expect_err("a secret");
    assert!(refused.message.contains("a secret"), "{}", refused.message);
    none_written(d.factory_path());
}

/// An MCP server a template needs that the factory doesn't have is shown,
/// and stops nothing; a bot's rule for it is refused, as any bot's is.
#[tokio::test(flavor = "multi_thread")]
async fn an_mcp_server_the_factory_lacks_is_shown() {
    let repo = tempfile::tempdir().unwrap();
    let mut files: Vec<(&str, &str)> = RETRO.to_vec();
    let needs = "[template]\nname = \"retro\"\nauthor = \"Forge\"\nversion = \"1.0.0\"\n\
                 description = \"Retros.\"\n[requires]\nmcp = [\"tracker\"]\n";
    files.retain(|(p, _)| *p != "template.toml");
    files.push(("template.toml", needs));
    repository(repo.path(), &files);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    assert_eq!(shown.refused, Vec::<String>::new());
    assert_eq!(shown.mcp.len(), 1);
    assert_eq!(
        (shown.mcp[0].server.as_str(), shown.mcp[0].in_factory),
        ("tracker", false)
    );

    let ruled = "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n[context]\nskills = [\"retro\"]\n\
                 [permissions]\nmcp = [{ server = \"tracker\", mode = \"always\" }]\n";
    repository(repo.path(), &[("bots/retro-bot/bot.toml", ruled)]);
    let shown = preview(&client, repo.path()).await;
    let all = shown.refused.join("\n");
    assert!(
        all.contains("`tracker` isn't a server in mcp/servers.toml"),
        "{all}"
    );
}

/// A grant this Mac kept for a bot of the template's bot's id is shown with
/// its permissions: it would have it too.
#[tokio::test(flavor = "multi_thread")]
async fn a_grant_kept_for_its_bots_id_is_shown() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let mut d = Daemon::start([]).await;
    d.stop().await;
    let local = d
        .socket()
        .parent()
        .unwrap()
        .join("factories/test-factory/local.toml");
    let kept = "[[grants.retro-bot]]\nkind = \"command\"\nrule = \"git push\"\nmode = \"always\"\n";
    let text = std::fs::read_to_string(&local).unwrap_or_default();
    std::fs::write(&local, format!("{text}\n{kept}")).unwrap();
    d.restart().await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    let grants = &shown.bots[0].grants;
    assert_eq!(grants.len(), 1, "{grants:?}");
    assert!(grants[0].contains("git push"), "{grants:?}");
}

/// Its bot's id is an earlier one's, which left a rule and memories: the
/// preview says that it would have the rule and that the memories go. They go
/// as it's installed, not before, and another bot's stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_templates_bot_starts_without_an_earlier_ones_memories() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let mut d = Daemon::start([]).await;
    keeps_a_rule_for(&mut d, "retro-bot", "always").await;
    kept_by(&d, "retro-bot", "Retros are on Friday.").await;
    kept_by(&d, "retro-bot", "Keep them short.").await;
    kept_by(&d, "developer", "Mine.").await;
    let client = d.client().await;
    let kept = async |bot| {
        let list = list(&client, bot).await;
        let gone: Vec<_> = list.gone.into_iter().map(|m| m.gone.how).collect();
        (list.count, gone)
    };

    let shown = preview(&client, repo.path()).await;
    assert_eq!(shown.refused, Vec::<String>::new());
    assert_eq!((shown.bots[0].grants.len(), shown.bots[0].memories), (1, 2));
    assert_eq!(kept("retro-bot").await, (2, vec![]));
    let mut other = install(repo.path(), &shown);
    other.digest = "0".repeat(64);
    client
        .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, other)
        .await
        .map_err(rpc)
        .expect_err("not what you saw");
    assert_eq!(kept("retro-bot").await, (2, vec![]));

    let _: TemplateInstalled = client
        .call(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .expect("installed");
    let went = vec![MemoryWent::EarlierBot; 2];
    assert_eq!(kept("retro-bot").await, (0, went));
    assert_eq!(kept("developer").await, (1, vec![]));
}

/// The folder of a bot with its id is back, as in a checkout of another
/// branch, and waits for your trust: the template isn't installed over it,
/// and it keeps its memories. In `bots/` or in another template's.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_came_back_loses_nothing_to_a_templates() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    for folder in ["bots/retro-bot", "templates/other/bots/retro-bot"] {
        let mut d = Daemon::start([]).await;
        kept_by(&d, "retro-bot", "Retros are on Friday.").await;
        let toml = "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n";
        forge_testkit::write(d.factory_path(), &format!("{folder}/bot.toml"), toml);
        forge_testkit::write(d.factory_path(), &format!("{folder}/system.md"), "Mine.");
        if let Some((template, _)) = folder.split_once("/bots/") {
            let about = RETRO[0].1.replace("\"retro\"", "\"other\"");
            forge_testkit::write(
                d.factory_path(),
                &format!("{template}/template.toml"),
                &about,
            );
        }
        d.restart().await;
        let client = d.client().await;
        let shown = preview(&client, repo.path()).await;
        let said = format!("{folder} is in the factory folder already");
        assert!(
            shown.refused.iter().any(|why| why.contains(&said)),
            "{:?}",
            shown.refused
        );
        let refused = client
            .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
            .await
            .map_err(rpc)
            .expect_err("it came back");
        assert!(refused.message.contains(&said), "{}", refused.message);
        assert_eq!(list(&client, "retro-bot").await.count, 1, "{folder}");
    }
}

/// forged stops once a template's files are written and before they're yours:
/// you're asked to trust them. Your yes doesn't give its bot the memories of
/// an earlier one; the rule the preview showed is still there.
#[tokio::test(flavor = "multi_thread")]
async fn a_templates_bot_you_trust_after_its_install_was_cut_off_has_no_earlier_memories() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let mut d = Daemon::start([]).await;
    keeps_a_rule_for(&mut d, "retro-bot", "always").await;
    kept_by(&d, "retro-bot", "Retros are on Friday.").await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    cut_off(&d, TRUSTING).await;
    client
        .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .map_err(rpc)
        .expect_err("cut off");
    let written = "templates/retro/bots/retro-bot/bot.toml";
    assert!(d.factory_path().join(written).exists());
    drop(client);

    let client = trusted_after_a_restart(&mut d).await;
    let bots: Vec<BotInfo> = client
        .call(method::BOT_LIST, FactoryParams { factory: None })
        .await
        .expect("bot.list");
    assert!(bots.iter().any(|b| b.id == "retro-bot"), "{bots:?}");
    assert_eq!(list(&client, "retro-bot").await.count, 0);
    let local = std::fs::read_to_string(d.factory_data().join("local.toml")).unwrap();
    assert!(local.contains("[[grants.retro-bot]]"), "{local}");
}

/// The memories can't be dropped: nothing of the template is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_template_whose_bots_earlier_memories_cant_go_isnt_installed() {
    let repo = tempfile::tempdir().unwrap();
    repository(repo.path(), RETRO);
    let d = Daemon::start([]).await;
    kept_by(&d, "retro-bot", "Retros are on Friday.").await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    cut_off(&d, FORGETTING).await;
    let refused = client
        .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, install(repo.path(), &shown))
        .await
        .map_err(rpc)
        .expect_err("they can't go");
    let why = refused.message;
    assert!(why.contains("nothing was added"), "{why}");
    none_written(d.factory_path());
    assert_eq!(list(&client, "retro-bot").await.count, 1);
}

/// A template as big as one may be is shown, all of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_template_as_big_as_one_may_be_is_shown() {
    let repo = tempfile::tempdir().unwrap();
    let line = "What went well, and what didn't.\n";
    let part = line.repeat((1 << 20) / line.len() - 1);
    let names: Vec<String> = (0..15)
        .map(|n| format!("skills/retro/part-{n:02}.md"))
        .collect();
    let mut files: Vec<(&str, &str)> = RETRO.to_vec();
    files.extend(names.iter().map(|n| (n.as_str(), part.as_str())));
    repository(repo.path(), &files);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    assert_eq!(shown.refused, Vec::<String>::new());
    assert_eq!(shown.files.len(), files.len());
    let total: usize = shown.files.iter().map(|f| f.text.len()).sum();
    assert!(total > 15 * ((1 << 20) - 64), "{total}");
}

/// The retro bot as a template might give it: allowed a bit of everything.
const THEIRS: &str = "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n[context]\nskills = [\"retro\"]\n\
    [permissions]\nenv = [\"HOME\"]\ncommands = [\n  { rule = \"cargo …\", mode = \"always\" },\n  \
    { rule = \"rm …\", mode = \"never\" },\n]\nfiles = { read = \"always\", write = \"always\", delete = \"ask\" }\n";

/// `RETRO` with its bot as [`THEIRS`].
fn wide_retro(dir: &Path) -> String {
    let files: Vec<(&str, &str)> = RETRO
        .iter()
        .map(|&(rel, text)| match rel {
            "bots/retro-bot/bot.toml" => (rel, THEIRS),
            _ => (rel, text),
        })
        .collect();
    repository(dir, &files)
}

/// [`THEIRS`] with `old` replaced by `new`.
fn mine(old: &str, new: &str) -> String {
    assert_eq!(THEIRS.matches(old).count(), 1, "{old}");
    THEIRS.replace(old, new)
}

fn narrowing(id: &str, text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(id.to_string(), text.to_string())])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_narrowed_before_installing_is_installed_narrowed() {
    let repo = tempfile::tempdir().unwrap();
    wide_retro(repo.path());
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let theirs = preview(&client, repo.path()).await;
    assert_eq!(theirs.bots[0].narrowed_from, None);

    let narrowed = mine(r#"rule = "cargo …""#, r#"rule = "cargo test""#)
        .replace(r#"write = "always""#, r#"write = "ask""#)
        .replace("[permissions]", "# Narrowed at install.\n[permissions]");
    let p = TemplatePreviewParams {
        narrowed: narrowing("retro-bot", &narrowed),
        ..params(repo.path())
    };
    let shown: TemplatePreview = client
        .call(method::TEMPLATE_PREVIEW, p)
        .await
        .expect("narrowed");
    assert_eq!(shown.refused, Vec::<String>::new());
    // The digest is of the template's files as it has them.
    assert_eq!(shown.digest, theirs.digest);
    let bot = &shown.bots[0];
    assert!(bot.permissions.contains("cargo test") && !bot.permissions.contains("cargo …"));
    assert!(
        bot.permissions.contains(r#"write = "ask""#),
        "{}",
        bot.permissions
    );
    let from = bot.narrowed_from.as_deref().expect("what it narrowed");
    assert_eq!(from, theirs.bots[0].permissions);
    let file = shown
        .files
        .iter()
        .find(|f| f.path == "bots/retro-bot/bot.toml");
    assert_eq!(file.expect("shown").text, narrowed);
    none_written(d.factory_path());

    let params = TemplateInstallParams {
        narrowed: narrowing("retro-bot", &narrowed),
        ..install(repo.path(), &shown)
    };
    let _: TemplateInstalled = client
        .call(method::TEMPLATE_INSTALL, params)
        .await
        .expect("installed");
    let factory = d.factory_path();
    let written = std::fs::read_to_string(factory.join("templates/retro/bots/retro-bot/bot.toml"));
    assert_eq!(written.unwrap(), narrowed);
    // forge.lock keeps the template's: what you narrowed is your change.
    let lock = std::fs::read_to_string(factory.join("forge.lock")).unwrap();
    let lock = ForgeLock::parse(&lock).expect("a lock");
    let pinned = &lock.get("retro").expect("pinned").files["bots/retro-bot/bot.toml"];
    assert_eq!(*pinned, forge_core::digest::sha256_hex(THEIRS.as_bytes()));
    // What was written is what was trusted: nothing waits for you.
    let asks = approvals(&client).await;
    assert!(
        !asks.iter().any(|a| matches!(a.ask, Ask::Trust(_))),
        "{asks:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_narrowing_is_taken_and_nothing_else() {
    let repo = tempfile::tempdir().unwrap();
    wide_retro(repo.path());
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo.path()).await;
    let big = format!("{THEIRS}# {}\n", "x".repeat(1 << 20));
    for (id, text, said) in [
        (
            "retro-bot",
            mine(r#"delete = "ask""#, r#"delete = "always""#),
            "retro-bot: files.delete would be allowed, not asked about",
        ),
        (
            "retro-bot",
            mine(r#"env = ["HOME"]"#, r#"env = ["HOME", "AWS_PROFILE"]"#),
            "env `AWS_PROFILE` would be passed",
        ),
        (
            "retro-bot",
            mine(
                r#"  { rule = "rm …", mode = "never" },
"#,
                "",
            ),
            "command `rm …` would no longer be never",
        ),
        (
            "retro-bot",
            mine(r#"name = "Retro bot""#, r#"name = "Root bot""#),
            "only its [permissions] may change here",
        ),
        (
            "retro-bot",
            mine("[permissions]", "# \u{202e}ksa\n[permissions]"),
            "bots/retro-bot/bot.toml",
        ),
        (
            "retro-bot",
            mine(r#"env = ["HOME"]"#, r#"env = ["HO\u202eME"]"#),
            "`permissions.env[0]` holds U+202E",
        ),
        ("retro-bot", big, "bot.toml is over 1 MB"),
        (
            "ghost",
            THEIRS.to_string(),
            "template `retro` has no bot `ghost`",
        ),
        ("../x", THEIRS.to_string(), "`../x` isn't a bot's id"),
    ] {
        let p = TemplatePreviewParams {
            narrowed: narrowing(id, &text),
            ..params(repo.path())
        };
        let e = client
            .call::<_, TemplatePreview>(method::TEMPLATE_PREVIEW, p)
            .await
            .map(|_| ())
            .map_err(rpc)
            .expect_err(said);
        assert_eq!(e.code, code::INVALID_PARAMS, "{e:?}");
        assert!(e.message.contains(said), "{} doesn't say {said}", e.message);
        assert!(e.message.contains("nothing was changed"), "{}", e.message);
        assert!(!e.message.contains('\u{202e}'), "{}", e.message);

        // Installing it with the digest you saw is refused all the same.
        let params = TemplateInstallParams {
            narrowed: narrowing(id, &text),
            ..install(repo.path(), &shown)
        };
        let e = client
            .call::<_, TemplateInstalled>(method::TEMPLATE_INSTALL, params)
            .await
            .map(|_| ())
            .map_err(rpc)
            .expect_err(said);
        assert!(e.message.contains(said), "{} doesn't say {said}", e.message);
        none_written(d.factory_path());
    }
    nothing_left(&d);
}

/// A narrowing forged takes but the factory can't load with is shown as
/// refused, as the template would be: here a `never` for a server the
/// factory doesn't have.
#[tokio::test(flavor = "multi_thread")]
async fn a_narrowing_the_factory_cant_load_with_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    wide_retro(repo.path());
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let never = mine(
        "files = {",
        "mcp = [{ server = \"slack\", mode = \"never\" }]\nfiles = {",
    );
    let p = TemplatePreviewParams {
        narrowed: narrowing("retro-bot", &never),
        ..params(repo.path())
    };
    let shown: TemplatePreview = client
        .call(method::TEMPLATE_PREVIEW, p)
        .await
        .expect("read");
    let said = shown.refused.join("\n");
    assert!(said.contains("slack"), "{said}");
    none_written(d.factory_path());
}
