//! The git safety net (spec §8.6): snapshots before destructive commands,
//! which you can restore; and what the git scenarios share.

use crate::harness::{
    Daemon, bot_toml, command, event, git, last_results, next_ask, post, resolve, restore,
    run_to_end, snapshots,
};
use forge_llm::FakeTurn;
use forge_proto::{GrantScope, RunStatus, code};
use std::net::{TcpListener, TcpStream};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) const GIT_OPEN: &str = r#"[permissions]
git = { read = "always", write = "always", push = "always", hooks = "never" }"#;

/// A repo with one commit of `a.txt`.
pub(crate) fn repo(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    forge_testkit::write(dir, "a.txt", "one\n");
    git(dir, &["add", "a.txt"]);
    git(dir, &["commit", "-qm", "one"]);
}

pub(crate) fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The git of every day shows and does what it does for you: no setting
/// Forge forces breaks one of these commands.
#[tokio::test(flavor = "multi_thread")]
async fn everyday_git_works_for_a_bot() {
    let day = [
        ("git status --short", " M a.txt"),
        ("git diff", "-one\n+two"),
        ("git diff --stat", "1 file changed"),
        ("git switch -c topic", "topic"),
        ("git add -A", ""),
        ("git diff --cached", "-one\n+two"),
        ("git commit -m second", "second"),
        ("git log -p -1", "-one\n+two"),
        ("git show HEAD", "-one\n+two"),
        ("git diff main topic", "-one\n+two"),
        ("git blame a.txt", "two"),
        ("git switch main", "main"),
        ("git merge topic", "Fast-forward"),
        ("git revert --no-edit HEAD", "Revert"),
        ("git cherry-pick topic", "second"),
        ("git branch -d topic", "Deleted branch topic"),
        ("git fetch --all", ""),
        ("git log --oneline", "second"),
    ];
    let turns = day.iter().map(|(line, _)| command(line));
    let turns = turns.chain([FakeTurn::text("Done.")]);
    let d = Daemon::start_with(turns, |f| bot_toml(f, "developer", GIT_OPEN)).await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "a.txt", "two\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer go on", "completed").await;
    let results = last_results(&d);
    assert_eq!(results.len(), day.len());
    for ((line, shows), result) in day.iter().zip(&results) {
        assert!(
            result.contains(shows) && result.ends_with("[exit code 0]"),
            "{line}: {result}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bots_reset_hard_and_clean_can_be_restored() {
    let d = Daemon::start_with(
        [
            command("git reset --hard && git clean -fd"),
            FakeTurn::text("Clean."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "a.txt", "two, not committed\n");
    forge_testkit::write(dir.path(), "new.txt", "untracked\n");
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let done = run_to_end(&client, &mut notes, "@developer tidy up", "completed").await;
    assert_eq!(done.run.status, RunStatus::Completed);
    let result = &last_results(&d)[0];
    assert!(
        result.contains("forge: saved your work as refs/forge/snapshots/")
            && result.contains("before `git reset --hard`")
            && result.contains("before `git clean -fd`"),
        "{result}"
    );
    assert_eq!(read(&root.join("a.txt")), "one\n", "the reset ran");
    assert!(!root.join("new.txt").exists(), "the clean ran");

    let snaps = snapshots(&client).await;
    let kinds: Vec<&str> = snaps.iter().map(|s| s.kind.as_str()).collect();
    assert_eq!(kinds, ["clean", "reset_hard"], "newest first");
    assert_eq!(snaps[1].run, Some(1));

    // Restore the one before the reset: the edit and the untracked file.
    let done = restore(&client, snaps[1].id).await.unwrap();
    assert_eq!(read(&root.join("a.txt")), "two, not committed\n");
    assert_eq!(read(&root.join("new.txt")), "untracked\n");
    assert_eq!(
        git(&root, &["rev-list", "--count", "HEAD"]),
        "1",
        "no commit added"
    );
    assert_eq!(
        git(&root, &["status", "--porcelain"]),
        "M a.txt\n?? new.txt",
        "back as unstaged changes"
    );
    assert_eq!(done.before.kind, forge_proto::SnapshotKind::Restore);

    // The restore can be undone the same way.
    restore(&client, done.before.id).await.unwrap();
    assert_eq!(read(&root.join("a.txt")), "one\n");

    let missing = restore(&client, 99).await.unwrap_err();
    assert!(
        matches!(missing, forge::ClientError::Rpc(ref e) if e.code == code::NOT_FOUND),
        "{missing}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_checkout_that_could_discard_edits_saves_them_first() {
    let d = Daemon::start_with(
        [
            command("git checkout -b topic"),
            FakeTurn::text("Branched."),
            command("git checkout a.txt"),
            FakeTurn::text("Reverted."),
            command("echo waiting"),
            FakeTurn::text("Waited."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    // On a clean tree there's nothing to save.
    run_to_end(&client, &mut notes, "@developer branch", "completed").await;
    let first = &last_results(&d)[0];
    assert!(!first.contains("saved your work"), "{first}");
    // `git checkout a.txt` names a file: it would discard the edit.
    forge_testkit::write(&root, "a.txt", "an edit\n");
    run_to_end(&client, &mut notes, "@developer revert", "completed").await;
    let second = &last_results(&d)[0];
    assert!(second.contains("saved your work"), "{second}");
    assert_eq!(read(&root.join("a.txt")), "one\n");

    let snaps = snapshots(&client).await;
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].branch.as_deref(), Some("topic"));
    // Not while a run waits in the project: it goes on from its tree.
    post(&client, "all", "@developer wait").await;
    let asked = next_ask(&mut notes).await;
    let refused = match restore(&client, snaps[0].id).await {
        Err(forge::ClientError::Rpc(e)) => e,
        other => panic!("a run waits: {other:?}"),
    };
    assert_eq!(refused.code, code::CONFLICT);
    assert!(
        refused
            .message
            .starts_with("run 3 is working in this project"),
        "{}",
        refused.message
    );
    resolve(&client, asked, GrantScope::Deny, None)
        .await
        .expect("denied");
    event(&mut notes, "run.completed", "run:3").await;
    // Nor while one could still go on, however it stopped.
    let run_3_is = async |status: &'static str| {
        let sql = "UPDATE runs SET status = ?1 WHERE number = 3";
        let set = move |tx: &mut forge_store::Tx<'_>| {
            tx.conn().execute(sql, [status])?;
            Ok(())
        };
        d.store().write(0, set).await.expect("set");
    };
    for status in ["queued", "running", "waiting", "suspended", "interrupted"] {
        run_3_is(status).await;
        restore(&client, snaps[0].id).await.expect_err(status);
    }
    assert_eq!(read(&root.join("a.txt")), "one\n");
    // One that's only proposed has worked nowhere yet.
    run_3_is("proposed").await;
    restore(&client, snaps[0].id).await.unwrap();
    assert_eq!(read(&root.join("a.txt")), "an edit\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_snapshot_never_names_a_secret() {
    const TOKEN: &str = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    let d = Daemon::start_with(
        [
            command(&format!("git reset --hard {TOKEN}")),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "a.txt", "two, not committed\n");
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer reset", "completed").await;

    let snaps = snapshots(&client).await;
    assert_eq!(snaps.len(), 1, "saved before the reset");
    assert_eq!(snaps[0].command, "git reset --hard [redacted]");
    let message = git(&root, &["log", "-1", "--format=%B", &snaps[0].git_ref]);
    assert!(!message.contains(TOKEN), "{message}");
    assert!(message.contains("[redacted]"), "{message}");
}

/// A git server on this Mac for the repositories in a folder: `git daemon
/// --inetd` serves each connection, so no port is let go of and waited
/// for. Dropped, it stops.
pub(crate) struct GitServer {
    port: u16,
    stop: Arc<AtomicBool>,
    accepting: Option<std::thread::JoinHandle<()>>,
}

impl GitServer {
    pub(crate) fn start(base: &Path) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let base = base.to_path_buf();
        let accepting = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopping.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let Ok(input) = stream.try_clone() else {
                    continue;
                };
                // A connection it fails to serve fails the fetch, which
                // the test sees.
                let _ = Command::new("git")
                    .args(["daemon", "--inetd", "--export-all"])
                    .arg(format!("--base-path={}", base.display()))
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .stdin(Stdio::from(OwnedFd::from(input)))
                    .stdout(Stdio::from(OwnedFd::from(stream)))
                    .stderr(Stdio::null())
                    .status();
            }
        });
        Self {
            port,
            stop,
            accepting: Some(accepting),
        }
    }

    pub(crate) fn url(&self, repo: &str) -> String {
        format!("git://127.0.0.1:{}/{repo}", self.port)
    }
}

impl Drop for GitServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // One more connection wakes the thread to see `stop`.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

/// Deleting a branch with `update-ref`, replacing one with `branch -M`,
/// and deleting or moving a tag lose commits no reflog keeps: a snapshot
/// keeps them, and a restore brings the ref back.
#[tokio::test(flavor = "multi_thread")]
async fn a_ref_deleted_or_moved_keeps_its_commits_in_a_snapshot() {
    let d = Daemon::start_with(
        [
            command("git update-ref -d refs/heads/x"),
            command("git branch -M a b"),
            command("git tag -d t1"),
            command("git tag -f t2 main"),
            command("git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    // Commits only their ref reaches: neither `HEAD`'s reflog nor another
    // ref keeps them.
    let only = |name: &str| {
        let commit = git(
            dir.path(),
            &["commit-tree", "-p", "main", "-m", name, "main^{tree}"],
        );
        git(
            dir.path(),
            &["update-ref", &format!("refs/{name}"), &commit],
        );
        commit
    };
    let lost = [
        only("heads/x"),
        only("heads/b"),
        only("heads/a"),
        only("tags/t2"),
    ];
    let t1 = git(
        dir.path(),
        &["commit-tree", "-p", "main", "-m", "t1", "main^{tree}"],
    );
    git(dir.path(), &["tag", "-a", "-m", "release", "t1", &t1]);
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    for result in &results[..4] {
        assert!(
            result.contains("forge: saved your work as refs/forge/snapshots/"),
            "{result}"
        );
    }
    assert!(
        git(&root, &["tag", "--list", "t1"]).is_empty(),
        "the tag -d ran"
    );
    for commit in lost.iter().chain([&t1]) {
        let kept = Command::new("git")
            .current_dir(&root)
            .args(["cat-file", "-e", commit])
            .status()
            .unwrap();
        assert!(kept.success(), "commit {commit} is gone: {results:#?}");
    }

    let snaps = snapshots(&client).await;
    let kinds: Vec<&str> = snaps.iter().map(|s| s.kind.as_str()).collect();
    assert_eq!(
        kinds,
        ["delete_ref", "delete_ref", "delete_branch", "delete_ref"],
        "newest first"
    );
    for snap in [&snaps[1], &snaps[3]] {
        restore(&client, snap.id).await.unwrap();
    }
    assert_eq!(
        git(&root, &["rev-parse", "t1^{commit}"]),
        t1,
        "the tag is back"
    );
    assert_eq!(
        git(&root, &["rev-parse", "x"]),
        lost[0],
        "the branch is back"
    );
}

/// A restore puts the refs a snapshot kept back where they were, whether
/// deleted or moved since: a tag moved by `tag -f`, or replaced by a
/// symbolic ref (the ref itself, not its target). A snapshot of refs only
/// leaves the branch and the files alone. What was there is saved first,
/// the refs the restore moves, so restoring that undoes the restore.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_puts_moved_refs_back_and_can_be_undone() {
    let d = Daemon::start_with(
        [
            command("git tag -f t2 main"),
            command("git symbolic-ref refs/tags/t3 refs/heads/main"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let only = |name: &str| {
        git(
            dir.path(),
            &["commit-tree", "-p", "main", "-m", name, "main^{tree}"],
        )
    };
    let (t2, t3) = (only("t2"), only("t3"));
    git(dir.path(), &["tag", "t2", &t2]);
    git(dir.path(), &["tag", "-a", "-m", "release", "t3", &t3]);
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    // You go on: a commit on main, then a branch of your own.
    git(&root, &["commit", "-q", "--allow-empty", "-m", "later"]);
    let later = git(&root, &["rev-parse", "main"]);
    git(&root, &["switch", "-q", "-c", "topic"]);

    let snaps = snapshots(&client).await;
    // Newest first: the symbolic ref's, then the tag's.
    let undo = restore(&client, snaps[0].id).await.unwrap().before;
    restore(&client, snaps[1].id).await.unwrap();
    assert_eq!(git(&root, &["rev-parse", "t2"]), t2, "the tag is back");
    assert_eq!(git(&root, &["rev-parse", "t3"]), t3, "the other one too");
    assert_eq!(
        git(&root, &["rev-parse", "main"]),
        later,
        "main is yours: moved neither through the symbolic ref nor by the restore, \
         whose snapshots keep refs only"
    );
    assert_eq!(git(&root, &["branch", "--show-current"]), "topic");

    restore(&client, undo.id).await.unwrap();
    assert_eq!(git(&root, &["branch", "--show-current"]), "topic");
    assert_eq!(git(&root, &["rev-parse", "main"]), later, "main is yours");
    assert_eq!(
        git(&root, &["rev-parse", "t3"]),
        later,
        "t3 is where it was"
    );
    assert_eq!(git(&root, &["rev-parse", "t2"]), t2, "t2 wasn't in it");
}
