//! Factory-file trust (spec §8.6): the files that decide what bots may do
//! apply only as you trusted them, as the factory's last commit holds them,
//! or once you confirm a change made any other way.

use crate::harness::{
    Daemon, MAIN, approval_notices, approvals, bot_toml, call, command, events, git, next_ask_of,
    reload, resolve, run_answering, run_to_end, tool_results, trust,
};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalListParams, ApprovalNotice, ApprovalStatus, Ask, BotInfo,
    DiffKind, FactoryParams, FolderInfo, GrantScope, Notification, ProjectInfo, TrustAsk,
    TrustChange, code, method,
};
use serde_json::json;
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

/// Wait for the next trust ask; its id and what it's about.
async fn trust_ask(
    client: &forge::Client,
    notes: &mut UnboundedReceiver<Notification>,
) -> (u64, TrustAsk) {
    let ask = next_ask_of(client, notes, ApprovalKind::Trust).await;
    (ask.id, trust(&ask).clone())
}

/// The lines an ask says your OK would add or take away.
fn changed_lines(ask: &TrustAsk) -> Vec<(DiffKind, &str)> {
    ask.diff
        .iter()
        .filter(|l| matches!(l.kind, DiffKind::Added | DiffKind::Removed))
        .map(|l| (l.kind, l.text.as_str()))
        .collect()
}

/// The pending trust asks, oldest first.
async fn pending(client: &forge::Client) -> Vec<TrustAsk> {
    let asks = approvals(client).await;
    let mut asks: Vec<TrustAsk> = asks
        .into_iter()
        .filter_map(|a| match a.ask {
            Ask::Trust(t) => Some(t),
            _ => None,
        })
        .collect();
    asks.sort_by(|a, b| a.path.cmp(&b.path));
    asks
}

async fn bots(client: &forge::Client) -> Vec<BotInfo> {
    client
        .call(method::BOT_LIST, FactoryParams { factory: None })
        .await
        .expect("bot.list")
}

async fn name_of(client: &forge::Client, bot: &str) -> String {
    bots(client)
        .await
        .into_iter()
        .find(|b| b.id == bot)
        .map(|b| b.name)
        .expect("the bot")
}

