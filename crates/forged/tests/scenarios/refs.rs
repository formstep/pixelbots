//! The refs and reflogs that keep commits (spec §8.6): what a fetch moves
//! by force or prunes, by the refspecs it's given or those in your git
//! config, and the reflog entries a config can't have `gc` expire.

use crate::git::{GIT_OPEN, GitServer, repo};
use crate::harness::{Daemon, bot_toml, command, git, last_results, run_to_end};
use forge_llm::FakeTurn;
use forge_proto::{GitSnapshotsParams, SnapshotInfo, method};
use std::path::Path;
use std::process::Command;

/// A commit only the ref made for it will reach: no reflog holds it.
pub(crate) fn only(dir: &Path, name: &str) -> String {
    git(
        dir,
        &["commit-tree", "-p", "main", "-m", name, "main^{tree}"],
    )
}

/// Whether the repository in `dir` still has `commit`.
pub(crate) fn kept(dir: &Path, commit: &str) -> bool {
    Command::new("git")
        .current_dir(dir)
        .args(["cat-file", "-e", commit])
        .status()
        .expect("git runs")
        .success()
}

/// A command run in a folder of the project.
pub(crate) fn in_dir(dir: &str, line: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "run_command",
        &serde_json::json!({ "command": line, "cwd": dir }),
    )
}

