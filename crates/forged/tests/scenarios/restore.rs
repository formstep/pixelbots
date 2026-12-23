//! Restoring a snapshot (spec §8.6): everything it puts back is checked
//! before anything is touched, and what was there is recorded before the
//! restore goes on.

use crate::git::{GIT_OPEN, read, repo};
use crate::harness::{
    Daemon, bot_toml, command, event, git, next_ask, post, resolve, restore, run_to_end, snapshots,
};
use crate::refs::kept;
use forge_llm::FakeTurn;
use forge_proto::{GrantScope, ProjectInfo, RestoreResult, code, method};
use serde_json::json;
use std::path::Path;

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

/// Two projects may be folders of one repository, or two worktrees of it:
/// while a run works in one, what a run lost in the other isn't put back,
/// which would change its files, or the branch it's on, under it.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_waits_for_a_run_in_the_same_repository() {
    for worktree in [false, true] {
        let d = Daemon::start_with(
            [
                command("git reset --hard"),
                FakeTurn::text("Done."),
                command("echo waiting"),
                FakeTurn::text("Waited."),
            ],
            |f| bot_toml(f, "developer", GIT_OPEN),
        )
        .await;
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("top");
        for folder in ["app", "web"] {
            forge_testkit::write(&top.join(folder), "b.txt", "one\n");
        }
        repo(&top);
        git(&top, &["add", "."]);
        git(&top, &["commit", "-qm", "two"]);
        let web = if worktree {
            git(&top, &["worktree", "add", "-q", "../web"]);
            dir.path().join("web")
        } else {
            top.join("web")
        };
        forge_testkit::write(&top.join("app"), "b.txt", "an edit\n");
        let app = d.link(&top.join("app")).await;
        let (client, mut notes) = d.watcher().await;
        run_to_end(&client, &mut notes, "@developer reset", "completed").await;
        let snaps = snapshots(&client).await;

        let link = json!({ "project": "web", "path": web.display().to_string() });
        let _: ProjectInfo = client.call(method::PROJECT_LINK, link).await.unwrap();
        let web = json!({ "project": "web" });
        let _: ProjectInfo = client.call(method::PROJECT_DEFAULT, web).await.unwrap();
        post(&client, "all", "@developer wait").await;
        let asked = next_ask(&mut notes).await;
        let refused = restore(&client, snaps[0].id).await.unwrap_err();
        let said = "run 2 is working in this repository, in the project `web`; wait for it";
        assert!(refused.to_string().contains(said), "{refused}");
        assert_eq!(read(&app.join("b.txt")), "one\n", "untouched");

        resolve(&client, asked, GrantScope::Deny, None)
            .await
            .expect("denied");
        event(&mut notes, "run.completed", "run:2").await;
        restore(&client, snaps[0].id).await.unwrap();
        assert_eq!(read(&app.join("b.txt")), "an edit\n");
    }
}

/// Another factory's bots may work in the same repository: a restore waits
/// for them too, and says whose run it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_waits_for_another_factorys_run() {
    let open = |f: &Path| bot_toml(f, "developer", GIT_OPEN);
    let turns = [
        command("git reset --hard"),
        FakeTurn::text("Done."),
        command("echo waiting"),
        FakeTurn::text("Waited."),
    ];
    let d = Daemon::start_with(turns, open).await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "a.txt", "an edit\n");
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer reset", "completed").await;
    let id = snapshots(&client).await[0].id;

    let _other = d.another_factory(dir.path(), open).await;
    let (theirs, mut notes) = d.watcher_of("zeta").await;
    let post = json!({ "factory": "zeta", "channel": "all", "text": "@developer wait" });
    let _: serde_json::Value = theirs.call(method::CHANNEL_POST, post).await.unwrap();
    let asked = next_ask(&mut notes).await;
    let put_back = json!({ "factory": "test-factory", "id": id });
    let restored = client.call::<_, RestoreResult>(method::GIT_RESTORE, &put_back);
    let refused = restored.await.unwrap_err().to_string();
    let said = "run 1 of `zeta` is working in this repository, in the project `app`; wait for it";
    assert!(refused.contains(said), "{refused}");
    assert_eq!(read(&root.join("a.txt")), "one\n", "untouched");

    let deny = json!({ "factory": "zeta", "id": asked, "answer": GrantScope::Deny });
    let _: serde_json::Value = theirs.call(method::APPROVAL_RESOLVE, deny).await.unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    let restored = client.call::<_, RestoreResult>(method::GIT_RESTORE, &put_back);
    restored.await.unwrap();
    assert_eq!(read(&root.join("a.txt")), "an edit\n");
}

/// A repo whose `main` and `topic` each changed `a.txt` their own way,
/// stopped at the conflict `stopping` runs into (`merge topic` on `main`,
/// `rebase main` on `topic`), with the file then settled by hand and not
/// yet added.
fn settled_by_hand(dir: &Path, stopping: &[&str]) {
    repo(dir);
    git(dir, &["checkout", "-q", "-b", "topic"]);
    forge_testkit::write(dir, "a.txt", "theirs\n");
    git(dir, &["commit", "-qam", "theirs"]);
    git(dir, &["checkout", "-q", "main"]);
    forge_testkit::write(dir, "a.txt", "ours\n");
    git(dir, &["commit", "-qam", "ours"]);
    if stopping[0] == "rebase" {
        git(dir, &["checkout", "-q", "topic"]);
    }
    // It stops at the conflict, which git says by failing.
    let stopped = forge_testkit::git::command()
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(stopping)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("HOME", dir)
        .output()
        .expect("git runs");
    assert!(!stopped.status.success(), "{stopping:?} met no conflict");
    assert!(read(&dir.join("a.txt")).contains("<<<<<<<"), "a conflict");
    forge_testkit::write(dir, "a.txt", "settled by hand\n");
}

/// What you edited to settle a conflict is gone when a bot gives the
/// merge up, or skips the commit a rebase stopped at: the snapshot saved
/// before holds it, and a restore puts it back.
#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_settled_by_hand_survives_a_bots_abort_and_skip() {
    for (stopping, undo, after) in [
        (&["merge", "topic"][..], "git merge --abort", "ours\n"),
        (&["rebase", "main"][..], "git rebase --skip", "ours\n"),
    ] {
        let turns = [command(undo), FakeTurn::text("Done.")];
        let d = Daemon::start_with(turns, |f| bot_toml(f, "developer", GIT_OPEN)).await;
        let dir = tempfile::tempdir().expect("a folder");
        settled_by_hand(dir.path(), stopping);
        let root = d.link(dir.path()).await;
        let (client, mut notes) = d.watcher().await;
        run_to_end(&client, &mut notes, "@developer give it up", "completed").await;
        assert_eq!(read(&root.join("a.txt")), after, "`{undo}` ran");

        let snaps = snapshots(&client).await;
        assert_eq!(snaps.len(), 1, "{undo}: {snaps:?}");
        assert_eq!(
            (snaps[0].kind, snaps[0].command.as_str()),
            (forge_proto::SnapshotKind::ResetHard, undo)
        );
        let held = git(&root, &["show", &format!("{}:a.txt", snaps[0].git_ref)]);
        assert_eq!(
            held, "settled by hand",
            "{undo}: the snapshot holds the edit"
        );
        restore(&client, snaps[0].id).await.expect("restored");
        assert_eq!(read(&root.join("a.txt")), "settled by hand\n", "{undo}");
    }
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
