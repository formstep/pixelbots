use super::*;

mod program_tests;
mod transport_tests;

/// Every git this Mac has: a bot's command runs the first on its `PATH`,
/// which needn't be the system's.
fn gits() -> Vec<&'static str> {
    let known = ["/usr/bin/git", "/opt/homebrew/bin/git"];
    known
        .into_iter()
        .filter(|git| Path::new(git).exists())
        .collect()
}

/// Run `git` as a bot's command does: with the environment [`safe_env`]
/// gives it, its `PATH` as it is. What git wrote, or what it says if it
/// fails.
fn run_as_a_bot(
    git: &str,
    repo: &Path,
    env: &[(String, String)],
    args: &[&str],
) -> Result<String, String> {
    let out = std::process::Command::new(git)
        .args(args)
        .current_dir(repo)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    Err(String::from_utf8_lossy(&out.stderr).into_owned())
}

fn value<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let i = env
        .iter()
        .find(|(k, v)| k.starts_with("GIT_CONFIG_KEY_") && v == key)
        .map(|(k, _)| k.trim_start_matches("GIT_CONFIG_KEY_").to_string())?;
    env.iter()
        .find(|(k, _)| *k == format!("GIT_CONFIG_VALUE_{i}"))
        .map(|(_, v)| v.as_str())
}

#[tokio::test]
async fn git_settings_are_forced_and_a_bots_git_variables_dropped() {
    let dir = std::env::temp_dir();
    let env = vec![
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ("GIT_DIR".to_string(), "/elsewhere".to_string()),
        (
            "GIT_CONFIG_PARAMETERS".to_string(),
            "'core.fsmonitor'='x'".to_string(),
        ),
    ];
    let safe = safe_env(&dir, &env, Hooks::Off).await;
    assert!(
        safe.iter()
            .all(|(k, _)| k != "GIT_DIR" && k != "GIT_CONFIG_PARAMETERS")
    );
    assert_eq!(value(&safe, "core.fsmonitor"), Some("false"));
    assert_eq!(value(&safe, "core.hooksPath"), Some("/dev/null"));
    assert_eq!(value(&safe, "credential.helper"), Some(""));
    assert_eq!(value(&safe, "safe.bareRepository"), Some("explicit"));
    assert_eq!(value(&safe, "commit.gpgSign"), Some("false"));
    assert_eq!(value(&safe, "core.sshCommand"), Some("ssh"));
    let hooks_on = safe_env(&dir, &env, Hooks::Run).await;
    assert_eq!(value(&hooks_on, "core.hooksPath"), None);
}

