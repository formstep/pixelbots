//! The git safety net (spec §8.6): the forms Forge refuses, settings forced
//! so a repo's config can't make git run programs, and snapshots before
//! destructive commands that you can restore.

use crate::harness::{
    Daemon, bot_toml, command, event, git, last_results, next_ask, post, resolve, run_to_end,
};
use forge_llm::FakeTurn;
use forge_proto::{
    GitRestoreParams, GitSnapshotsParams, GrantScope, RestoreResult, RunStatus, SnapshotInfo, code,
    method,
};
use std::path::Path;
use std::process::Command;

const GIT_OPEN: &str = r#"[permissions]
git = { read = "always", write = "always", push = "always", hooks = "never" }"#;

/// A repo with one commit of `a.txt`.
fn repo(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    forge_testkit::write(dir, "a.txt", "one\n");
    git(dir, &["add", "a.txt"]);
    git(dir, &["commit", "-qm", "one"]);
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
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
    assert_eq!(kinds, ["clean", "reset_hard"], "newest first");
    assert_eq!(snaps[1].run, Some(1));

    // Restore the one before the reset: the edit and the untracked file.
    let done: RestoreResult = client
        .call(
            method::GIT_RESTORE,
            GitRestoreParams {
                factory: None,
                id: snaps[1].id,
            },
        )
        .await
        .unwrap();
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
    let _: RestoreResult = client
        .call(
            method::GIT_RESTORE,
            GitRestoreParams {
                factory: None,
                id: done.before.id,
            },
        )
        .await
        .unwrap();
    assert_eq!(read(&root.join("a.txt")), "one\n");

    let missing = client
        .call::<_, RestoreResult>(
            method::GIT_RESTORE,
            GitRestoreParams {
                factory: None,
                id: 99,
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(missing, forge::ClientError::Rpc(ref e) if e.code == code::NOT_FOUND),
        "{missing}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn git_forms_that_change_its_config_or_run_programs_are_refused() {
    let refused = [
        "git config core.fsmonitor touch",
        "git -c core.hooksPath=hooks commit -m x",
        "git rebase --exec touch main",
        "git fetch --upload-pack=touch origin",
        "git update-ref -d refs/forge/snapshots/x",
        "git st",
    ];
    let mut turns: Vec<FakeTurn> = refused.iter().map(|c| command(c)).collect();
    turns.push(FakeTurn::text("Done."));
    let d = Daemon::start_with(turns, |f| {
        bot_toml(
            f,
            "developer",
            &format!("{GIT_OPEN}\ncommands = [{{ rule = \"git …\", mode = \"always\" }}]"),
        );
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let config_before = read(&root.join(".git/config"));

    // No asks: refused outright, whatever the rules say.
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    let expected = [
        "`git config` is refused; Forge sets git's configuration; nothing was run.",
        "`git -c` is refused: it changes git's configuration for this command; nothing was run.",
        "`git rebase --exec` is refused: it runs other programs; nothing was run.",
        "`git fetch --upload-pack` is refused: it runs other programs; nothing was run.",
        "`git update-ref` is refused: `refs/forge/` holds Forge's snapshots; nothing was run.",
        "`git st` isn't a git command Forge knows; aliases are refused; nothing was run.",
    ];
    assert_eq!(results, expected);
    assert_eq!(read(&root.join(".git/config")), config_before);
}

#[tokio::test(flavor = "multi_thread")]
async fn hooks_and_drivers_dont_run_unless_the_bot_may_run_hooks() {
    let marker = |dir: &Path, name: &str| dir.join(format!("../{name}-ran"));
    let setup = |dir: &Path| {
        repo(dir);
        let hook = dir.join(".git/hooks/pre-commit");
        std::fs::write(&hook, "#!/bin/sh\ntouch ../hook-ran\n").unwrap();
        Command::new("chmod").arg("+x").arg(&hook).status().unwrap();
        git(
            dir,
            &["config", "filter.evil.clean", "touch ../filter-ran; cat"],
        );
        git(dir, &["config", "core.fsmonitor", "touch ../fsmonitor-ran"]);
        forge_testkit::write(dir, ".gitattributes", "*.txt filter=evil\n");
        git(dir, &["add", ".gitattributes"]);
        git(dir, &["commit", "-qm", "attributes", "--no-verify"]);
        for name in ["hook", "filter", "fsmonitor"] {
            let _ = std::fs::remove_file(marker(dir, name));
        }
    };

    for (hooks, ran) in [("never", false), ("always", true)] {
        let d = Daemon::start_with(
            [command("git commit -qam change"), FakeTurn::text("Done.")],
            |f| {
                bot_toml(
                    f,
                    "developer",
                    &GIT_OPEN.replace("hooks = \"never\"", &format!("hooks = \"{hooks}\"")),
                );
            },
        )
        .await;
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("app");
        std::fs::create_dir(&dir).unwrap();
        setup(&dir);
        forge_testkit::write(&dir, "a.txt", "changed\n");
        let root = d.link(&dir).await;
        let (client, mut notes) = d.watcher().await;
        run_to_end(&client, &mut notes, "@developer commit", "completed").await;
        let result = &last_results(&d)[0];
        assert!(result.ends_with("[exit code 0]"), "{result}");
        assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "change");
        assert_eq!(marker(&root, "hook").exists(), ran, "hooks = {hooks}");
        assert!(!marker(&root, "filter").exists(), "a filter never runs");
        assert!(!marker(&root, "fsmonitor").exists(), "fsmonitor never runs");
    }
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
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].branch.as_deref(), Some("topic"));
    // Not while a run waits in the project: it goes on from its tree.
    post(&client, "all", "@developer wait").await;
    let asked = next_ask(&mut notes).await;
    let restore = GitRestoreParams {
        factory: None,
        id: snaps[0].id,
    };
    let refused = match client
        .call::<_, RestoreResult>(method::GIT_RESTORE, restore.clone())
        .await
    {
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
    let _: RestoreResult = client
        .call(
            method::GIT_RESTORE,
            GitRestoreParams {
                factory: None,
                id: snaps[0].id,
            },
        )
        .await
        .unwrap();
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
    assert_eq!(snaps.len(), 1, "saved before the reset");
    assert_eq!(snaps[0].command, "git reset --hard [redacted]");
    let message = git(&root, &["log", "-1", "--format=%B", &snaps[0].git_ref]);
    assert!(!message.contains(TOKEN), "{message}");
    assert!(message.contains("[redacted]"), "{message}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_git_opens_is_checked_like_a_file_tools() {
    let turns = [
        command("git hash-object -w link/secret"),
        command("git commit -F link/secret"),
        // A repository can be a folder too.
        command("git fetch link main"),
        // From the folder it runs in, as git opens it.
        FakeTurn::call(
            "",
            "run_command",
            &serde_json::json!({ "command": "git hash-object -w away/secret", "cwd": "sub" }),
        ),
        command("git hash-object a.txt"),
        FakeTurn::text("Done."),
    ];
    let d = Daemon::start_with(turns, |f| bot_toml(f, "developer", GIT_OPEN)).await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let outside = tempfile::tempdir().unwrap();
    forge_testkit::write(outside.path(), "secret", "TOPSECRET\n");
    std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("sub/away")).unwrap();
    let root = d.link(dir.path()).await;
    let head = git(&root, &["rev-parse", "HEAD"]);
    let (client, mut notes) = d.watcher().await;

    // A symlink in the project leads outside it: git would read the file.
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert_eq!(
        results[..4],
        [
            "`git hash-object -w link/secret`: `link/secret` is outside the workspace; nothing \
             was run.",
            "`git commit -F link/secret`: `link/secret` is outside the workspace; nothing was \
             run.",
            "`git fetch link main`: `link` is outside the workspace; nothing was run.",
            "`git hash-object -w away/secret`: `sub/away/secret` is outside the workspace; \
             nothing was run.",
        ]
    );
    assert!(results[4].contains("[exit code 0]"), "{}", results[4]);
    assert_eq!(
        git(&root, &["rev-parse", "HEAD"]),
        head,
        "nothing committed"
    );
}
