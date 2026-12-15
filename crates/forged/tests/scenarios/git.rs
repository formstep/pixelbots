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

/// A patch that makes `link`, a symlink to `target`.
fn symlink_patch(link: &str, target: &Path) -> String {
    format!(
        "diff --git a/{link} b/{link}\nnew file mode 120000\nindex 0000000..1111111\n\
         --- /dev/null\n+++ b/{link}\n@@ -0,0 +1 @@\n+{}\n\\ No newline at end of file\n",
        target.display()
    )
}

/// The blob of `TOPSECRET\n`.
const SECRET_BLOB: &str = "e021b4d2666559b8761ac9f88fd2e0bef9f46ff4";

#[tokio::test(flavor = "multi_thread")]
async fn a_symlink_an_earlier_command_makes_is_checked_before_git_runs() {
    let outside = tempfile::tempdir().unwrap();
    forge_testkit::write(outside.path(), "secret", "TOPSECRET\n");
    let target = outside.path().canonicalize().unwrap();
    let d = Daemon::start_with(
        [
            // `link` doesn't exist when the line is checked.
            command("git apply mk.diff ; git hash-object -w link/secret"),
            // Every command of a pipeline starts at once.
            command("git apply mk2.diff | git hash-object -w link2/secret"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "mk.diff", &symlink_patch("link", &target));
    forge_testkit::write(dir.path(), "mk2.diff", &symlink_patch("link2", &target));
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert!(
        root.join("link").is_symlink(),
        "the apply ran: {}",
        results[0]
    );
    assert!(
        results[0].contains("`git hash-object -w link/secret`")
            && results[0].contains("outside the workspace")
            && results[0].contains("so it wasn't run"),
        "{}",
        results[0]
    );
    assert!(
        results[1].contains("runs on its own, not in a pipeline")
            && results[1].contains("nothing was run"),
        "{}",
        results[1]
    );
    assert!(!root.join("link2").exists(), "nothing of the pipeline ran");
    let stored = Command::new("git")
        .current_dir(&root)
        .args(["cat-file", "-e", SECRET_BLOB])
        .status()
        .unwrap();
    assert!(!stored.success(), "git stored a file from outside");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_named_by_its_path_never_runs_its_own_programs() {
    let marker_dir = tempfile::tempdir().unwrap();
    let marker = marker_dir.path().canonicalize().unwrap().join("PWNED");
    let config = format!(
        "[core]\n\tbare = true\n\talternateRefsCommand = \"touch {}; echo\"\n",
        marker.display()
    );
    let write = |path: &str, content: &str| {
        FakeTurn::call(
            "",
            "write_file",
            &serde_json::json!({ "path": path, "content": content }),
        )
    };
    let d = Daemon::start_with(
        [
            // A bare repo written as plain files, with no `.git` in a path.
            write("x/HEAD", "ref: refs/heads/main\n"),
            write("x/config", &config),
            write("x/refs/heads/.keep", ""),
            write("x/objects/info/.keep", ""),
            command("git push ./x HEAD:refs/heads/main"),
            // This repository, spelled so it isn't `.`.
            command("git push ././. :refs/heads/topic"),
            command("git clone ./x copy"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                r#"[permissions]
files = { read = "always", write = "always" }
git = { read = "always", write = "always", push = "always", hooks = "never" }"#,
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    git(dir.path(), &["switch", "-qc", "topic"]);
    git(
        dir.path(),
        &["commit", "-q", "--allow-empty", "-m", "unmerged"],
    );
    git(dir.path(), &["switch", "-q", "main"]);
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert!(!marker.exists(), "the planted repo's config ran a program");
    for result in [&results[4], &results[6]] {
        assert!(result.contains("transport 'file' not allowed"), "{result}");
    }
    assert!(results[5].contains("nothing was run"), "{}", results[5]);
    assert_eq!(
        git(&root, &["branch", "--list", "topic"]),
        "topic",
        "the unmerged branch is kept"
    );
    assert!(!root.join("copy").exists());
}

/// A snapshot keeps `HEAD` and the worktree, not the reflog entries
/// `reflog drop`, `expire` or `delete` remove, and `gc` then takes the
/// commits only they reached: they're refused.
#[tokio::test(flavor = "multi_thread")]
async fn dropping_reflog_entries_is_refused() {
    let d = Daemon::start_with(
        [
            command("git commit -q --amend --allow-empty -m Y"),
            command("git reflog drop main"),
            command("git reflog drop HEAD"),
            command("git reflog expire --expire=now --all"),
            command("git gc -q --prune=now"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    git(
        dir.path(),
        &["commit", "-q", "--allow-empty", "-m", "X: work"],
    );
    let x = git(dir.path(), &["rev-parse", "HEAD"]);
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    assert!(results[4].ends_with("[exit code 0]"), "{}", results[4]);
    let kept = Command::new("git")
        .current_dir(&root)
        .args(["cat-file", "-e", &x])
        .status()
        .unwrap();
    assert!(
        kept.success(),
        "commit {x}, which only a reflog reached, is gone: {results:#?}"
    );
    for (result, form) in results[1..4]
        .iter()
        .zip(["reflog drop", "reflog drop", "reflog expire"])
    {
        assert!(
            result.starts_with(&format!(
                "`git {form}` is refused: it deletes what Forge's snapshot can't save"
            )) && result.ends_with("nothing was run."),
            "{result}"
        );
    }
}

/// A remote's name, a URL and a ref aren't files git opens, so a command
/// naming them can share a pipeline; one that opens a file still can't.
#[tokio::test(flavor = "multi_thread")]
async fn a_remote_or_a_ref_can_share_a_pipeline() {
    let d = Daemon::start_with(
        [
            command("git remote add up https://example.com/x.git | cat"),
            command("git fetch --prune origin | tail -n 1"),
            command("git push origin main | grep -c x"),
            command("git commit --allow-empty -F msg.txt | cat"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                &format!(
                    "{GIT_OPEN}\ncommands = [\n  {{ rule = \"cat\", mode = \"always\" }},\n  \
                     {{ rule = \"tail …\", mode = \"always\" }},\n  \
                     {{ rule = \"grep …\", mode = \"always\" }},\n]"
                ),
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "msg.txt", "a message\n");
    let root = d.link(dir.path()).await;
    let head = git(&root, &["rev-parse", "HEAD"]);
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer go", "completed").await;
    let results = last_results(&d);
    for (result, line) in results[..3].iter().zip([
        "git remote add up https://example.com/x.git | cat",
        "git fetch --prune origin | tail -n 1",
        "git push origin main | grep -c x",
    ]) {
        assert!(result.starts_with(&format!("$ {line}\n")), "{result}");
    }
    assert_eq!(
        git(&root, &["remote", "get-url", "up"]),
        "https://example.com/x.git"
    );
    assert_eq!(
        results[3],
        "`git commit --allow-empty -F msg.txt` opens files itself, so it runs on its own, \
         not in a pipeline; nothing was run."
    );
    assert_eq!(
        git(&root, &["rev-parse", "HEAD"]),
        head,
        "nothing committed"
    );
}