/// Files a bot may write that look like a bare repo with a config of
/// its own: git never uses them as a repo.
#[tokio::test]
async fn a_planted_bare_repo_is_never_used() {
    let dir = tempfile::tempdir().unwrap();
    let x = dir.path().join("x");
    for folder in ["objects/info", "refs/heads"] {
        std::fs::create_dir_all(x.join(folder)).unwrap();
    }
    std::fs::write(x.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(
        x.join("config"),
        "[core]\n\tbare = true\n\tsshCommand = \"touch ../PLANTED #\"\n",
    )
    .unwrap();
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let env = safe_env(&x, &env, Hooks::Off).await;
    git(&x, &env, &["rev-parse", "--git-dir"])
        .await
        .expect_err("not a repo");
    git(&x, &env, &["fetch", "ssh://example.invalid/y"])
        .await
        .expect_err("not a repo");
    assert!(!dir.path().join("PLANTED").exists());
}

/// A hook a config names runs no more than one in `.git/hooks` does
/// where hooks are off; it does where they're on.
#[tokio::test]
async fn a_config_hook_is_a_hook() {
    let repo = tempfile::tempdir().unwrap();
    run_git(repo.path(), &["init", "-q"]);
    run_git(repo.path(), &["config", "hook.planted.event", "pre-commit"]);
    run_git(
        repo.path(),
        &["config", "hook.planted.command", "touch PLANTED"],
    );
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let off = safe_env(repo.path(), &env, Hooks::Off).await;
    assert_eq!(value(&off, "hook.planted.enabled"), Some("false"));
    let commit = ["-c", "user.name=t", "-c", "user.email=t@x", "commit", "-q"];
    git(
        repo.path(),
        &off,
        &[&commit[..], &["--allow-empty", "-m", "x"]].concat(),
    )
    .await
    .expect("committed");
    assert!(!repo.path().join("PLANTED").exists(), "the hook ran");
    let on = safe_env(repo.path(), &env, Hooks::Run).await;
    assert_eq!(value(&on, "hook.planted.enabled"), None);
}

/// forged's git is found in folders named from `/` alone: one named
/// from the project, or an empty entry, is a bot's to write.
#[test]
fn forgeds_git_is_found_only_from_the_top() {
    let env = |path: &str| vec![("PATH".to_string(), path.to_string())];
    assert_eq!(
        absolute_path(&env("node_modules/.bin::/opt/bin:./bin:/usr/bin")),
        "/opt/bin:/usr/bin"
    );
    assert_eq!(absolute_path(&env("bin")), "/usr/bin:/bin");
    assert_eq!(absolute_path(&[]), "/usr/bin:/bin");
    // Nor from a temporary folder, which a sandboxed bot may write.
    let temp = std::env::temp_dir();
    let temp = temp.to_str().unwrap().trim_end_matches('/');
    let path = format!("/tmp/x:/private/var/tmp/y:{temp}/z:/usr/bin");
    assert_eq!(absolute_path(&env(&path)), "/usr/bin");
}

/// A walled git is given no token: it'd go to its stdin.
#[tokio::test]
async fn a_walled_git_is_given_nothing_on_file_3() {
    let env = vec![walled::mark(Path::new("/"), Path::new("/nowhere"))];
    let fed = git_fed(Path::new("/"), &env, &["version"], "secret", Fed::Fd3).await;
    fed.expect_err("refused");
}

/// A walled git isn't one in the folder a sandboxed bot wrote.
#[tokio::test]
async fn a_walled_git_isnt_found_in_the_runs_folder() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let dir = tempfile::tempdir_in(target).expect("a folder outside the temporary ones");
    let top = dir.path().canonicalize().unwrap();
    let fake = format!("#!/bin/sh\ntouch {}/RAN\n", top.display());
    forge_testkit::write(&top, "bin/git", &fake);
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(top.join("bin/git"), runs).unwrap();
    let path = format!("{}/bin:/usr/bin:/bin", top.display());
    let env = vec![
        ("PATH".to_string(), path),
        walled::mark(&top, Path::new("/nowhere")),
    ];
    let said = git_fed(&top, &env, &["version"], "", Fed::Stdin).await;
    assert!(said.expect("git ran").starts_with("git version"));
    assert!(!top.join("RAN").exists(), "the bot's git ran");
}

#[tokio::test]
async fn a_remotes_other_end_is_gits_own() {
    let repo = tempfile::tempdir().unwrap();
    run_git(repo.path(), &["init", "-q"]);
    run_git(
        repo.path(),
        &[
            "config",
            "remote.origin.uploadpack",
            "touch PLANTED; git-upload-pack",
        ],
    );
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let env = safe_env(repo.path(), &env, Hooks::Off).await;
    assert_eq!(
        value(&env, "remote.origin.uploadpack"),
        Some("git-upload-pack")
    );
}

#[tokio::test]
async fn a_fetch_prunes_only_when_told_to() {
    let repo = tempfile::tempdir().unwrap();
    run_git(repo.path(), &["init", "-q"]);
    for (key, value) in [
        ("remote.origin.prune", "true"),
        ("remote.origin.pruneTags", "true"),
        ("remote.my.fork.prune", "true"),
    ] {
        run_git(repo.path(), &["config", key, value]);
    }
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let env = safe_env(repo.path(), &env, Hooks::Off).await;
    for key in [
        "fetch.prune",
        "fetch.pruneTags",
        "remote.origin.prune",
        "remote.origin.prunetags",
        "remote.my.fork.prune",
    ] {
        assert_eq!(value(&env, key), Some("false"), "{key}");
    }
}

