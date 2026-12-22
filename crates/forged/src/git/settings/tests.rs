use super::*;
use crate::git::git;
use crate::git::tests::run_git;
use std::process::Stdio;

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
