//! The safety net's invariant (spec §8.6): whatever git command a bot
//! runs, followed by the hardest prune it can run, every commit reachable
//! before is still reachable, from a ref or a snapshot, and restoring the
//! snapshots puts back every ref it lost. One line per command, in a copy
//! of one repository: the reviews' reproducers among them, refused or not.

use crate::git::{GIT_OPEN, GitServer, repo};
use crate::harness::{Daemon, bot_toml, git, last_results, run_to_end};
use crate::refs::{in_dir, only};
use forge_llm::FakeTurn;
use forge_proto::{GitRestoreParams, GitSnapshotsParams, RestoreResult, SnapshotInfo, method};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// Each line, and whether it must keep no snapshot: a command that loses
/// nothing lets its pending snapshot go.
const LINES: &[(&str, bool)] = &[
    // Deleted or moved where no reflog keeps the commit.
    ("git update-ref -d refs/heads/x", false),
    ("git branch -M a b", false),
    ("git branch -C a b", false),
    ("git branch -D x", false),
    ("git tag -d t1", false),
    ("git tag -f t2 main", false),
    ("git update-ref refs/tags/v1 main", false),
    ("git symbolic-ref refs/tags/t2 refs/heads/main", false),
    ("git stash drop", false),
    ("git stash drop 1", false),
    ("git stash drop 'refs/stash@{1}'", false),
    ("git stash clear", false),
    ("git stash pop", false),
    ("git update-ref -d refs/Stash", false),
    (
        "git symbolic-ref refs/heads/s refs/stash && git update-ref -d refs/heads/s",
        false,
    ),
    ("git reset --hard x", false),
    // A prune beside it: the pending snapshot keeps the commits meanwhile.
    ("git branch -D x | git gc -q --prune=now", false),
    ("git tag -d t1 | git gc -q --prune=now", false),
    // A name a Mac's disk folds onto a packed ref hides it.
    ("git fetch origin +main:refs/TAGS/v1", false),
    ("git fetch origin main:refs/TAGS/v1", false),
    (
        "git fetch --refmap='refs/heads/*:refs/TAGS/*' origin v1",
        false,
    ),
    ("git fetch origin 'refs/heads/*:refs/TAGS/*'", false),
    ("git fetch origin", false),
    ("git tag REL/v1 HEAD", false),
    ("git branch TOPIC HEAD", false),
    (
        "git symbolic-ref HEAD refs/TAGS/v1 && git commit -q --allow-empty -m over \
         && git symbolic-ref HEAD refs/heads/main",
        false,
    ),
    // Refused: a name besides ASCII.
    ("git fetch origin '+refs/heads/*:refs/tag\u{17F}/*'", false),
    ("git branch --list --no-list -D \u{17F}tuff", false),
    ("git update-ref ref\u{17F}/forge/snapshots/s1 main", false),
    (
        "git symbolic-ref ref\u{17F}/forge/snapshots/s1 refs/heads/main",
        false,
    ),
    (
        "git symbolic-ref refs/heads/x ref\u{17F}/forge/snapshots/s1 \
         && git update-ref refs/heads/x main",
        false,
    ),
    // Refused: Forge's own refs.
    (
        "git symbolic-ref refs/heads/y refs/FORGE/snapshots/s1",
        false,
    ),
    // Review 7's extra lines.
    ("git branch TOPIC HEAD && git branch -D TOPIC", false),
    (
        "git symbolic-ref refs/stash refs/heads/main && git stash clear",
        false,
    ),
    ("git update-ref refs/stash main && git stash clear", false),
    ("git branch -m x x/y", false),
    ("git branch -M x a", false),
    ("git tag -d t1 v1 v2 rel/v1 rel/x", false),
    ("git stash branch fromstash", false),
    ("git fetch origin +v1:refs/heads/x", false),
    ("git branch -D x a b stuff topic", false),
    ("git update-ref -d refs/heads/x refs/heads/x-later", false),
    ("git branch -d -f x", false),
    ("git stash drop -q && git stash drop -q", false),
    (
        "git checkout -q --detach && git commit -q --allow-empty -m d && git checkout -q main",
        false,
    ),
    // Lose nothing.
    ("git commit -q --allow-empty -m more", true),
    ("git branch new", true),
    ("git tag new", true),
    ("git checkout -q -b topic2", true),
    ("git branch -f x main", true),
    ("git fetch --no-tags origin main", true),
    ("git gc -q --prune=now", true),
];

/// A repository with a ref of each kind, each reaching a commit no other
/// ref does: branches (`topic` packed; `x`, `a` and `b` moved once, so
/// their reflogs keep a commit too), tags (`t1` annotated, `v1`, `v2` and
/// `rel/v1` packed beside a loose `rel/x`), two stash entries, a snapshot
/// of Forge's, and `origin`, which has `main`, branches `v1` and `v2` and
/// a tag `REL/v1`.
fn template(dir: &Path, remote: &Path, url: &str) {
    repo(dir);
    for name in ["x", "a", "b", "stuff", "topic"] {
        let commit = only(dir, name);
        git(dir, &["branch", name, &commit]);
    }
    // Commits only a branch's reflog keeps.
    for name in ["x", "a", "b"] {
        let commit = only(dir, &format!("{name}-later"));
        git(dir, &["branch", "-f", name, &commit]);
    }
    let mine = only(dir, "forge");
    git(dir, &["update-ref", "refs/forge/snapshots/s1", &mine]);
    let t1 = only(dir, "t1");
    git(dir, &["tag", "-a", "-m", "release", "t1", &t1]);
    for name in ["t2", "v1", "v2", "rel/v1"] {
        let commit = only(dir, name);
        git(dir, &["tag", name, &commit]);
    }
    git(dir, &["pack-refs", "--all"]);
    git(dir, &["tag", "rel/x", "main"]);
    for text in ["two", "three"] {
        forge_testkit::write(dir, "a.txt", text);
        git(dir, &["stash", "-q"]);
    }
    let bare = remote.display().to_string();
    git(dir, &["init", "-q", "--bare", "-b", "main", &bare]);
    let push = ["main", "main:v1", "main:v2", "main:refs/tags/REL/v1"];
    git(dir, &[&["push", "-q", bare.as_str()][..], &push].concat());
    git(dir, &["remote", "add", "origin", url]);
}