/// A tag keeps no reflog: a fetch that moves tags by force, with a `+`
/// refspec, `--force` or `--tags --force`, loses the commits only they
/// reached. A snapshot keeps them.
#[tokio::test(flavor = "multi_thread")]
async fn a_fetch_that_moves_tags_by_force_keeps_their_commits() {
    let d = Daemon::start_with(
        [
            command("git fetch origin +refs/tags/v1:refs/tags/v1"),
            command("git fetch -f origin tag v2"),
            command("git pull --no-rebase origin +main:tags/v3"),
            // Every tag.
            command("git fetch --tags --force origin"),
            command("git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let repos = tempfile::tempdir().unwrap();
    let server = GitServer::start(repos.path());
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let tags = ["v1", "v2", "v3", "v4", "v5"];
    for tag in tags {
        git(dir.path(), &["tag", tag]);
    }
    git(
        repos.path(),
        &["init", "-q", "--bare", "-b", "main", "r.git"],
    );
    let bare = repos.path().join("r.git").display().to_string();
    git(dir.path(), &["push", "-q", &bare, "main", "--tags"]);
    git(
        dir.path(),
        &["remote", "add", "origin", &server.url("r.git")],
    );
    // Here, each tag is moved to a commit only it reaches, some annotated.
    let lost: Vec<String> = tags
        .iter()
        .enumerate()
        .map(|(i, tag)| {
            let commit = only(dir.path(), tag);
            let annotated: &[&str] = if i % 2 == 1 {
                &["-a", "-m", "mine"]
            } else {
                &[]
            };
            git(
                dir.path(),
                &[&["tag", "-f"][..], annotated, &[tag, &commit]].concat(),
            );
            commit
        })
        .collect();
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer sync", "completed").await;
    drop(server);
    let results = last_results(&d);
    for result in &results[..4] {
        assert!(
            result.contains("forge: saved your work as refs/forge/snapshots/"),
            "{result}"
        );
    }
    let main = git(&root, &["rev-parse", "main"]);
    for (tag, commit) in tags.iter().zip(&lost) {
        let now = git(&root, &["rev-parse", &format!("{tag}^{{commit}}")]);
        assert_eq!(now, main, "{tag} was moved: {results:#?}");
        assert!(kept(&root, commit), "{tag}'s commit is gone: {results:#?}");
    }
    let snaps: Vec<SnapshotInfo> = client
        .call(
            method::GIT_SNAPSHOTS,
            GitSnapshotsParams {
                factory: None,
                limit: 10,
            },
        )
        .await
        .unwrap();
    let kinds: Vec<&str> = snaps.iter().map(|s| s.kind.as_str()).collect();
    assert_eq!(kinds, ["delete_ref"; 4]);
}

/// `symbolic-ref` replaces the ref it sets, a tag too, which keeps no
/// reflog: a snapshot keeps the commit it pointed at.
#[tokio::test(flavor = "multi_thread")]
async fn a_ref_made_symbolic_keeps_its_commit() {
    let d = Daemon::start_with(
        [
            command("git symbolic-ref refs/tags/v1 refs/heads/main"),
            command("git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let lost = only(dir.path(), "v1");
    git(dir.path(), &["tag", "v1", &lost]);
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    assert!(
        results[0].contains("forge: saved your work as refs/forge/snapshots/"),
        "{results:#?}"
    );
    assert_eq!(
        git(&root, &["rev-parse", "v1"]),
        git(&root, &["rev-parse", "main"])
    );
    assert!(kept(&root, &lost), "v1's commit is gone: {results:#?}");
}

/// git follows the refspecs in your config (`remote.<name>.fetch`) on
/// every fetch, and fetches every tag if it says so
/// (`remote.<name>.tagOpt`): Forge checks them as it checks those a
/// command gives. A tag they move is saved; pruning by one that writes
/// local refs, or any fetch by one that writes into `refs/forge/`, is
/// refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_fetch_by_the_refspecs_in_your_config_is_checked_too() {
    let d = Daemon::start_with(
        [
            in_dir("moves", "git fetch origin"),
            in_dir("forced", "git fetch -f origin"),
            in_dir("prunes", "git fetch --prune origin"),
            in_dir("prunes", "git remote prune origin"),
            in_dir("prunes", "git remote update --prune"),
            in_dir("forge", "git fetch origin"),
            in_dir("forge", "git fetch --prune origin"),
            in_dir("moves", "git gc -q --prune=now"),
            in_dir("forced", "git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let repos = tempfile::tempdir().unwrap();
    let server = GitServer::start(repos.path());
    let src = repos.path().join("src");
    std::fs::create_dir(&src).unwrap();
    repo(&src);
    git(&src, &["tag", "t"]);
    git(&src, &["update-ref", "refs/forge/snapshots/theirs", "HEAD"]);
    git(
        repos.path(),
        &["init", "-q", "--bare", "-b", "main", "r.git"],
    );
    let bare = repos.path().join("r.git").display().to_string();
    git(
        &src,
        &[
            "push",
            "-q",
            &bare,
            "main",
            "--tags",
            "refs/forge/*:refs/forge/*",
        ],
    );
    let top = tempfile::tempdir().unwrap();
    let clone = |name: &str, config: &[&str]| {
        git(top.path(), &["clone", "-q", &bare, name]);
        let dir = top.path().join(name);
        git(&dir, &["remote", "set-url", "origin", &server.url("r.git")]);
        git(&dir, &[&["config"][..], config].concat());
        dir
    };
    let moves = clone(
        "moves",
        &["--add", "remote.origin.fetch", "+refs/tags/*:refs/tags/*"],
    );
    let forced = clone("forced", &["remote.origin.tagOpt", "--tags"]);
    let prunes = clone(
        "prunes",
        &["--add", "remote.origin.fetch", "refs/tags/*:refs/tags/*"],
    );
    let forge = clone("forge", &["remote.origin.fetch", "+refs/*:refs/*"]);
    let mut lost = Vec::new();
    for dir in [&moves, &forced] {
        let commit = only(dir, "mine");
        git(dir, &["tag", "-f", "t", &commit]);
        lost.push(commit);
    }
    let mine = only(&prunes, "mine");
    git(&prunes, &["tag", "mine", &mine]);
    git(&forge, &["update-ref", "refs/forge/snapshots/mine", "HEAD"]);
    // git won't fetch into the branch checked out.
    git(&forge, &["switch", "-q", "--detach"]);
    let root = d.link(top.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer sync", "completed").await;
    drop(server);
    let results = last_results(&d);
    for result in &results[..2] {
        assert!(
            result.contains("forge: saved your work as refs/forge/snapshots/"),
            "{result}"
        );
    }
    for (result, command) in
        results[2..5]
            .iter()
            .zip(["fetch --prune", "remote prune", "remote update --prune"])
    {
        assert!(
            result.contains(&format!(
                "`git {command}` is refused: `remote.origin.fetch = refs/tags/*:refs/tags/*` \
                 in your git config makes it delete local branches or tags"
            )),
            "{result}"
        );
    }
    for (result, command) in results[5..7].iter().zip(["fetch", "fetch --prune"]) {
        assert!(
            result.contains(&format!(
                "`git {command}` is refused: `remote.origin.fetch = +refs/*:refs/*` in your \
                 git config makes it write into `refs/forge/`"
            )),
            "{result}"
        );
    }
    for (dir, commit) in [&moves, &forced].into_iter().zip(&lost) {
        let dir = root.join(dir.file_name().unwrap());
        assert_eq!(
            git(&dir, &["rev-parse", "t"]),
            git(&dir, &["rev-parse", "main"]),
            "the tag was moved: {results:#?}"
        );
        assert!(kept(&dir, commit), "{commit} is gone: {results:#?}");
    }
    assert_eq!(git(&root.join("prunes"), &["rev-parse", "mine"]), mine);
    let forge_refs = git(
        &root.join("forge"),
        &["for-each-ref", "--format=%(refname)", "refs/forge"],
    );
    assert_eq!(forge_refs, "refs/forge/snapshots/mine", "{results:#?}");
}

/// A reflog keeps the commits a branch or `HEAD` no longer reaches, and
/// the stash's entries. A config that expires its entries at once
/// (`gc.reflogExpire`, `gc.<pattern>.reflogExpire`) or keeps none
/// (`core.logAllRefUpdates`) would let `gc` and `maintenance` take them:
/// for a bot, entries never expire and every branch keeps a reflog.
#[tokio::test(flavor = "multi_thread")]
async fn a_reflog_keeps_its_commits_whatever_your_config_says() {
    let d = Daemon::start_with(
        [
            in_dir("expire", "git gc -q --prune=now"),
            in_dir("patterns", "git maintenance run --task=reflog-expire"),
            in_dir("patterns", "git gc -q --prune=now"),
            in_dir("unlogged", "git branch -f topic main"),
            in_dir("unlogged", "git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    // Yours, for every repository.
    forge_testkit::write(
        d.home.path(),
        ".gitconfig",
        "[gc]\n\treflogExpire = now\n\treflogExpireUnreachable = now\n",
    );
    let top = tempfile::tempdir().unwrap();
    let made = |name: &str, config: &[(&str, &str)]| {
        let dir = top.path().join(name);
        std::fs::create_dir(&dir).unwrap();
        repo(&dir);
        for (key, value) in config {
            git(&dir, &["config", key, value]);
        }
        dir
    };
    // A commit only reflogs reach: made, then reset away.
    let reset_away = |dir: &Path| {
        git(dir, &["commit", "-q", "--allow-empty", "-m", "two"]);
        let commit = git(dir, &["rev-parse", "HEAD"]);
        git(dir, &["reset", "-q", "--hard", "HEAD~1"]);
        commit
    };
    let expire = made("expire", &[]);
    let patterns = made(
        "patterns",
        &[
            ("gc.*.reflogExpire", "now"),
            ("gc.*.reflogExpireUnreachable", "now"),
            ("gc.refs/stash.reflogExpire", "now"),
        ],
    );
    let unlogged = made("unlogged", &[("core.logAllRefUpdates", "false")]);
    let mut lost = vec![
        ("expire", reset_away(&expire)),
        ("patterns", reset_away(&patterns)),
    ];
    // Two stash entries: the older is in the stash's reflog only.
    for text in ["two", "three"] {
        forge_testkit::write(&patterns, "a.txt", text);
        git(&patterns, &["stash", "-q"]);
    }
    lost.push(("patterns", git(&patterns, &["rev-parse", "stash@{1}"])));
    // A branch without a reflog, which `branch -f` moves off its commit.
    git(&unlogged, &["switch", "-qc", "topic"]);
    git(&unlogged, &["commit", "-q", "--allow-empty", "-m", "two"]);
    lost.push(("unlogged", git(&unlogged, &["rev-parse", "HEAD"])));
    git(&unlogged, &["switch", "-q", "main"]);
    std::fs::remove_dir_all(unlogged.join(".git/logs")).unwrap();
    let root = d.link(top.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    for result in &results {
        assert!(result.ends_with("[exit code 0]"), "{result}");
    }
    for (name, commit) in &lost {
        assert!(
            kept(&root.join(name), commit),
            "{name}: {commit} is gone: {results:#?}"
        );
    }
    let stashes = git(&root.join("patterns"), &["stash", "list"]);
    assert_eq!(stashes.lines().count(), 2, "{stashes}");
}
