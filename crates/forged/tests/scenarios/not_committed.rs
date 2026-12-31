//! What a run leaves in its card's copy but Forge can't commit (spec §7.1):
//! none of it is lost, the card says why, and nothing asks whether it's
//! done. What's committed is in `copies.rs`.

use crate::card_work::{export, ready, texts};
use crate::copies::{copy_of, developer_runs, folder_of, log, on_the_branch, program, swept};
use crate::harness::{
    Daemon, call, command, event, eventually, git, may_write, next_ask, next_ask_of, post, resolve,
    writes,
};
use crate::routines::{commit, project};
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, CardInfo, GrantScope, method};
use serde_json::json;
use std::path::PathBuf;

/// A merge that isn't finished is its bot's to finish: what's left of it is
/// no commit of Forge's, which would have it as the card's own work.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_that_isnt_finished_is_not_committed() {
    let turns = [
        command("git merge --no-ff --no-commit yours"),
        FakeTurn::text("Merged, nearly."),
    ];
    let d = Daemon::start_with(turns, developer_runs(&["git …"])).await;
    let dir = project();
    git(dir.path(), &["config", "user.name", "Bot"]);
    git(dir.path(), &["config", "user.email", "bot@example.com"]);
    git(dir.path(), &["checkout", "-q", "-b", "yours"]);
    commit(dir.path(), "src/yours.rs", "fn yours() {}\n");
    git(dir.path(), &["checkout", "-q", "main"]);
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let why = "a merge in its copy isn't finished";
    let copy = copy_of(&client, 1).await;
    assert_eq!(copy.not_committed.as_deref(), Some(why));
    let at = PathBuf::from(copy.folder.expect("its copy is there"));
    assert!(at.join("src/yours.rs").exists(), "it's all still there");
    git(&at, &["rev-parse", "--verify", "MERGE_HEAD"]);
    assert_eq!(log(dir.path(), "forge/card-1"), "change src/lib.rs");
}

/// A program can move a copy off its branch where git's words don't show
/// it. Then nothing is committed, the card says so and doesn't ask whether
/// it's done, until the copy is back on its branch.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_left_its_branch_is_committed_nowhere() {
    let turns = [
        writes("src/csv.rs", "one\n"),
        command("./leave.sh"),
        FakeTurn::text("Exported."),
        command("./back.sh"),
        FakeTurn::text("It's back."),
    ];
    let d = Daemon::start_with(turns, developer_runs(&["./leave.sh", "./back.sh"])).await;
    let dir = project();
    program(dir.path(), "leave.sh", "git checkout -q -b other");
    program(dir.path(), "back.sh", "git checkout -q forge/card-1");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let why = "its copy isn't on forge/card-1 any more";
    let copy = copy_of(&client, 1).await;
    assert_eq!(copy.not_committed.as_deref(), Some(why));
    let told = crate::harness::history(&client, "#1").await;
    let told = told.last().expect("why");
    assert_eq!(told.text, format!("not committed: {why}"));
    let news = forge_proto::CardNews::NotCommitted { why: why.into() };
    assert_eq!(told.news, Some(news), "a client can set it apart");
    assert!(told.run_id.is_some(), "it's about the run");
    for branch in ["forge/card-1", "other"] {
        assert_eq!(log(dir.path(), branch).lines().count(), 3, "{branch}");
    }
    let asks = crate::harness::approvals(&client).await;
    assert_eq!(asks, [], "no \"done?\"");

    post(&client, "#1", "@developer go back to your branch").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    assert_eq!(asked.run, Some(2));
    assert_eq!(copy_of(&client, 1).await.not_committed, None);
    on_the_branch(dir.path(), 1, "src/csv.rs").await;
}

/// The commit is written, and the branch doesn't take it: here another Git
/// has it locked. The card says so once, however often it's tried, and has
/// the work once the branch is free.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_its_branch_doesnt_take_is_said_on_the_card_once() {
    let turns = [
        writes("src/csv.rs", "one\n"),
        command("true"),
        FakeTurn::text("Exported."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let ask = next_ask(&mut notes).await;
    let lock = dir.path().join(".git/refs/heads/forge/card-1.lock");
    std::fs::write(&lock, "").expect("a lock");
    let no = resolve(&client, ask, GrantScope::Deny, None).await;
    no.expect("taken");
    event(&mut notes, "run.completed", "run:1").await;
    let told = async || {
        let mut told = crate::harness::history(&client, "#1").await;
        told.retain(|said| said.text.starts_with("not committed: "));
        told
    };
    // The run's end is told before the branch is tried.
    let first = eventually("the card says why", async || told().await.pop()).await;
    let why = "not committed: the branch didn't take it: ";
    assert!(first.text.starts_with(why), "{}", first.text);
    assert!(first.text.contains("card-1.lock"), "{}", first.text);
    assert!(first.run_id.is_some(), "it's about the run");
    let copy = copy_of(&client, 1).await;
    assert_eq!(
        copy.not_committed
            .map(|why| format!("not committed: {why}")),
        Some(first.text)
    );

    let card: CardInfo = crate::move_cards::card(&client, 1).await;
    let to = json!({ "number": 1, "version": card.version, "column": "done" });
    let _: CardInfo = call(&client, method::CARD_MOVE, to).await;
    for _ in 0..2 {
        swept(&d, 1).await;
    }
    assert_eq!(told().await.len(), 1, "it's said once");
    let at = folder_of(&client, 1).await;
    assert!(at.join("src/csv.rs").exists());

    std::fs::remove_file(&lock).expect("free again");
    swept(&d, 1).await;
    assert_eq!(copy_of(&client, 1).await.folder, None);
    on_the_branch(dir.path(), 1, "src/csv.rs").await;
}

/// Work that can't be committed is lost nowhere: here Git can't write it,
/// as on a full disk. The copy stays, though its card is done, until it
/// can be.
#[tokio::test(flavor = "multi_thread")]
async fn work_that_cant_be_committed_stays_in_the_copy() {
    use std::os::unix::fs::PermissionsExt;
    let turns = [
        writes("src/csv.rs", "one\n"),
        command("true"),
        FakeTurn::text("Exported."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let ask = next_ask(&mut notes).await;
    let objects = dir.path().join(".git/objects");
    let folders = std::fs::read_dir(&objects).expect("the objects");
    let mut folders: Vec<PathBuf> = folders.flatten().map(|entry| entry.path()).collect();
    folders.push(objects);
    let mode = |mode| {
        for folder in &folders {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(folder, mode).expect("its mode");
        }
    };
    mode(0o500);
    let no = resolve(&client, ask, GrantScope::Deny, None).await;
    no.expect("taken");
    event(&mut notes, "run.completed", "run:1").await;
    let copy = copy_of(&client, 1).await;
    assert!(copy.not_committed.is_some(), "{copy:?}");
    let told = texts(&client, "#1").await;
    let last = told.last().expect("why");
    assert!(last.starts_with("not committed: "), "{last}");

    // Done all the same: the look and the sweep leave the copy.
    let card: CardInfo = crate::move_cards::card(&client, 1).await;
    let to = json!({ "number": 1, "version": card.version, "column": "done" });
    let _: CardInfo = call(&client, method::CARD_MOVE, to).await;
    swept(&d, 1).await;
    let at = folder_of(&client, 1).await;
    assert!(at.join("src/csv.rs").exists());

    mode(0o700);
    swept(&d, 1).await;
    assert_eq!(copy_of(&client, 1).await.folder, None);
    let files = on_the_branch(dir.path(), 1, "src/csv.rs").await;
    assert_eq!(files, "src/csv.rs\nsrc/lib.rs");
}
