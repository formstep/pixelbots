//! Ref names as a Mac's disk takes them (spec §8.6): it ignores case and
//! takes some other letters for ASCII ones, while git compares the names
//! of packed refs byte for byte. A snapshot finds a ref in any case; a
//! name besides ASCII is refused; and a snapshot that can't list the refs
//! stops the command.

use crate::git::{GIT_OPEN, GitServer, repo};
use crate::harness::{Daemon, bot_toml, command, git, last_results, run_to_end};
use crate::refs::{in_dir, kept, only};
use forge_llm::FakeTurn;
use std::path::Path;

/// Two stash entries, newest first: the older is in the stash's reflog
/// only.
fn two_stashes(dir: &Path) -> [String; 2] {
    for text in ["two", "three"] {
        forge_testkit::write(dir, "a.txt", text);
        git(dir, &["stash", "-q"]);
    }
    ["stash@{0}", "stash@{1}"].map(|entry| git(dir, &["rev-parse", entry]))
}

/// A packed ref named in another case: git finds no `refs/TAGS/v1` among
/// the packed refs, so it writes the file `refs/tags/v1`, which hides the
/// packed `v1`, and `gc` takes the commit only `v1` reached; a fetch does
/// so with or without force. The snapshot finds it among all the refs, in
/// any case. `refs/Stash` is the stash, and every entry is saved.
#[tokio::test(flavor = "multi_thread")]
async fn a_ref_named_in_another_case_keeps_its_commit() {
    let d = Daemon::start_with(
        [
            command("git fetch origin +main:refs/TAGS/v1"),
            command("git update-ref refs/Tags/v2 main"),
            command("git fetch origin main:refs/TAGS/v3"),
            command("git update-ref -d refs/Stash"),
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
    git(
        repos.path(),
        &["init", "-q", "--bare", "-b", "main", "r.git"],
    );
    let bare = repos.path().join("r.git").display().to_string();
    git(dir.path(), &["push", "-q", &bare, "main"]);
    git(
        dir.path(),
        &["remote", "add", "origin", &server.url("r.git")],
    );
    let tags = ["v1", "v2", "v3"].map(|tag| {
        let commit = only(dir.path(), tag);
        git(dir.path(), &["tag", tag, &commit]);
        commit
    });
    git(dir.path(), &["pack-refs", "--all"]);
    let stashes = two_stashes(dir.path());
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
    for tag in ["v1", "v2", "v3"] {
        assert_eq!(git(&root, &["rev-parse", tag]), main, "{tag} was moved");
    }
    assert!(
        git(&root, &["stash", "list"]).is_empty(),
        "the stash is gone"
    );
    for commit in tags.iter().chain(&stashes) {
        assert!(kept(&root, commit), "{commit} is gone: {results:#?}");
    }
}

/// A Mac's disk takes `ſ` for `s` and `ﬆ` for `st`: `refs/tagſ/` is
/// `refs/tags/` there and `refs/ſtash` is the stash, which no name Forge
/// compares can tell. A ref whose name isn't ASCII is never written or
/// deleted.
#[tokio::test(flavor = "multi_thread")]
async fn a_ref_named_besides_ascii_is_refused() {
    let d = Daemon::start_with(
        [
            command("git fetch origin '+refs/heads/*:refs/tag\u{17F}/*'"),
            command("git update-ref -d refs/\u{17F}tash"),
            command("git update-ref -d refs/\u{FB06}ash"),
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
    git(
        repos.path(),
        &["init", "-q", "--bare", "-b", "main", "r.git"],
    );
    let bare = repos.path().join("r.git").display().to_string();
    git(dir.path(), &["push", "-q", &bare, "main", "main:v2"]);
    git(
        dir.path(),
        &["remote", "add", "origin", &server.url("r.git")],
    );
    let v2 = only(dir.path(), "v2");
    git(dir.path(), &["tag", "v2", &v2]);
    let stashes = two_stashes(dir.path());
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer sync", "completed").await;
    drop(server);
    let results = last_results(&d);
    for (result, name) in results[..3].iter().zip([
        "fetch refs/tag\u{17F}/*",
        "update-ref refs/\u{17F}tash",
        "update-ref refs/\u{FB06}ash",
    ]) {
        assert!(
            result.contains(&format!(
                "`git {name}` is refused: Forge never lets git write or delete a ref whose \
                 name isn't ASCII"
            )),
            "{result}"
        );
    }
    assert_eq!(git(&root, &["rev-parse", "v2"]), v2);
    assert_eq!(git(&root, &["stash", "list"]).lines().count(), 2);
    for commit in std::iter::once(&v2).chain(&stashes) {
        assert!(kept(&root, commit), "{commit} is gone: {results:#?}");
    }
}

/// A snapshot lists the refs to find those at risk, and reads the stash's
/// reflog for its entries. If git can't (a config `git log` refuses), or a
/// ref a command names leads to a commit that's gone, nothing could be
/// saved: the command doesn't run. A broken ref no command names doesn't
/// stop the others: the snapshot keeps them, and says it can't keep that
/// one.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_whose_snapshot_cant_find_the_refs_doesnt_run() {
    let d = Daemon::start_with(
        [
            in_dir("broken", "git tag -d gone"),
            in_dir("broken", "git tag -d v1"),
            in_dir("dates", "git stash clear"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let top = tempfile::tempdir().unwrap();
    let broken = top.path().join("broken");
    let dates = top.path().join("dates");
    for dir in [&broken, &dates] {
        std::fs::create_dir(dir).unwrap();
        repo(dir);
    }
    let v1 = only(&broken, "v1");
    git(&broken, &["tag", "v1", &v1]);
    forge_testkit::write(
        &broken,
        ".git/refs/tags/gone",
        "1234567890123456789012345678901234567890\n",
    );
    let stashes = two_stashes(&dates);
    git(&dates, &["config", "log.date", "nonsense"]);
    let root = d.link(top.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    for (result, command) in [
        (&results[0], "git tag -d gone"),
        (&results[2], "git stash clear"),
    ] {
        assert!(
            result.contains(&format!("no snapshot could be saved before `{command}`")),
            "{result}"
        );
    }
    assert!(
        git(
            &root.join("broken"),
            &["for-each-ref", "--format=%(refname)", "refs/tags/gone"]
        )
        .contains("gone"),
        "{results:#?}"
    );
    // `git stash list` would read the config too.
    assert_eq!(
        git(&root.join("dates"), &["rev-parse", "stash@{1}"]),
        stashes[1]
    );
    let deleted = &results[1];
    assert!(
        deleted.contains(
            "refs/tags/gone leads to an object that isn't in the repository; \
             no snapshot can keep it"
        ) && deleted.contains("forge: saved your work as refs/forge/snapshots/"),
        "{deleted}"
    );
    git(
        &root.join("broken"),
        &["update-ref", "-d", "refs/tags/gone"],
    );
    git(&root.join("broken"), &["gc", "-q", "--prune=now"]);
    assert!(kept(&root.join("broken"), &v1), "{deleted}");
}