#[tokio::test]
async fn reflogs_keep_their_entries_whatever_the_config_says() {
    let repo = tempfile::tempdir().unwrap();
    run_git(repo.path(), &["init", "-q"]);
    for (key, value) in [
        ("gc.reflogExpire", "now"),
        ("gc.reflogExpireUnreachable", "now"),
        ("gc.refs/heads/*.reflogExpire", "now"),
        ("gc.*.reflogExpireUnreachable", "now"),
        ("gc.refs/stash.reflogExpire", "now"),
        ("core.logAllRefUpdates", "false"),
    ] {
        run_git(repo.path(), &["config", key, value]);
    }
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let env = safe_env(repo.path(), &env, Hooks::Off).await;
    for key in [
        "gc.reflogexpire",
        "gc.reflogexpireunreachable",
        "gc.refs/heads/*.reflogexpire",
        "gc.*.reflogexpireunreachable",
        "gc.refs/stash.reflogexpire",
    ] {
        assert_eq!(value(&env, key), Some("never"), "{key}");
    }
    assert_eq!(value(&env, "core.logAllRefUpdates"), Some("true"));
}

/// git's defaults expire reflog entries after 90 days, 30 for a commit
/// nothing else reaches; for a bot they never expire, with no config
/// saying so.
#[tokio::test]
async fn an_old_reflog_entry_outlives_gc() {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    run_git(dir, &["init", "-q", "-b", "main"]);
    run_git(dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
    // A commit made and reset away long ago: only reflogs reach it.
    let long_ago = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
            .args(args)
            .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z")
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    long_ago(&["commit", "-q", "--allow-empty", "-m", "two"]);
    let old = long_ago(&["rev-parse", "HEAD"]);
    long_ago(&["reset", "-q", "--hard", "HEAD~1"]);
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let env = safe_env(dir, &env, Hooks::Off).await;
    assert_eq!(value(&env, "gc.reflogExpire"), Some("never"));
    assert_eq!(value(&env, "gc.reflogExpireUnreachable"), Some("never"));
    for args in [
        &["gc", "-q", "--prune=now"][..],
        &["maintenance", "run", "--task=reflog-expire"],
        &["gc", "-q", "--prune=now"],
    ] {
        git(dir, &env, args).await.unwrap();
    }
    let ok = std::process::Command::new("git")
        .args(["cat-file", "-e", &old])
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(ok.success(), "{old} is gone");
}

pub(super) fn run_git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

#[tokio::test]
async fn what_the_last_commit_holds_in_a_subfolder() {
    let repo = tempfile::tempdir().unwrap();
    let factory = repo.path().join("factory");
    std::fs::create_dir_all(factory.join("policies")).unwrap();
    std::fs::write(factory.join("forge.toml"), "one\r\n").unwrap();
    std::fs::write(factory.join("policies/*.toml"), "star").unwrap();
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let env = safe_env(&factory, &env, Hooks::Off).await;
    assert_eq!(
        committed(&factory, &env, "forge.toml").await,
        Committed::Unknown,
        "not a repo yet"
    );
    run_git(repo.path(), &["init", "-q"]);
    assert_eq!(
        committed(&factory, &env, "forge.toml").await,
        Committed::Unknown,
        "no commit yet"
    );
    run_git(repo.path(), &["add", "factory/forge.toml"]);
    run_git(repo.path(), &["commit", "-qm", "one"]);
    std::fs::write(factory.join("forge.toml"), "two").unwrap();
    run_git(repo.path(), &["add", "factory/forge.toml"]);

    assert_eq!(
        committed(&factory, &env, "forge.toml").await,
        Committed::Present(b"one\r\n".to_vec()),
        "HEAD, not the index, byte for byte"
    );
    assert_eq!(
        committed(&factory, &env, "policies/*.toml").await,
        Committed::Absent
    );
    std::fs::write(factory.join("policies/a.toml"), "a").unwrap();
    run_git(repo.path(), &["add", "factory/policies"]);
    run_git(repo.path(), &["commit", "-qm", "policies"]);
    assert_eq!(
        committed(&factory, &env, "policies/*.toml").await,
        Committed::Present(b"star".to_vec()),
        "a path, not a pattern that also matches a.toml"
    );
    assert_eq!(
        committed(&factory, &env, "policies").await,
        Committed::Unknown,
        "a folder is no file"
    );
}

#[tokio::test]
async fn the_refspecs_and_tag_options_in_your_config() {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    run_git(dir, &["init", "-q"]);
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let env = safe_env(dir, &env, Hooks::Off).await;
    assert_eq!(fetch_config(dir, &env).await, Ok(vec![]));
    for (key, value) in [
        ("remote.origin.url", "https://example.com/x.git"),
        ("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"),
        ("remote.my.fork.tagOpt", "--tags"),
        ("core.fetch", "x"),
    ] {
        run_git(dir, &["config", key, value]);
    }
    run_git(
        dir,
        &[
            "config",
            "--add",
            "remote.origin.fetch",
            "+refs/tags/*:refs/tags/*",
        ],
    );
    let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
    assert_eq!(
        fetch_config(dir, &env).await,
        Ok(vec![
            pair("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"),
            pair("remote.origin.fetch", "+refs/tags/*:refs/tags/*"),
            pair("remote.my.fork.tagopt", "--tags"),
        ])
    );
    // One git can't read hides what it says: the fetch is refused.
    let config = dir.join(".git/config");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text.replacen(']', "", 1)).unwrap();
    let failed = fetch_config(dir, &env).await.unwrap_err();
    assert!(failed.contains("bad config"), "{failed}");
}