/// Every commit reachable from a ref or a reflog.
fn reachable(dir: &Path) -> HashSet<String> {
    git(dir, &["rev-list", "--all", "--reflog"])
        .lines()
        .map(String::from)
        .collect()
}

/// Every local ref and the commit it leads to.
fn local_refs(dir: &Path) -> BTreeMap<String, String> {
    let format = "--format=%(refname) %(objectname) %(*objectname)";
    git(dir, &["for-each-ref", format])
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            let name = fields.next()?;
            let object = fields.next()?;
            let peeled = fields.next().filter(|p| !p.is_empty());
            let local = !name.starts_with("refs/remotes/")
                && !name.starts_with("refs/forge/")
                && name != "refs/stash";
            local.then(|| (name.to_string(), peeled.unwrap_or(object).to_string()))
        })
        .collect()
}

/// The commits in a ref's reflog; none if it has none, or isn't there.
fn reflog(dir: &Path, name: &str) -> Vec<String> {
    let out = std::process::Command::new("git")
        .args(["log", "-g", "--format=%H", name, "--"])
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git runs");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(String::from)
        .collect()
}

fn stash(dir: &Path) -> Vec<String> {
    git(dir, &["stash", "list", "--format=%H"])
        .lines()
        .map(String::from)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn no_command_loses_a_commit_and_a_restore_puts_its_refs_back() {
    let script = LINES.iter().enumerate().flat_map(|(i, (line, _))| {
        let dir = format!("r{i}");
        [
            in_dir(&dir, line),
            in_dir(&dir, "git gc -q --prune=now"),
            in_dir(&dir, "git maintenance run --task=gc"),
            FakeTurn::text("Done."),
        ]
    });
    let d = Daemon::start_with(script, |f| bot_toml(f, "developer", GIT_OPEN)).await;
    let repos = tempfile::tempdir().unwrap();
    let server = GitServer::start(repos.path());
    let top = tempfile::tempdir().unwrap();
    let seed = repos.path().join("seed");
    std::fs::create_dir(&seed).unwrap();
    template(&seed, &repos.path().join("r.git"), &server.url("r.git"));
    for i in 0..LINES.len() {
        let copied = std::process::Command::new("cp")
            .args(["-R"])
            .arg(&seed)
            .arg(top.path().join(format!("r{i}")))
            .status()
            .unwrap();
        assert!(copied.success());
    }
    let root = d.link(top.path()).await;
    let (client, mut notes) = d.watcher().await;
    let mut failures = Vec::new();
    for (i, (line, keeps_nothing)) in LINES.iter().enumerate() {
        let dir = root.join(format!("r{i}"));
        let (before, refs, stashes) = (reachable(&dir), local_refs(&dir), stash(&dir));
        let logs: BTreeMap<&String, Vec<String>> =
            refs.keys().map(|name| (name, reflog(&dir, name))).collect();
        run_to_end(&client, &mut notes, "@developer go", "completed").await;
        let results = last_results(&d);
        let after = reachable(&dir);
        let lost: Vec<&String> = before.difference(&after).collect();
        if !lost.is_empty() {
            failures.push(format!("{line}: lost {lost:?}\n{results:#?}"));
        }
        let snaps: Vec<SnapshotInfo> = client
            .call(
                method::GIT_SNAPSHOTS,
                GitSnapshotsParams {
                    factory: None,
                    limit: 500,
                },
            )
            .await
            .unwrap();
        let run = u64::try_from(i + 1).unwrap();
        let ours: Vec<&SnapshotInfo> = snaps.iter().filter(|s| s.run == Some(run)).collect();
        if *keeps_nothing && !ours.is_empty() {
            failures.push(format!("{line}: kept {} snapshots", ours.len()));
        }
        // Newest first: each restore puts back what its command changed.
        for snap in ours {
            let params = GitRestoreParams {
                factory: None,
                id: snap.id,
            };
            let restored: Result<RestoreResult, _> = client.call(method::GIT_RESTORE, params).await;
            if let Err(e) = restored {
                failures.push(format!("{line}: restoring {}: {e}", snap.git_ref));
            }
        }
        let now = local_refs(&dir);
        for (name, commit) in &refs {
            let moved_with_its_reflog = || reflog(&dir, name).contains(commit);
            // A branch renamed: a new one holds its commit and its reflog.
            let renamed = || {
                !name.starts_with("refs/tags/")
                    && !now.contains_key(name)
                    && now.iter().any(|(other, at)| {
                        let log = reflog(&dir, other);
                        !refs.contains_key(other)
                            && at == commit
                            && logs[name].iter().all(|c| log.contains(c))
                    })
            };
            if now.get(name) != Some(commit) && !moved_with_its_reflog() && !renamed() {
                failures.push(format!(
                    "{line}: {name} is {:?} after the restore, not {commit}",
                    now.get(name)
                ));
            }
        }
        let back = stash(&dir);
        for entry in stashes.iter().filter(|e| !back.contains(e)) {
            failures.push(format!("{line}: stash entry {entry} isn't back"));
        }
    }
    drop(server);
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
