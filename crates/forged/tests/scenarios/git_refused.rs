//! What the git safety net refuses (spec §8.6): forms that change git's
//! config or run programs, a repository named by its path, dropping reflog
//! entries and pruning local refs; and the settings forced so a repo's
//! config can't make git run programs.

use crate::git::{GIT_OPEN, GitServer, read, repo};
use crate::harness::{Daemon, bot_toml, command, git, last_results, run_to_end};
use forge_llm::FakeTurn;
use std::path::Path;
use std::process::Command;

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
            // A bare repo written as plain files, with no `.git` in a path:
            // its `HEAD` the file tools refuse (here, another), so it's
            // there already.
            write("y/HEAD", "ref: refs/heads/main\n"),
            write("x/config", &config),
            write("x/refs/heads/.keep", ""),
            write("x/objects/info/.keep", ""),
            command("git push ./x HEAD:refs/heads/main"),
            // This repository, spelled so it isn't `.`: `././.` is the
            // workspace's own folder, which the file check refuses before
            // git starts, whatever `protocol.file.allow` says.
            command("git push ././. :refs/heads/topic"),
            command("git clone ./x copy"),
            // This repository through a symlink, which the file check
            // allows: `protocol.file.allow` stops it.
            command("git push self :refs/heads/topic"),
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
    std::os::unix::fs::symlink(".", dir.path().join("self")).unwrap();
    std::fs::create_dir(dir.path().join("x")).unwrap();
    std::fs::write(dir.path().join("x/HEAD"), "ref: refs/heads/main\n").unwrap();
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert!(!marker.exists(), "the planted repo's config ran a program");
    assert!(results[0].contains("no file named HEAD"), "{}", results[0]);
    for result in [&results[4], &results[6], &results[7]] {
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

/// git starts `git-remote-<name>` from the `PATH` for an address
/// `<name>::<rest>` or a `<name>://` it doesn't know. A bot's command
/// starts none, though the repository's config allows the transport: one
/// that names such an address is refused before git starts, and for a
/// remote that has one, which the command doesn't show, git refuses it.
#[tokio::test(flavor = "multi_thread")]
async fn an_address_starts_no_program_from_the_path() {
    use std::os::unix::fs::PermissionsExt;
    const TYPED: usize = 5;
    let mut d = Daemon::start_with(
        [
            command("git fetch x::y"),
            command("git fetch x://y"),
            command("git pull x::y main"),
            command("git push x::y HEAD"),
            command("git clone x://y copy"),
            command("git fetch helped"),
            command("git pull helped main"),
            command("git push helped HEAD"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let bin = d.home.path().join("bin");
    let ran = d.home.path().canonicalize().unwrap().join("ran");
    std::fs::create_dir_all(&bin).unwrap();
    let helper = bin.join("git-remote-x");
    std::fs::write(&helper, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Your login environment, with the helper on its `PATH`, is read at start.
    d.restart().await;

    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    git(dir.path(), &["config", "protocol.x.allow", "always"]);
    git(dir.path(), &["config", "remote.helped.url", "x::y"]);
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert_eq!(results.len(), TYPED + 3, "{results:#?}");
    for result in &results[..TYPED] {
        assert!(
            result.contains("git starts a program, `git-remote-x`")
                && result.contains("nothing was run"),
            "{result}"
        );
    }
    for result in &results[TYPED..] {
        assert!(result.contains("transport 'x' not allowed"), "{result}");
    }
    assert!(!ran.exists(), "git started the helper: {results:#?}");
    assert!(!root.join("copy").exists());
}

/// A config names a merge strategy (`pull.twohead`, a branch's
/// `mergeOptions`), and for one that isn't its own git starts
/// `git-merge-<name>` from the `PATH`. A bot's merge goes by git's own
/// strategy instead; a rebase, a cherry-pick and a revert, which go by the
/// config's whatever Forge sets, are refused unless they name one.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_strategy_in_the_config_starts_no_program() {
    use std::os::unix::fs::PermissionsExt;
    let mut d = Daemon::start_with(
        [
            command("git merge -m merged topic"),
            command("git cherry-pick other"),
            command("git rebase other"),
            command("git revert --no-edit HEAD~1"),
            command("git pull"),
            command("git cherry-pick --strategy ort other"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let bin = d.home.path().join("bin");
    let ran = d.home.path().canonicalize().unwrap().join("ran");
    std::fs::create_dir_all(&bin).unwrap();
    let strategy = bin.join("git-merge-theirs");
    std::fs::write(&strategy, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
    std::fs::set_permissions(&strategy, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Your login environment, with the strategy on its `PATH`, is read at start.
    d.restart().await;

    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    for branch in ["topic", "other", "main"] {
        if branch == "main" {
            git(dir.path(), &["checkout", "-q", branch]);
        } else {
            git(dir.path(), &["checkout", "-q", "-b", branch, "main"]);
        }
        std::fs::write(dir.path().join(format!("{branch}.txt")), branch).unwrap();
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-q", "-m", branch]);
    }
    git(dir.path(), &["config", "pull.twohead", "theirs"]);
    let options = "--no-ff --strategy=theirs";
    git(dir.path(), &["config", "branch.main.mergeOptions", options]);
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert!(!ran.exists(), "git started the strategy: {results:#?}");
    assert_eq!(results.len(), 6, "{results:#?}");
    for result in [&results[0], &results[5]] {
        assert!(result.ends_with("[exit code 0]"), "{result}");
    }
    assert!(root.join("topic.txt").exists() && root.join("other.txt").exists());
    for result in &results[1..5] {
        assert!(
            result.contains("`pull.twohead` in your git config names a merge strategy"),
            "{result}"
        );
    }
}

/// git starts every program a config's `gc.recentObjectsHook` names before
/// it prunes objects, whatever Forge sets: what prunes is refused.
#[tokio::test(flavor = "multi_thread")]
async fn pruning_is_refused_where_the_config_names_a_hook_for_it() {
    let prunes = ["git gc -q", "git prune", "git maintenance run"];
    let [gc, prune, maintenance] = prunes.map(command);
    let turns = [gc, prune, maintenance, FakeTurn::text("Done.")];
    let d = Daemon::start_with(turns, |f| bot_toml(f, "developer", GIT_OPEN)).await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let hook = "touch ran";
    git(dir.path(), &["config", "gc.recentObjectsHook", hook]);
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer tidy", "completed").await;
    let results = last_results(&d);
    assert_eq!(results.len(), prunes.len(), "{results:#?}");
    for (result, command) in results.iter().zip(prunes) {
        let refused = format!("`{command}` is refused: `gc.recentObjectsHook` in your git config");
        assert!(result.contains(&refused), "{result}");
    }
    assert!(!root.join("ran").exists());
}

/// A push that names no ref sends what your config says, which may be every
/// ref, Forge's snapshots of files no one committed among them.
#[tokio::test(flavor = "multi_thread")]
async fn a_push_is_refused_where_the_config_makes_it_send_snapshots() {
    let pushes = ["git push", "git push origin"];
    let [bare, named] = pushes.map(command);
    let turns = [bare, named, FakeTurn::text("Done.")];
    let d = Daemon::start_with(turns, |f| bot_toml(f, "developer", GIT_OPEN)).await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    for (key, value) in [
        ("remote.origin.url", "https://127.0.0.1:1/x"),
        ("remote.origin.push", "refs/*:refs/*"),
    ] {
        git(dir.path(), &["config", key, value]);
    }
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer push", "completed").await;
    let results = last_results(&d);
    assert_eq!(results.len(), pushes.len(), "{results:#?}");
    for (result, command) in results.iter().zip(pushes) {
        let refused = format!("`{command}` is refused: a remote's `push` in your git config");
        assert!(result.contains(&refused), "{result}");
    }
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
    let kept = forge_testkit::git::command()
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

/// Pruning deletes local branches and tags, reflogs and all, which no
/// snapshot saves: a fetch prunes only remote-tracking branches, and only
/// when told to, whatever your git config says.
#[tokio::test(flavor = "multi_thread")]
async fn a_fetch_never_prunes_local_branches_or_tags() {
    let d = Daemon::start_with(
        [
            // `tag <pattern>` is `refs/tags/<pattern>:refs/tags/<pattern>`.
            command("git fetch --prune origin tag 'v*'"),
            // `remote.origin.prune` and `fetch.prune` in your config.
            command("git fetch origin 'refs/heads/nomatch*:refs/heads/*'"),
            command("git fetch upstream 'refs/heads/nomatch*:refs/heads/*'"),
            // `remote.origin.pruneTags` and `fetch.pruneTags`.
            command("git fetch --prune origin"),
            command("git fetch --prune upstream"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let repos = tempfile::tempdir().unwrap();
    let server = GitServer::start(repos.path());
    let bare = repos.path().join("r.git");
    git(
        repos.path(),
        &["init", "-q", "--bare", "-b", "main", "r.git"],
    );
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    git(
        dir.path(),
        &["push", "-q", &bare.display().to_string(), "main"],
    );
    for remote in ["origin", "upstream"] {
        git(dir.path(), &["remote", "add", remote, &server.url("r.git")]);
    }
    git(dir.path(), &["config", "remote.origin.prune", "true"]);
    git(dir.path(), &["config", "remote.origin.pruneTags", "true"]);
    forge_testkit::write(
        d.home.path(),
        ".gitconfig",
        "[fetch]\n\tprune = true\n\tpruneTags = true\n",
    );
    git(dir.path(), &["switch", "-qc", "topic"]);
    git(
        dir.path(),
        &["commit", "-q", "--allow-empty", "-m", "unmerged"],
    );
    git(dir.path(), &["switch", "-q", "main"]);
    git(dir.path(), &["tag", "v1.0-local", "topic"]);
    git(dir.path(), &["tag", "-a", "-m", "release", "v2.0-local"]);
    let root = d.link(dir.path()).await;
    let refs = || {
        git(
            &root,
            &[
                "for-each-ref",
                "--format=%(refname)",
                "refs/heads",
                "refs/tags",
            ],
        )
    };
    let before = refs();
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer sync", "completed").await;
    drop(server);
    let results = last_results(&d);
    assert_eq!(refs(), before, "{results:#?}");
    assert_eq!(
        results[0],
        "`git fetch --prune refs/tags/v*:refs/tags/v*` is refused: it deletes what Forge's \
         snapshot can't save (ignored files like `.env`, nested repositories, another \
         worktree, local branches or tags with their history, reflog entries, the history a \
         shallow fetch cuts off); do it by name instead, or leave it; nothing was run."
    );
    for result in &results[1..5] {
        assert!(result.ends_with("[exit code 0]"), "{result}");
    }
}

/// Before a fetch, Forge reads the refspecs in your git config; a config it
/// can't read refuses the fetch rather than letting it go unchecked.
#[tokio::test(flavor = "multi_thread")]
async fn a_fetch_whose_config_cant_be_read_is_refused() {
    let d = Daemon::start_with(
        [command("git fetch origin"), FakeTurn::text("Done.")],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().expect("a repository");
    repo(dir.path());
    git(
        dir.path(),
        &["remote", "add", "origin", "https://127.0.0.1:9/x.git"],
    );
    let root = d.link(dir.path()).await;
    let config = root.join(".git/config");
    let mut text = std::fs::read_to_string(&config).expect("the config");
    text.push_str("[broken\n");
    std::fs::write(&config, text).expect("a broken config");
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer fetch", "completed").await;
    let result = &last_results(&d)[0];
    assert!(
        result.contains("forge: your git config can't be read (")
            && result.contains("so it wasn't run")
            && result.ends_with("[exit code 1]"),
        "{result}"
    );
}