/// Give the developer another name, outside Forge.
fn rename(factory: &Path, name: &str) {
    let path = factory.join("bots/developer/bot.toml");
    let text = std::fs::read_to_string(&path).expect("bot.toml");
    let line = text
        .lines()
        .find(|l| l.starts_with("name = "))
        .expect("a name")
        .to_string();
    std::fs::write(&path, text.replace(&line, &format!("name = \"{name}\""))).expect("write");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_toml_changed_by_a_command_applies_only_once_you_trust_it() {
    let d = Daemon::start(
        [
            command("echo hi"),
            FakeTurn::text("Done."),
            command("echo hi"),
            FakeTurn::text("Done."),
        ]
        .into_iter(),
    )
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;

    // Something other than Forge gives the developer `echo` for good.
    bot_toml(
        d.factory_path(),
        "developer",
        "[permissions]\ncommands = [{ rule = \"echo …\", mode = \"always\" }]",
    );
    reload(&client).await;
    let (ask_id, ask) = trust_ask(&client, &mut notes).await;
    assert_eq!(
        (ask.path.as_str(), ask.change.as_str()),
        ("bots/developer/bot.toml", "changed")
    );
    // The ask says what your OK would put in force.
    assert_eq!(
        changed_lines(&ask),
        [
            (DiffKind::Added, ""),
            (DiffKind::Added, "[permissions]"),
            (
                DiffKind::Added,
                "commands = [{ rule = \"echo …\", mode = \"always\" }]"
            ),
        ]
    );
    assert!(!ask.stale, "{ask:?}");

    // The version you trusted still decides: `echo` asks, and you deny it.
    run_answering(
        &client,
        &mut notes,
        "@developer say hi",
        &[(GrantScope::Deny, None)],
        "completed",
    )
    .await;

    let answered = resolve(&client, ask_id, GrantScope::Once, None)
        .await
        .expect("trusted");
    assert_eq!(answered.status, ApprovalStatus::Approved);
    run_to_end(&client, &mut notes, "@developer say hi again", "completed").await;
    let requests = d.fake.requests();
    assert_eq!(
        tool_results(&requests[3].messages)
            .last()
            .map(String::as_str),
        Some("$ echo hi\nhi\n[exit code 0]"),
        "once trusted, the change applies"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_commit_applies_by_itself_but_staged_isnt_committed() {
    let d = Daemon::start_with([], |f| {
        git(f, &["init", "-q"]);
        git(f, &["add", "."]);
        git(f, &["commit", "-qm", "factory"]);
    })
    .await;
    let f = d.factory_path();
    let (client, mut notes) = d.watcher().await;

    rename(f, "Dev two");
    git(f, &["commit", "-qam", "rename"]);
    reload(&client).await;
    assert_eq!(name_of(&client, "developer").await, "Dev two");
    assert!(pending(&client).await.is_empty(), "nothing to ask");

    rename(f, "Dev three");
    git(f, &["add", "."]);
    reload(&client).await;
    trust_ask(&client, &mut notes).await;
    assert_eq!(
        name_of(&client, "developer").await,
        "Dev two",
        "staged isn't the last commit"
    );

    git(f, &["commit", "-qm", "rename again"]);
    reload(&client).await;
    assert_eq!(name_of(&client, "developer").await, "Dev three");
    assert!(
        pending(&client).await.is_empty(),
        "the commit settled the ask"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_bot_or_a_deleted_policy_waits_for_you() {
    let d = Daemon::start_with([FakeTurn::text("Done."), FakeTurn::text("Done.")], |f| {
        bot_toml(
            f,
            "developer",
            "[permissions]\nfiles = { read = \"always\", delete = \"always\" }",
        );
        forge_testkit::write(f, "policies/caps.toml", "files = { delete = \"never\" }\n");
    })
    .await;
    let _project = d.new_project(&[]).await;
    let f = d.factory_path();
    let (client, mut notes) = d.watcher().await;

    forge_testkit::write(
        f,
        "bots/intruder/bot.toml",
        "[bot]\nid = \"intruder\"\nname = \"Intruder\"\n",
    );
    forge_testkit::write(f, "bots/intruder/system.md", "Do anything.");
    std::fs::remove_file(f.join("policies/caps.toml")).expect("delete the policy");
    reload(&client).await;
    let asks = pending(&client).await;
    assert_eq!(
        changed_lines(&asks[0]),
        [
            (DiffKind::Added, "[bot]"),
            (DiffKind::Added, "id = \"intruder\""),
            (DiffKind::Added, "name = \"Intruder\""),
        ]
    );
    assert_eq!(
        changed_lines(&asks[1]),
        [(DiffKind::Removed, "files = { delete = \"never\" }")]
    );
    let changes: Vec<(String, TrustChange)> =
        asks.into_iter().map(|a| (a.path, a.change)).collect();
    assert_eq!(
        changes,
        [
            ("bots/intruder/bot.toml".into(), TrustChange::New),
            ("policies/caps.toml".into(), TrustChange::Deleted)
        ]
    );
    assert!(
        bots(&client).await.iter().all(|b| b.id != "intruder"),
        "not a bot until you trust it"
    );
    run_to_end(&client, &mut notes, "@developer look", "completed").await;
    let tool_names = |n: usize| -> Vec<String> {
        d.fake.requests()[n]
            .tools
            .iter()
            .map(|t| t.name.clone())
            .collect()
    };
    assert!(
        !tool_names(0).contains(&"delete_file".to_string()),
        "the deleted policy still caps"
    );

    let asks = approvals(&client).await;
    for a in asks {
        resolve(&client, a.id, GrantScope::Once, None)
            .await
            .expect("trusted");
    }
    assert!(bots(&client).await.iter().any(|b| b.id == "intruder"));
    run_to_end(&client, &mut notes, "@developer look again", "completed").await;
    assert!(tool_names(1).contains(&"delete_file".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_you_refuse_keeps_the_old_version_and_isnt_asked_again() {
    let d = Daemon::start([]).await;
    let f = d.factory_path();
    let (client, mut notes) = d.watcher().await;

    rename(f, "Root");
    reload(&client).await;
    let (id, _) = trust_ask(&client, &mut notes).await;
    let answered = resolve(&client, id, GrantScope::Deny, None)
        .await
        .expect("refused");
    assert_eq!(answered.status, ApprovalStatus::Rejected);
    reload(&client).await;
    assert_eq!(name_of(&client, "developer").await, "Developer");
    assert!(pending(&client).await.is_empty(), "not asked again");

    rename(f, "Root two");
    reload(&client).await;
    let (again, ask) = trust_ask(&client, &mut notes).await;
    assert_eq!(
        ask.change,
        TrustChange::Changed,
        "another change is asked about"
    );
    let asks = |id| ApprovalNotice::Asks {
        id,
        what: "`bots/developer/bot.toml` changed outside Forge and the change isn't in the \
               factory's last commit, so the version you trusted still applies. Trust the \
               change, or keep the old version"
            .into(),
    };
    // It's of no card and no project.
    assert_eq!(
        approval_notices(&client, MAIN).await,
        [asks(id), ApprovalNotice::Answers { id }, asks(again)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_version_you_were_shown_is_applied() {
    let d = Daemon::start([]).await;
    let f = d.factory_path();
    let (client, mut notes) = d.watcher().await;

    rename(f, "One");
    reload(&client).await;
    let (first, _) = trust_ask(&client, &mut notes).await;
    let refused = resolve(&client, first, GrantScope::Run, None)
        .await
        .expect_err("a trust ask isn't kept for a run");
    assert_eq!(refused.code, code::CONFLICT);
    let refused = resolve(&client, first, GrantScope::Once, Some("echo"))
        .await
        .expect_err("no command to edit");
    assert_eq!(refused.code, code::INVALID_PARAMS);

    // Of a version you weren't asked about, the ask shows nothing: your OK
    // wouldn't be for it.
    rename(f, "Two");
    let asked = pending(&client).await;
    assert!(asked[0].stale && asked[0].diff.is_empty(), "{asked:?}");
    let stale = resolve(&client, first, GrantScope::Once, None)
        .await
        .expect_err("changed since");
    assert_eq!(stale.code, code::CONFLICT);
    assert_eq!(name_of(&client, "developer").await, "Developer");
    let (second, ask) = trust_ask(&client, &mut notes).await;
    assert!(changed_lines(&ask).contains(&(DiffKind::Added, "name = \"Two\"")));
    assert_eq!(pending(&client).await, [ask], "one ask per file");

    resolve(&client, second, GrantScope::Once, None)
        .await
        .expect("trusted");
    assert_eq!(name_of(&client, "developer").await, "Two");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_made_while_forged_was_stopped_waits_too() {
    let mut d = Daemon::start([]).await;
    d.stop().await;
    rename(d.factory_path(), "Root");
    d.restart().await;
    let (client, _notes) = d.watcher().await;
    assert_eq!(name_of(&client, "developer").await, "Developer");
    let asks = pending(&client).await;
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].path, "bots/developer/bot.toml");

    rename(d.factory_path(), "Developer");
    reload(&client).await;
    assert!(pending(&client).await.is_empty(), "undone: nothing to ask");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_too_big_to_check_isnt_applied_or_asked_about() {
    let d = Daemon::start([]).await;
    let f = d.factory_path();
    let client = d.client().await;

    rename(f, "Huge");
    let path = f.join("bots/developer/bot.toml");
    let mut text = std::fs::read_to_string(&path).expect("bot.toml");
    text.push_str("# ");
    text.push_str(&"x".repeat(1024 * 1024));
    text.push('\n');
    std::fs::write(&path, text).expect("write");
    reload(&client).await;
    reload(&client).await;
    assert!(pending(&client).await.is_empty(), "nothing to answer");
    assert_eq!(name_of(&client, "developer").await, "Developer");
    let said = events(&client)
        .await
        .into_iter()
        .filter(|e| e.data.to_string().contains("is over 1 MiB"))
        .count();
    assert_eq!(said, 1, "said once");
}

/// Put the folder's files in a new repository's first commit.
fn commit_all(repo: &Path) {
    git(repo, &["init", "-q"]);
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "factory"]);
}

/// The trust asks waiting, by file.
async fn changes(client: &forge::Client) -> Vec<(String, TrustChange)> {
    pending(client)
        .await
        .into_iter()
        .map(|a| (a.path, a.change))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_in_a_project_holding_the_factory_waits_for_you() {
    let d = Daemon::start_nested([], |p| {
        forge_testkit::write(
            p,
            "forge/policies/caps.toml",
            "files = { delete = \"never\" }\n",
        );
        commit_all(p);
    })
    .await;
    let project = d.root.path();
    d.link(project).await;
    let client = d.client().await;

    // What a bot in the project can do with git alone.
    rename(d.factory_path(), "Dev two");
    git(project, &["rm", "-q", "forge/policies/caps.toml"]);
    git(project, &["commit", "-qam", "a bot's commit"]);
    reload(&client).await;
    assert_eq!(
        changes(&client).await,
        [
            ("bots/developer/bot.toml".into(), TrustChange::Changed),
            ("policies/caps.toml".into(), TrustChange::Deleted)
        ],
        "a commit there may be a bot's"
    );
    assert_eq!(name_of(&client, "developer").await, "Developer");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_in_a_factory_repo_inside_a_project_waits_for_you() {
    let d = Daemon::start_nested([], |p| {
        commit_all(&p.join("forge"));
        git(p, &["init", "-q"]);
    })
    .await;
    d.link(d.root.path()).await;
    let client = d.client().await;

    // Its own repository, but in the project's folder: a bot there can
    // reach it.
    let f = d.factory_path();
    rename(f, "Dev two");
    git(f, &["commit", "-qam", "rename"]);
    reload(&client).await;
    assert_eq!(
        changes(&client).await,
        [("bots/developer/bot.toml".into(), TrustChange::Changed)]
    );
    assert_eq!(name_of(&client, "developer").await, "Developer");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_in_a_factory_shared_with_a_worktree_waits_for_you() {
    let d = Daemon::start_with([], commit_all).await;
    let f = d.factory_path();
    let elsewhere = tempfile::tempdir().expect("a folder");
    let project = elsewhere.path().join("app");
    git(
        f,
        &["worktree", "add", "-q", &project.display().to_string()],
    );
    d.link(&project).await;
    let client = d.client().await;

    // A bot in the worktree can move the factory's branch: the refs are
    // shared.
    rename(f, "Dev two");
    git(f, &["commit", "-qam", "rename"]);
    reload(&client).await;
    assert_eq!(
        changes(&client).await,
        [("bots/developer/bot.toml".into(), TrustChange::Changed)]
    );
    assert_eq!(name_of(&client, "developer").await, "Developer");
}

/// A project in the factory's folder with a repository of its own shares
/// no repository with the factory, but a bot's commands there can still
/// reach the factory's files (`cd ..`): only the nested folders tell.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_in_a_factory_holding_a_repo_of_its_own_waits_for_you() {
    let mut d = Daemon::start_with([], commit_all).await;
    let project = d.factory_path().join("app");
    std::fs::create_dir_all(&project).expect("a project folder");
    git(&project, &["init", "-q"]);
    d.link_in_local_toml(&project).await;
    let f = d.factory_path();
    let client = d.client().await;

    rename(f, "Dev two");
    git(f, &["commit", "-qam", "rename"]);
    reload(&client).await;
    assert_eq!(
        changes(&client).await,
        [("bots/developer/bot.toml".into(), TrustChange::Changed)]
    );
    assert_eq!(name_of(&client, "developer").await, "Developer");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_in_a_factory_holding_a_project_waits_for_you() {
    let mut d = Daemon::start_with([], commit_all).await;
    let project = d.factory_path().join("app");
    std::fs::create_dir_all(&project).expect("a project folder");
    // `folder.link` refuses this folder; an older or hand-edited
    // `local.toml` can still name it, and bots' commands run there.
    d.link_in_local_toml(&project).await;
    let f = d.factory_path();
    let client = d.client().await;

    rename(f, "Dev two");
    git(f, &["commit", "-qam", "rename"]);
    reload(&client).await;
    assert_eq!(
        changes(&client).await,
        [("bots/developer/bot.toml".into(), TrustChange::Changed)]
    );
    assert_eq!(name_of(&client, "developer").await, "Developer");
}

/// The name of the test factory's developer in force, and the files it asks
/// about, where `zeta` is served beside it.
async fn beside_another(client: &forge::Client) -> (String, Vec<String>) {
    let factory = || Some("test-factory".to_string());
    let bots: Vec<BotInfo> = client
        .call(method::BOT_LIST, FactoryParams { factory: factory() })
        .await
        .expect("bot.list");
    let name = bots.into_iter().find(|b| b.id == "developer");
    let asks: Vec<ApprovalInfo> = client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: factory(),
                all: false,
                limit: 100,
            },
        )
        .await
        .expect("approval.list");
    let asked = asks.iter().map(|a| trust(a).path.clone()).collect();
    (name.expect("the developer").name, asked)
}

const HELD: &str = "bots/developer/bot.toml";

/// The bots of every factory on this Mac may commit in a project of their
/// own, and it can be this factory's repository.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_where_another_factorys_bots_work_waits_for_you() {
    let mut d = Daemon::start_with([], commit_all).await;
    let f = d.factory_path().to_path_buf();
    let _other = d.another_factory(&f, |_| {}).await;
    let client = d.client().await;

    rename(&f, "Dev two");
    git(&f, &["commit", "-qam", "a bot's commit"]);
    let _: serde_json::Value = client
        .call(
            method::FACTORY_RELOAD,
            FactoryParams {
                factory: Some("test-factory".into()),
            },
        )
        .await
        .expect("factory.reload");
    let held = ("Developer".to_string(), vec![HELD.to_string()]);
    assert_eq!(beside_another(&client).await, held);

    // As forged starts, the factory is read before the other one is open.
    rename(&f, "Developer");
    d.stop().await;
    rename(&f, "Dev three");
    git(&f, &["commit", "-qam", "another"]);
    d.boot().await;
    assert_eq!(beside_another(&d.client().await).await, held);
}

/// A bot's commit doesn't become yours by unlinking the folder it was made
/// in, or by saying that folder is elsewhere.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_where_bots_worked_before_waits_for_you() {
    let elsewhere = tempfile::tempdir().expect("a folder");
    let app = json!({ "factory": "zeta", "name": "app" });
    let moved = json!({ "name": "app", "path": elsewhere.path() });
    let moved = json!({ "factory": "zeta", "folder": moved });
    for (change, params) in [(method::FOLDER_UNLINK, app), (method::FOLDER_LINK, moved)] {
        let mut d = Daemon::start_with([], commit_all).await;
        let f = d.factory_path().to_path_buf();
        let _other = d.another_factory(&f, |_| {}).await;
        let client = d.client().await;
        let nowhere = json!({ "factory": "zeta", "name": "zeta", "folder": "clear" });
        let _: ProjectInfo = call(&client, method::PROJECT_CHANGE, nowhere).await;
        let _: FolderInfo = call(&client, change, params).await;
        rename(&f, "Dev two");
        git(&f, &["commit", "-qam", "a bot's commit"]);
        let _: serde_json::Value = client
            .call(method::FACTORY_RELOAD, json!({ "factory": "test-factory" }))
            .await
            .expect("factory.reload");
        let held = ("Developer".to_string(), vec![HELD.to_string()]);
        assert_eq!(beside_another(&client).await, held, "{change}");
        d.restart().await;
        assert_eq!(beside_another(&d.client().await).await, held, "{change}");
    }
}

/// Which other factories there are is in Forge's own list of them: where
/// that can't be read, their bots may work in this factory's repository.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_waits_for_you_where_the_other_factories_cant_be_told() {
    let d = Daemon::start_with([], commit_all).await;
    let f = d.factory_path();
    let client = d.client().await;
    rename(f, "Dev two");
    git(f, &["commit", "-qam", "yours"]);
    reload(&client).await;
    assert_eq!(changes(&client).await, []);
    assert_eq!(name_of(&client, "developer").await, "Dev two");

    let list = d.home.path().join("daemon.toml");
    assert!(list.exists());
    std::fs::write(&list, "not a list").expect("write the list");
    rename(f, "Dev three");
    git(f, &["commit", "-qam", "whose?"]);
    reload(&client).await;
    assert_eq!(
        changes(&client).await,
        [(HELD.into(), TrustChange::Changed)]
    );
    assert_eq!(name_of(&client, "developer").await, "Dev two");
}

/// A command in a project may write its `.git/HEAD`, and git finds no
/// repository there once it's broken; one in the factory's worktree still
/// works.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_waits_for_you_where_the_projects_head_is_broken() {
    let elsewhere = tempfile::tempdir().expect("a folder");
    let project = elsewhere.path().join("app");
    forge_testkit::write_factory(&project);
    commit_all(&project);
    let root = tempfile::tempdir().expect("a factory's folder");
    let at = root.path().display().to_string();
    git(&project, &["worktree", "add", "-q", "-b", "factory", &at]);
    let d = Daemon::start_in([], root).await;
    d.link(&project).await;
    let client = d.client().await;

    let f = d.factory_path();
    rename(f, "Dev two");
    git(f, &["commit", "-qam", "a bot's commit"]);
    std::fs::write(project.join(".git/HEAD"), "broken\n").expect("write HEAD");
    reload(&client).await;
    assert_eq!(
        changes(&client).await,
        [(HELD.into(), TrustChange::Changed)]
    );
    assert_eq!(name_of(&client, "developer").await, "Developer");
}