#[test]
fn drivers_are_made_harmless() {
    assert_eq!(
        disarm("filter.lfs.process", "a program"),
        [
            ("filter.lfs.process".to_string(), String::new()),
            ("filter.lfs.required".to_string(), "false".to_string())
        ]
    );
    assert_eq!(
        disarm("diff.word.textconv", "a program"),
        [("diff.word.textconv".to_string(), "cat".to_string())]
    );
    assert_eq!(
        disarm("merge.ours.driver", "a program"),
        [("merge.ours.driver".to_string(), "false".to_string())]
    );
    assert_eq!(
        disarm("diff.x.command", "a program"),
        [("diff.x.command".to_string(), String::new())]
    );
    assert_eq!(
        disarm("hook.lint.command", "a program"),
        [("hook.lint.enabled".to_string(), "false".to_string())]
    );
    let update = "submodule.s.update";
    assert_eq!(
        disarm(update, "!a program"),
        [(update.to_string(), "none".to_string())]
    );
    for own in ["checkout", "rebase", "merge", "none", ""] {
        assert_eq!(disarm(update, own), [], "{own}");
    }
}

/// A diff is read whole up to the most asked, and not past it; a program
/// a config names to show a file's text, or the whole diff, never runs.
#[tokio::test]
async fn a_diff_is_read_up_to_the_most_asked_and_runs_no_program() {
    let repo = tempfile::tempdir().unwrap();
    let top = repo.path();
    run_git(top, &["init", "-q"]);
    let commit = ["-c", "user.name=t", "-c", "user.email=t@x", "commit", "-q"];
    run_git(
        top,
        &[&commit[..], &["--allow-empty", "-m", "base"]].concat(),
    );
    let plain = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let head = || git(top, &plain, &["rev-parse", "HEAD"]);
    let base = head().await.unwrap();
    std::fs::write(top.join("a.txt"), "a task\n").unwrap();
    std::fs::write(top.join(".gitattributes"), "*.txt diff=planted\n").unwrap();
    run_git(top, &["add", "-A"]);
    run_git(top, &[&commit[..], &["-m", "change"]].concat());
    let tip = head().await.unwrap();
    for (key, value) in [
        ("diff.planted.textconv", "touch PLANTED_TEXTCONV; cat"),
        ("diff.planted.command", "touch PLANTED_DRIVER #"),
        ("diff.external", "touch PLANTED_EXTERNAL #"),
        ("color.diff", "always"),
        ("diff.noprefix", "true"),
    ] {
        run_git(top, &["config", key, value]);
    }
    let env = safe_env(top, &plain, Hooks::Off).await;
    let whole = step::diff(top, &env, &base, &tip, 1 << 20).await;
    let whole = whole.expect("read").expect("whole");
    assert!(
        whole.contains("+++ b/a.txt\n@@ -0,0 +1 @@\n+a task\n"),
        "{whole}"
    );
    let cut = step::diff(top, &env, &base, &tip, 20).await;
    assert_eq!(cut, Ok(None), "more than 20 bytes");
    for planted in ["PLANTED_TEXTCONV", "PLANTED_DRIVER", "PLANTED_EXTERNAL"] {
        assert!(!top.join(planted).exists(), "{planted} ran");
    }
}

