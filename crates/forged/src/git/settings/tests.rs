use super::*;
use crate::git::git;
use crate::git::tests::run_git;
use std::process::Stdio;

mod elsewhere_tests;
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

/// A repository with a commit on `main`, and beside it a program that
/// makes the file `ran` when it's started.
struct Repo {
    _dir: tempfile::TempDir,
    top: PathBuf,
    program: String,
    ran: PathBuf,
}

impl Repo {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().canonicalize().unwrap();
        let (top, program, ran) = (at.join("repo"), at.join("program"), at.join("ran"));
        std::fs::create_dir_all(&top).unwrap();
        std::fs::write(&program, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        run_git(&top, &["init", "-q", "-b", "main"]);
        std::fs::write(top.join("a.txt"), "one\n").unwrap();
        run_git(&top, &["add", "a.txt"]);
        run_git(&top, &["commit", "-q", "-m", "one"]);
        Self {
            _dir: dir,
            top,
            program: program.to_str().unwrap().to_string(),
            ran,
        }
    }

    fn set(&self, key: &str, value: &str) {
        run_git(&self.top, &["config", key, value]);
    }

    /// A branch `name` off `main`, with a commit of its own.
    fn branch(&self, name: &str) {
        run_git(&self.top, &["checkout", "-q", "-b", name, "main"]);
        std::fs::write(self.top.join(name), name).unwrap();
        run_git(&self.top, &["add", name]);
        run_git(&self.top, &["commit", "-q", "-m", name]);
        run_git(&self.top, &["checkout", "-q", "main"]);
    }

