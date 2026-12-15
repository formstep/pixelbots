//! Review 7's reproducers against the backstop (spec §8.6). Each test
//! asserts the invariant the spec promises, so a failing test is a finding.

use crate::git::{GIT_OPEN, GitServer, repo};
use crate::harness::{Daemon, bot_toml, git, last_results, run_to_end};
use crate::refs::{in_dir, kept, only};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{GitRestoreParams, GitSnapshotsParams, RestoreResult, SnapshotInfo, method};
use std::path::Path;

async fn snapshots(client: &Client) -> Vec<SnapshotInfo> {
    let params = GitSnapshotsParams {
        factory: None,
        limit: 50,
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

/// Run git as the user, at a given date (the reflog entry's time).
fn git_at(dir: &Path, date: &str, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("HOME", dir)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn reachable(dir: &Path) -> std::collections::HashSet<String> {
    git(dir, &["rev-list", "--all", "--reflog"])
        .lines()
        .map(String::from)
        .collect()
}

/// R7-1. A reflog entry keeps two commits for `gc`: the one the ref moved
/// from and the one it moved to. `git log -g` shows only the second. After
/// your own `gc` expires a branch's old entries (90 days), the commit it
/// held before a rebase or reset is kept only as the "from" side of the
/// entry that moved it. A bot deleting the branch loses it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "review 7 B4, open: a loss older than the backstop (docs/PROGRESS.md)"]
async fn r7_a_commit_only_the_from_side_of_a_reflog_entry_keeps_is_lost() {
    let d = Daemon::start_with(
        [
            in_dir(".", "git branch -D x"),
            in_dir(".", "git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let old = only(dir.path(), "x before the rebase");
    let new = only(dir.path(), "x after the rebase");
    // You made `x` long ago, rebased it yesterday, and your gc ran today.
    git_at(dir.path(), "2020-01-01T00:00:00", &["branch", "x", &old]);
    git_at(
        dir.path(),
        "2026-12-14T00:00:00",
        &["branch", "-f", "x", &new],
    );
    git(
        dir.path(),
        &["reflog", "expire", "--expire=90.days.ago", "refs/heads/x"],
    );
    assert!(reachable(dir.path()).contains(&old), "reachable before");
    let log = git(dir.path(), &["log", "-g", "--format=%H", "refs/heads/x"]);
    assert!(!log.contains(&old), "`log -g` doesn't show it: {log}");

    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    assert!(
        kept(&root, &old),
        "lost {old}; snapshots {:#?}; results {results:#?}",
        snapshots(&client).await
    );
}

/// R7-2. `fetch --depth` makes a full repository shallow: every commit
/// behind the fetched one is cut off from every ref, a snapshot's too, and
/// the next `gc` would delete it, so every form is refused. One repository
/// per form.
const SHALLOW: &[&str] = &[
    "git fetch -q --depth=1 origin main",
    "git pull -q --depth=1 origin main",
    "git fetch -q --shallow-exclude=old origin main",
    "git fetch -q --deepen=1 origin main",
];

#[tokio::test(flavor = "multi_thread")]
async fn r7_a_shallow_fetch_is_refused_and_loses_no_history() {
    let script = SHALLOW.iter().enumerate().flat_map(|(i, line)| {
        let dir = format!("r{i}");
        [
            in_dir(&dir, line),
            in_dir(&dir, "git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ]
    });
    let d = Daemon::start_with(script, |f| bot_toml(f, "developer", GIT_OPEN)).await;
    let repos = tempfile::tempdir().unwrap();
    let server = GitServer::start(repos.path());
    let top = tempfile::tempdir().unwrap();
    let mut histories = Vec::new();
    for i in 0..SHALLOW.len() {
        let dir = top.path().join(format!("r{i}"));
        std::fs::create_dir(&dir).unwrap();
        repo(&dir);
        // History only its descendants reach: no reflog names these commits.
        let one = only(&dir, "one");
        let two = git(
            &dir,
            &["commit-tree", "-p", &one, "-m", "two", "main^{tree}"],
        );
        let three = git(
            &dir,
            &["commit-tree", "-p", &two, "-m", "three", "main^{tree}"],
        );
        git(&dir, &["reset", "-q", "--hard", &three]);
        let bare = repos.path().join(format!("r{i}.git")).display().to_string();
        git(&dir, &["init", "-q", "--bare", "-b", "main", &bare]);
        let old = format!("{one}:refs/tags/old");
        git(&dir, &["push", "-q", &bare, "main", &old]);
        git(
            &dir,
            &["remote", "add", "origin", &server.url(&format!("r{i}.git"))],
        );
        assert!(reachable(&dir).contains(&two));
        histories.push((one, two));
    }
    let root = d.link(top.path()).await;
    let (client, mut notes) = d.watcher().await;
    let mut failures = Vec::new();
    for (i, line) in SHALLOW.iter().enumerate() {
        run_to_end(&client, &mut notes, "@developer fetch", "completed").await;
        let results = last_results(&d);
        let dir = root.join(format!("r{i}"));
        let shallow = std::fs::read_to_string(dir.join(".git/shallow")).unwrap_or_default();
        let (one, two) = &histories[i];
        if !results
            .iter()
            .any(|r| r.contains("the history a shallow fetch cuts off"))
        {
            failures.push(format!("{line} wasn't refused: {results:?}"));
        }
        for commit in [one, two] {
            if !kept(&dir, commit) {
                failures.push(format!(
                    "{line}: lost {commit}; .git/shallow {shallow:?}; results {results:?}"
                ));
            }
        }
    }
    drop(server);
    let snaps = snapshots(&client).await;
    assert!(
        failures.is_empty(),
        "{}\nsnapshots: {}",
        failures.join("\n"),
        snaps.len()
    );
}

/// R7-3. A stash entry is any commit `refs/stash`'s reflog names: a bot
/// can put a plain commit there. A restore checks that every entry has an
/// index commit (`^2`), so one plain entry vetoes the whole restore, the
/// real entries and every ref in the snapshot with it.
#[tokio::test(flavor = "multi_thread")]
async fn r7_one_plain_commit_in_the_stash_vetoes_every_restore_of_it() {
    let d = Daemon::start_with(
        [
            in_dir(".", "git update-ref refs/stash main"),
            in_dir(".", "git branch -D x | git stash clear"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let x = only(dir.path(), "x");
    git(dir.path(), &["branch", "x", &x]);
    for text in ["two", "three"] {
        forge_testkit::write(dir.path(), "a.txt", text);
        git(dir.path(), &["stash", "-q"]);
    }
    let stashes = git(dir.path(), &["stash", "list", "--format=%H"]);

    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    let snaps = snapshots(&client).await;
    // Newest first, each one.
    let mut restored = Vec::new();
    for s in &snaps {
        restored.push(restore(&client, s.id).await.map(drop));
    }
    let restored: Result<Vec<()>, _> = restored.into_iter().collect();
    let now = git(&root, &["stash", "list", "--format=%H"]);
    let branch = git(
        &root,
        &["for-each-ref", "--format=%(objectname)", "refs/heads/x"],
    );
    assert!(
        stashes.lines().all(|s| now.contains(s)) && branch == x,
        "restore: {restored:?}\n{results:#?}\nstash before {stashes:?}, after restore {now:?}\n\
         x after restore {branch:?}, was {x}\n{snaps:#?}"
    );
}

/// R7-3b. The same, the plain commit put there by a symbolic ref:
/// `stash clear` deletes through it, here the checked-out `main`. The
/// first command loses nothing as the backstop sees it (`refs/stash` isn't
/// among the refs it watches, so it isn't seen made symbolic), so the only
/// snapshot is the one a plain entry vetoes.
#[tokio::test(flavor = "multi_thread")]
async fn r7_a_stash_cleared_through_a_symref_cant_be_restored() {
    let d = Daemon::start_with(
        [
            in_dir(
                ".",
                "git symbolic-ref refs/stash refs/heads/main && git stash clear",
            ),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    for text in ["two", "three"] {
        forge_testkit::write(dir.path(), "a.txt", text);
        git(dir.path(), &["stash", "-q"]);
    }
    let stashes = git(dir.path(), &["stash", "list", "--format=%H"]);
    let main = git(dir.path(), &["rev-parse", "main"]);

    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    let gone = git(
        &root,
        &["for-each-ref", "--format=%(objectname)", "refs/heads/main"],
    );
    let snaps = snapshots(&client).await;
    let mut restored = Vec::new();
    for s in &snaps {
        restored.push(restore(&client, s.id).await.map(drop));
    }
    // `refs/stash` may still be the symbolic ref: read its reflog file.
    let now = std::fs::read_to_string(root.join(".git/logs/refs/stash")).unwrap_or_default();
    let back = git(
        &root,
        &["for-each-ref", "--format=%(objectname)", "refs/heads/main"],
    );
    assert!(
        back == main && stashes.lines().all(|s| now.contains(s)),
        "main after the bot {gone:?}, after restore {back:?} (was {main})\n\
         stash before {stashes:?}, reflog after restore {now:?}\nrestore {restored:?}\n\
         {snaps:#?}\n{results:#?}"
    );
}

/// R7-3c. With the stash's newest entry broken (its commit gone), the
/// backstop records no stash at all, and only a command the classifier
/// says names the stash is refused. `stash pop` isn't one: it drops an
/// intact older entry that nothing keeps.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "review 7 B6, open: a loss older than the backstop (docs/PROGRESS.md)"]
async fn r7_a_broken_stash_top_lets_an_older_entry_go() {
    let d = Daemon::start_with(
        [
            in_dir(".", "git stash pop -q 'stash@{1}'"),
            in_dir(".", "git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    for text in ["two", "three", "four"] {
        forge_testkit::write(dir.path(), "a.txt", text);
        git(dir.path(), &["stash", "-q"]);
    }
    let older = git(dir.path(), &["rev-parse", "stash@{1}"]);
    let gone = "1111111111111111111111111111111111111111\n";
    std::fs::write(dir.path().join(".git/refs/stash"), gone).unwrap();

    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer pop", "completed").await;
    let results = last_results(&d);
    assert!(
        kept(&root, &older),
        "lost {older}\n{results:#?}\n{:#?}",
        snapshots(&client).await
    );
}

/// R7-4. `branch -m a a/b` loses no commit (the reflog moves with it) but
/// deletes `refs/heads/a`, so a snapshot keeps it; restoring it can't
/// create `a` beside `a/b`.
#[tokio::test(flavor = "multi_thread")]
async fn r7_a_branch_renamed_under_itself_cant_be_restored() {
    let d = Daemon::start_with(
        [in_dir(".", "git branch -m a a/b"), FakeTurn::text("Done.")],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let a = only(dir.path(), "a");
    git(dir.path(), &["branch", "a", &a]);
    let _root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let snaps = snapshots(&client).await;
    let restored = match snaps.first() {
        Some(s) => Some(restore(&client, s.id).await),
        None => None,
    };
    assert!(
        restored.as_ref().is_none_or(Result::is_ok),
        "{restored:?}\n{snaps:#?}\n{:#?}",
        last_results(&d)
    );
}

/// R7-5 (probe). Deleting `HEAD` itself: the repository can't be read
/// after, so the snapshot is kept whole, but it names no ref, and
/// what only `HEAD`'s reflog kept (detached work) isn't kept.
#[tokio::test(flavor = "multi_thread")]
async fn r7_head_deleted_with_its_reflog() {
    let d = Daemon::start_with(
        [
            in_dir(
                ".",
                "git update-ref -d refs/heads/x | git update-ref --no-deref -d HEAD",
            ),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let x = only(dir.path(), "x");
    git(dir.path(), &["branch", "x", &x]);
    // Work on a detached HEAD, left behind: only HEAD's reflog has it.
    git(dir.path(), &["checkout", "-q", "--detach"]);
    git(
        dir.path(),
        &["commit", "-q", "--allow-empty", "-m", "detached"],
    );
    let detached = git(dir.path(), &["rev-parse", "HEAD"]);
    git(dir.path(), &["checkout", "-q", "main"]);

    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    let head_there = root.join(".git/HEAD").exists();
    // You put HEAD back by hand.
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let snaps = snapshots(&client).await;
    // Newest first, each one.
    let mut restored = Vec::new();
    for s in &snaps {
        restored.push(restore(&client, s.id).await.map(drop));
    }
    let branch = git(
        &root,
        &["for-each-ref", "--format=%(objectname)", "refs/heads/x"],
    );
    git(&root, &["gc", "-q", "--prune=now"]);
    let detached_kept = kept(&root, &detached);
    assert!(
        branch == x,
        "HEAD there after the bot: {head_there}; x after restore {branch:?} (was {x}); \
         detached commit kept: {detached_kept}\nrestore {restored:?}\n{snaps:#?}\n{results:#?}"
    );
}

/// R7-6 (probe). Can a bot run a command from inside `.git`?
#[tokio::test(flavor = "multi_thread")]
async fn r7_a_command_from_inside_the_git_folder() {
    let d = Daemon::start_with(
        [in_dir(".git", "git tag -d v1"), FakeTurn::text("Done.")],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    git(dir.path(), &["tag", "v1"]);
    let _root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    eprintln!("R7-6 results: {results:#?}");
    let snaps = snapshots(&client).await;
    if let Some(s) = snaps.first() {
        let restored = restore(&client, s.id).await;
        assert!(restored.is_ok(), "{restored:?}\n{snaps:#?}");
    }
}