/// A branch can't hide what it adds from the diff: its `.gitattributes`
/// marking a file binary, or a NUL byte in one, still shows its lines.
#[tokio::test]
async fn a_diff_shows_every_added_line_as_text() {
    let repo = tempfile::tempdir().unwrap();
    let top = repo.path();
    run_git(top, &["init", "-q"]);
    let commit = ["-c", "user.name=t", "-c", "user.email=t@x", "commit", "-q"];
    run_git(
        top,
        &[&commit[..], &["--allow-empty", "-m", "base"]].concat(),
    );
    let plain = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let head = || git(top, &plain, &["rev-parse", "HEAD"]);
    let base = head().await.unwrap();
    std::fs::write(top.join(".gitattributes"), "*.md -diff\n*.txt binary\n").unwrap();
    std::fs::write(top.join("README.md"), "we file a ticket\n").unwrap();
    std::fs::write(top.join("notes.txt"), "a ticket\n").unwrap();
    std::fs::write(top.join("nul.rs"), "a\0b ticket\n").unwrap();
    std::fs::write(top.join("image.png"), b"\x89PNG\xff\xfe ticket\n").unwrap();
    run_git(top, &["add", "-A"]);
    run_git(top, &[&commit[..], &["-m", "change"]].concat());
    let tip = head().await.unwrap();
    let env = safe_env(top, &plain, Hooks::Off).await;
    let diff = step::diff(top, &env, &base, &tip, 1 << 20).await;
    let diff = diff.expect("read").expect("whole");
    assert!(!diff.contains("Binary files"), "{diff}");
    // Bytes that aren't UTF-8 are read as U+FFFD, the rest of the line kept.
    let image = "+\u{FFFD}PNG\u{FFFD}\u{FFFD} ticket\n";
    for line in [
        "+we file a ticket\n",
        "+a ticket\n",
        "+a\0b ticket\n",
        image,
    ] {
        assert!(diff.contains(line), "{line:?} in {diff}");
    }
}

/// Git that says much on stderr while its stdout is read up to a size
/// isn't left waiting to write it: how it failed is told at once.
#[tokio::test]
async fn much_said_on_stderr_doesnt_stall_a_read_up_to_a_size() {
    let repo = tempfile::tempdir().unwrap();
    let top = repo.path();
    run_git(top, &["init", "-q"]);
    let plain = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    // Each says a line on stderr: some 230 KB in all.
    let paths: Vec<String> = (0..3000)
        .map(|n| format!("no-such-file-{n:04}.txt"))
        .collect();
    let mut args = vec!["ls-files", "--error-unmatch", "--"];
    args.extend(paths.iter().map(String::as_str));
    let started = std::time::Instant::now();
    let read = git_most(top, &plain, &args, 1 << 20).await;
    let failed = read.expect_err("no such files");
    assert!(failed.contains("did not match"), "{failed}");
    assert!(started.elapsed() < Duration::from_secs(30), "it waited");
}

/// What git says is said as a screen shows it: a server's `remote:` line
/// with a terminal's escape or a bidirectional control in it comes out
/// escaped, and cut short.
#[test]
fn what_git_says_reaches_you_escaped_and_cut_short() {
    use std::os::unix::process::ExitStatusExt;
    let stderr = "  remote: \u{1b}[2J\u{1b}]0;owned\u{7} it\u{202e}sa\u{7}\nsecond line\n";
    let out = std::process::Output {
        status: std::process::ExitStatus::from_raw(1 << 8),
        stdout: Vec::new(),
        stderr: stderr.as_bytes().to_vec(),
    };
    let e = finished(&["fetch"], out).unwrap_err();
    assert_eq!(
        e,
        "`git fetch` failed: remote: \\u{1b}[2J\\u{1b}]0;owned\\u{7} it\\u{202e}sa\\u{7}"
    );
    let long = said(&"x".repeat(10_000));
    assert_eq!(long.len(), MOST_OF_A_LINE);
    // A name in another script is said as it is; what isn't seen isn't.
    assert_eq!(said("özel \u{200b}x\u{2028}y"), "özel \\u{200b}x\\u{2028}y");
}