    /// An environment of yours, whose home, with the program in it, is the
    /// folder the repository is in.
    fn yours(&self) -> Vec<(String, String)> {
        let home = self.top.parent().unwrap().display().to_string();
        let path = format!("{home}:/usr/bin:/bin");
        [
            ("PATH", path),
            ("HOME", home),
            ("EMAIL", "bot@example.com".into()),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .to_vec()
    }

    /// That `git` run as you do starts the program: what a bot's is kept
    /// from.
    fn starts(&self, git: &str, args: &[&str]) {
        let said = run_as_a_bot(git, &self.top, &self.yours(), args);
        let shown = args.join(" ");
        assert!(self.ran.exists(), "`{git} {shown}` starts it: {said:?}");
        std::fs::remove_file(&self.ran).unwrap();
    }

    /// What `git` says run as a bot's command does, or how it fails; and
    /// that the program wasn't started.
    async fn bot(&self, git: &str, args: &[&str]) -> Result<String, String> {
        let env = safe_env(&self.top, &self.yours(), Hooks::Off).await;
        let said = run_as_a_bot(git, &self.top, &env, args);
        let shown = args.join(" ");
        assert!(!self.ran.exists(), "`{git} {shown}` started it: {said:?}");
        said
    }

    /// Put a submodule `s` in it, and its repository where `git submodule
    /// update` looks for one that was cloned before.
    fn with_submodule(self) -> Self {
        let modules = "[submodule \"s\"]\n\tpath = s\n\turl = https://127.0.0.1:1/s\n";
        std::fs::write(self.top.join(".gitmodules"), modules).unwrap();
        let kept = self.top.join(".git/modules/s");
        let (top, git_dir) = (self.top.to_str().unwrap(), kept.to_str().unwrap());
        run_git(&self.top, &["clone", "-q", "--bare", top, git_dir]);
        run_git(&kept, &["config", "core.bare", "false"]);
        let head = std::fs::read_to_string(self.top.join(".git/refs/heads/main")).unwrap();
        let entry = format!("160000,{},s", head.trim());
        run_git(&self.top, &["update-index", "--add", "--cacheinfo", &entry]);
        run_git(&self.top, &["add", ".gitmodules"]);
        run_git(&self.top, &["commit", "-q", "-m", "a submodule"]);
        run_git(&self.top, &["submodule", "--quiet", "init"]);
        self
    }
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
    assert_eq!(value(&safe, "diff.submodule"), Some("short"));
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

/// A remote that only a config elsewhere sets something for, one for other
/// folders say, isn't one here, though its pruning is off: `fetch --all`
/// doesn't fail on it, and goes to the remotes there are.
#[tokio::test]
async fn a_remote_only_a_config_elsewhere_has_fails_no_fetch() {
    for git in gits() {
        let repo = Repo::new();
        let there = repo.top.with_file_name("there");
        let url = there.to_str().unwrap();
        run_git(&repo.top, &["init", "-q", "--bare", url]);
        run_git(&repo.top, &["push", "-q", url, "main:theirs"]);
        repo.set("remote.r.url", url);
        repo.set("remote.r.fetch", "+refs/heads/*:refs/remotes/r/*");
        repo.set("includeIf.onbranch:other.path", "elsewhere");
        let elsewhere = repo.top.join(".git/elsewhere");
        let elsewhere = elsewhere.to_str().unwrap();
        for (key, value) in [
            ("remote.r.prune", "true"),
            ("remote.my.work.prune", "true"),
            // Nothing is forced for this one, and so nothing made of it.
            ("remote.harmless.push", "HEAD"),
            // git would make a remote of what's forced for it.
            ("remote..prune", "true"),
        ] {
            run_git(&repo.top, &["config", "--file", elsewhere, key, value]);
        }
        let path = [("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let mut env = safe_env(&repo.top, &path, Hooks::Off).await;
        assert_eq!(value(&env, "remote.my.work.prune"), Some("false"));
        assert_eq!(value(&env, "remote.r.prune"), Some("false"));
        // The other end is a folder here, which no bot's may be.
        env.push(("GIT_ALLOW_PROTOCOL".into(), "file".into()));
        for all in [&["fetch", "--all"][..], &["remote", "update"]] {
            run_git(&repo.top, &["update-ref", "-d", "refs/remotes/r/theirs"]);
            run_as_a_bot(git, &repo.top, &env, all).unwrap();
            let fetched = &["rev-parse", "--verify", "refs/remotes/r/theirs"];
            run_as_a_bot(git, &repo.top, &path, fetched).unwrap();
        }
        let listed = run_as_a_bot(git, &repo.top, &env, &["remote"]).unwrap();
        assert_eq!(listed, "my.work\nr");
    }
}

/// A remote the folder's own config has is fetched with the others,
/// whichever of its settings says so and whatever is set for it elsewhere.
#[tokio::test]
async fn a_remote_of_the_folders_own_is_never_passed_by() {
    for own in ["url", "pushurl", "fetch", "prune"] {
        let repo = Repo::new();
        repo.set(&format!("remote.r.{own}"), "x");
        repo.set("includeIf.onbranch:other.path", "elsewhere");
        let elsewhere = repo.top.join(".git/elsewhere");
        let elsewhere = ["config", "--file", elsewhere.to_str().unwrap()];
        run_git(
            &repo.top,
            &[&elsewhere[..], &["remote.r.prune", "true"]].concat(),
        );
        let env = safe_env(&repo.top, &[], Hooks::Off).await;
        assert_eq!(value(&env, "remote.r.prune"), Some("false"), "{own}");
        assert_eq!(value(&env, "remote.r.skipFetchAll"), None, "{own}");
    }
}

/// A push that names no ref goes by the config, and a snapshot can hold
/// files no one committed. A mirror sends every ref and deletes the
/// remote's others: for a bot none is one. Refspecs can't be taken back,
/// so a push by those that send snapshots is refused.
#[tokio::test]
async fn a_push_the_config_widens_publishes_no_snapshot() {
    // A remote without a name is called by the setting, and gets its address
    // from a rewrite.
    let remotes = [
        ("r", "remote.r.url", "remote.r.mirror"),
        (".mirror", "", "remote..mirror"),
    ];
    for (git, (remote, address, mirror)) in gits()
        .into_iter()
        .flat_map(|git| remotes.map(|remote| (git, remote)))
    {
        let repo = Repo::new();
        let there = repo.top.with_file_name("there");
        let url = there.to_str().unwrap();
        run_git(&repo.top, &["init", "-q", "--bare", url]);
        run_git(&repo.top, &["update-ref", "refs/forge/snapshots/s", "main"]);
        run_git(&repo.top, &["push", "-q", url, "main:theirs"]);
        if address.is_empty() {
            repo.set(&format!("url.{url}.insteadOf"), remote);
        } else {
            repo.set(address, url);
        }
        repo.set(mirror, "true");
        repo.set("push.default", "current");
        let path = [("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let mut env = safe_env(&repo.top, &path, Hooks::Off).await;
        assert!(!refuses_by(&env, Unforced::Push));
        // The other end is a folder here, which no bot's may be.
        env.push(("GIT_ALLOW_PROTOCOL".into(), "file".into()));
        run_as_a_bot(git, &repo.top, &env, &["push", remote]).unwrap();
        let refs = run_as_a_bot(git, &there, &path, &["for-each-ref", "--format=%(refname)"]);
        assert_eq!(refs.unwrap(), "refs/heads/main\nrefs/heads/theirs");
    }
    for (refspecs, refused) in [
        (["HEAD", "refs/tags/*"], false),
        (["refs/heads/*:refs/heads/*", "refs/*:refs/*"], true),
        (["+refs/f*:refs/heads/f*", "HEAD"], true),
    ] {
        let repo = Repo::new();
        for refspec in refspecs {
            run_git(&repo.top, &["config", "--add", "remote.r.push", refspec]);
        }
        let env = safe_env(&repo.top, &[], Hooks::Off).await;
        assert_eq!(refuses_by(&env, Unforced::Push), refused, "{refspecs:?}");
    }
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
        [("diff.x.command".to_string(), NO_DIFF_PROGRAM.to_string())]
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
