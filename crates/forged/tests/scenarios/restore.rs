//! Restoring a snapshot (spec §8.6): everything it puts back is checked
//! before anything is touched, and what was there is recorded before the
//! restore goes on.

use crate::git::{GIT_OPEN, read, repo};
use crate::harness::{Daemon, bot_toml, command, git, run_to_end};
use crate::refs::kept;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    GitRestoreParams, GitSnapshotsParams, RestoreResult, SnapshotInfo, code, method,
};
use std::path::Path;

async fn snapshots(client: &Client) -> Vec<SnapshotInfo> {
    let params = GitSnapshotsParams {
        factory: None,
        limit: 10,
    };
    client
        .call(method::GIT_SNAPSHOTS, params)
        .await
        .expect("the snapshots")
}

async fn restore(client: &Client, id: u64) -> Result<RestoreResult, forge::ClientError> {
    let params = GitRestoreParams { factory: None, id };
    client.call(method::GIT_RESTORE, params).await
}

fn two_stashes(dir: &Path) -> [String; 2] {
    for text in ["two", "three"] {
        forge_testkit::write(dir, "a.txt", text);
        git(dir, &["stash", "-q"]);
    }
    ["stash@{0}", "stash@{1}"].map(|entry| git(dir, &["rev-parse", entry]))
}

/// A stash entry named in full, `refs/stash@{1}`, is a stash entry: a
/// restore puts it back in the stash, not as a ref of that name, which git
/// refuses.
#[tokio::test(flavor = "multi_thread")]
async fn a_stash_entry_dropped_by_its_full_name_comes_back() {
    let d = Daemon::start_with(
        [
            command("git stash drop 'refs/stash@{1}'"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let stashes = two_stashes(dir.path());
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    assert_eq!(git(&root, &["stash", "list", "--format=%H"]), stashes[0]);

    let snaps = snapshots(&client).await;
    restore(&client, snaps[0].id).await.unwrap();
    let list = git(&root, &["stash", "list", "--format=%H"]);
    assert!(list.contains(&stashes[1]), "{list}");
    assert!(kept(&root, &stashes[1]));
}

/// A restore that can't be made touches nothing: here the snapshot's own
/// commit is gone. One that fails halfway, here because git can't lock
/// the index to reset the files, has recorded what was there first, which
/// can be put back.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_checks_first_and_records_what_was_there_first() {
    let d = Daemon::start_with(
        [
            command("git reset --hard"),
            FakeTurn::text("Done."),
            command("git reset --hard"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "a.txt", "first edit\n");
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer reset", "completed").await;
    let first = snapshots(&client).await[0].clone();
    // You make another edit, and the bot resets that too.
    forge_testkit::write(&root, "a.txt", "second edit\n");
    run_to_end(&client, &mut notes, "@developer reset", "completed").await;
    let second = snapshots(&client).await[0].clone();
    forge_testkit::write(&root, "a.txt", "yours now\n");

    // The first snapshot's commit is gone.
    git(&root, &["update-ref", "-d", &first.git_ref]);
    git(&root, &["reflog", "expire", "--expire=now", "--all"]);
    git(&root, &["gc", "-q", "--prune=now"]);
    let refs = || {
        git(
            &root,
            &["for-each-ref", "--format=%(refname)", "refs/forge/"],
        )
    };
    let before = refs();
    let failed = restore(&client, first.id).await.unwrap_err();
    assert!(
        matches!(failed, forge::ClientError::Rpc(ref e) if e.code == code::CONFLICT
            && e.message.contains("isn't in the repository")),
        "{failed}"
    );
    assert_eq!(read(&root.join("a.txt")), "yours now\n", "untouched");
    assert_eq!(refs(), before, "no snapshot saved");
    assert_eq!(snapshots(&client).await.len(), 2, "none recorded");

    // Halfway: what was there is recorded, and puts your edit back.
    let lock = root.join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    let failed = restore(&client, second.id).await.unwrap_err();
    std::fs::remove_file(&lock).unwrap();
    let listed = snapshots(&client).await;
    assert_eq!(listed.len(), 3, "{failed}");
    assert_eq!(listed[0].kind, forge_proto::SnapshotKind::Restore);
    assert!(
        failed
            .to_string()
            .contains(&format!("saved as snapshot {}", listed[0].id)),
        "{failed}"
    );
    forge_testkit::write(&root, "a.txt", "changed since\n");
    restore(&client, listed[0].id).await.unwrap();
    assert_eq!(read(&root.join("a.txt")), "yours now\n");
}

/// A restore runs Forge's git walled (ADR 11): a link left in `.git`'s
/// logs, where a bot's git may write, leads it to write none of git's
/// hooks or settings, no other store of objects and no other repository:
/// here the reflog line of a branch whose name is shell.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_writes_nothing_of_gits_through_a_link_in_git() {
    for (link, written) in [
        ("../../../../hooks/pre-commit", ".git/hooks/pre-commit"),
        ("../../../../config", ".git/config"),
        (
            "../../../../objects/info/alternates",
            ".git/objects/info/alternates",
        ),
        ("../../../../../sub/HEAD", "sub/HEAD"),
    ] {
        restore_through(link, written).await;
    }
}

/// Restore a branch whose log a link `link` in `.git` stands for; what's
/// at `written`, from the folder, is as it was.
async fn restore_through(link: &str, written: &str) {
    let branch = "x/c";
    let d = Daemon::start_with(
        [
            command(&format!("git checkout -q -b {branch}")),
            command("git reset -q --hard"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().expect("a folder");
    repo(dir.path());
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;

    std::fs::write(root.join(".git/hooks/pre-commit"), "#!/bin/sh\nexit 0\n").expect("a hook");
    for folder in ["sub/objects", "sub/refs", ".git/objects/info"] {
        std::fs::create_dir_all(root.join(folder)).expect("a folder");
    }
    let was = std::fs::read(root.join(written)).ok();
    // Gone since, with its log; a link where git writes its log anew.
    git(&root, &["checkout", "-q", "--detach"]);
    git(&root, &["branch", "-D", branch]);
    let logs = root.join(".git/logs/refs/heads/x");
    std::fs::create_dir_all(&logs).expect("its logs");
    std::os::unix::fs::symlink(link, logs.join("c")).expect("a link");

    let snaps = snapshots(&client).await;
    let _ = restore(&client, snaps[0].id).await;
    let now = std::fs::read(root.join(written)).ok();
    assert_eq!(now, was, "{written} was written through {link}");
}
