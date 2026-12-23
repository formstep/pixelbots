//! That no config git reads besides the one of the folder a command runs
//! in has it start a program: a submodule's, another worktree's, one an
//! `includeIf` names.

use super::super::*;
use super::{Repo, gits, run_git, value};

/// A setting of a config: in its value `PROGRAM` is the one that makes
/// `ran`, and `FILTER` runs it, then passes a text on as it is.
type Set = (&'static str, &'static str);

impl Repo {
    /// A repository whose files go through the filter and the diff driver
    /// `x`, which no config names yet.
    fn filtered() -> Self {
        let repo = Self::new();
        std::fs::write(repo.top.join(".gitattributes"), "* filter=x diff=x\n").unwrap();
        run_git(&repo.top, &["add", ".gitattributes"]);
        run_git(&repo.top, &["commit", "-q", "-m", "attributes"]);
        repo
    }

    /// The submodule `s` of one, checked out, with a file to look at again.
    fn checked_out() -> Self {
        let repo = Self::filtered().with_submodule();
        run_git(&repo.top, &["submodule", "--quiet", "update"]);
        // As long as before: git has to read it to know it changed.
        std::fs::write(repo.top.join("s/a.txt"), "two\n").unwrap();
        repo
    }

    /// Write `set` to the config file `config` of the repository.
    fn set_in(&self, config: &str, set: &[Set]) {
        let config = self.top.join(config);
        let filter = format!("'{}'; cat", self.program);
        for (key, value) in set {
            let value = value.replace("PROGRAM", &self.program);
            let value = value.replace("FILTER", &filter);
            let args = ["config", "--file", config.to_str().unwrap(), key, &value];
            run_git(&self.top, &args);
        }
    }

    /// The environment of a bot's command in `at` of it.
    async fn env(&self, at: &str) -> Vec<(String, String)> {
        let path = [("PATH".to_string(), "/usr/bin:/bin".to_string())];
        safe_env(&self.top.join(at), &path, Hooks::Off).await
    }
}

const CLEAN: Set = ("filter.x.clean", "FILTER");
const SMUDGE: Set = ("filter.x.smudge", "FILTER");

/// git works in a submodule under the submodule's own config, wherever a
/// command goes into one. Nothing it names is started.
#[tokio::test]
async fn a_submodules_own_config_starts_no_program() {
    let update: &[&str] = &["submodule", "update", "--remote"];
    let cases: [(&[Set], &[&str]); 8] = [
        (
            &[
                ("remote.origin.url", "git://127.0.0.1:1/s"),
                ("core.gitProxy", "PROGRAM"),
            ],
            update,
        ),
        (&[("remote.origin.vcs", "program")], update),
        (&[CLEAN], &["status"]),
        (&[CLEAN], &["add", "-A"]),
        (
            &[("diff.x.textconv", "FILTER <")],
            &["diff", "--submodule=diff"],
        ),
        (
            &[("diff.x.command", "PROGRAM")],
            &["diff", "--submodule=diff"],
        ),
        (&[SMUDGE], &["submodule", "update", "--force"]),
        (
            &[("filter.x.process", "PROGRAM")],
            &["submodule", "foreach", "true"],
        ),
    ];
    for git in gits() {
        for (set, command) in cases {
            let repo = Repo::checked_out();
            repo.set_in(".git/modules/s/config", set);
            let _ = repo.bot(git, command).await;
        }
        let repo = Repo::checked_out();
        repo.set_in(".git/modules/s/config", &[CLEAN]);
        let said = repo.bot(git, &["status", "--short"]).await.expect("status");
        assert!(said.contains("m s"), "still seen as changed: {said}");
    }
}

/// A repository in the folder that git's index names may have its `.git`
/// in it, and one of its own in turn, which no `.gitmodules` tells of.
#[tokio::test]
async fn an_added_repositorys_own_config_starts_no_program() {
    for git in gits() {
        for at in ["n", "n/n"] {
            let repo = Repo::filtered();
            for inner in ["n/n", "n"] {
                run_git(&repo.top, &["clone", "-q", ".", inner]);
                if inner == "n/n" {
                    std::fs::rename(repo.top.join("n"), repo.top.join("kept")).unwrap();
                }
            }
            std::fs::rename(repo.top.join("kept/n"), repo.top.join("n/n")).unwrap();
            for top in ["n", ""] {
                let args = ["-c", "advice.addEmbeddedRepo=false", "add", "n"];
                run_git(&repo.top.join(top), &args);
                run_git(&repo.top.join(top), &["commit", "-q", "-m", "added"]);
            }
            std::fs::write(repo.top.join(at).join("a.txt"), "two\n").unwrap();
            repo.set_in(&format!("{at}/.git/config"), &[CLEAN]);
            let said = repo.bot(git, &["status", "--short"]).await.expect("status");
            assert!(said.contains("m n"), "still seen as changed: {said}");
        }
    }
}

/// Most of an index may be in a file it shares with others: the
/// repositories that one has count too.
#[tokio::test]
async fn a_repository_in_a_shared_index_starts_no_program() {
    for git in gits() {
        let repo = Repo::filtered();
        run_git(&repo.top, &["clone", "-q", ".", "n"]);
        run_git(
            &repo.top,
            &["-c", "advice.addEmbeddedRepo=false", "add", "n"],
        );
        run_git(&repo.top, &["update-index", "--split-index"]);
        std::fs::write(repo.top.join("n/a.txt"), "two\n").unwrap();
        repo.set_in("n/.git/config", &[CLEAN]);
        let said = repo.bot(git, &["status", "--short"]).await.expect("status");
        assert!(said.contains("Am n"), "still seen as changed: {said}");
    }
}

/// git reads a worktree's own config as it removes or makes one.
#[tokio::test]
async fn another_worktrees_config_starts_no_program() {
    for git in gits() {
        let repo = Repo::filtered();
        repo.set("extensions.worktreeConfig", "true");
        run_git(&repo.top, &["worktree", "add", "-q", "../w2"]);
        std::fs::write(repo.top.join("../w2/a.txt"), "two\n").unwrap();
        repo.set_in(".git/worktrees/w2/config.worktree", &[CLEAN, SMUDGE]);
        let kept = repo.bot(git, &["worktree", "remove", "../w2"]).await;
        assert!(kept.is_err_and(|e| e.contains("modified")));
        let forced = &["worktree", "remove", "--force", "../w2"];
        repo.bot(git, forced).await.expect("removed");
    }
}

/// A command may make the condition of an `includeIf` hold: the file it
/// names counts whether it does or not, wherever the path starts from, and
/// so does one that file names.
#[tokio::test]
async fn a_config_under_a_condition_starts_no_program() {
    for git in gits() {
        for (named, file) in [("evil", ".git/evil"), ("../evil", "evil"), ("ABS", "evil")] {
            let repo = Repo::filtered();
            repo.branch("other");
            let whole = repo.top.join(file);
            let named = named.replace("ABS", whole.to_str().unwrap());
            repo.set("includeIf.onbranch:other.path", &named);
            repo.set_in(file, &[("includeIf.onbranch:o*.path", "inner")]);
            let inner = Path::new(file).with_file_name("inner");
            repo.set_in(inner.to_str().unwrap(), &[CLEAN, SMUDGE]);
            assert_eq!(value(&repo.env("").await, "filter.x.smudge"), Some(""));
            let add = &["worktree", "add", "../w2", "other"];
            repo.bot(git, add).await.expect("a worktree on `other`");
            assert!(repo.top.join("../w2/other").exists());
        }
    }
}

/// The path of an `includeIf` is the same file from a folder inside, and
/// one that names itself is read once.
#[tokio::test]
async fn a_conditional_file_is_found_from_inside_and_read_once() {
    let repo = Repo::filtered();
    std::fs::create_dir(repo.top.join("inside")).unwrap();
    repo.set("includeIf.onbranch:other.path", "evil");
    let own = ("includeIf.onbranch:other.path", "./evil");
    repo.set_in(".git/evil", &[own, CLEAN]);
    let env = repo.env("inside").await;
    assert_eq!(value(&env, "filter.x.clean"), Some(""));
}

/// Where submodules' repositories are: a name of more than one part, one
/// inside a submodule or a worktree, and where the config says.
#[tokio::test]
async fn every_place_of_a_repository_is_looked_in() {
    for at in [
        ".git/modules/s",
        ".git/modules/libs/refs/s",
        ".git/modules/s/modules/t",
        ".git/worktrees/w2/modules/s",
        ".git/named",
    ] {
        let repo = Repo::filtered();
        run_git(&repo.top, &["worktree", "add", "-q", "../w2"]);
        run_git(&repo.top, &["init", "-q", "--bare", ".git/modules/s"]);
        run_git(&repo.top, &["init", "-q", "--bare", at]);
        let named = repo.top.join(".git/named");
        repo.set("submodule.other.gitdir", named.to_str().unwrap());
        repo.set_in(&format!("{at}/config"), &[CLEAN]);
        assert_eq!(
            value(&repo.env("").await, "filter.x.clean"),
            Some(""),
            "{at}"
        );
        let other = repo.env("../w2").await;
        assert_eq!(value(&other, "filter.x.clean"), Some(""), "{at} from w2");
    }
}

/// A config git can't read makes none of the others count for less: not
/// the folder's own, nor those read with it.
#[tokio::test]
async fn a_broken_config_elsewhere_hides_no_other() {
    let repo = Repo::filtered();
    repo.set("diff.x.command", "own");
    for name in ["a", "b", "c", "d", "e"] {
        let at = format!(".git/modules/{name}");
        run_git(&repo.top, &["init", "-q", "--bare", &at]);
        let key = format!("filter.{name}.clean");
        run_git(&repo.top.join(at), &["config", &key, "x"]);
    }
    std::fs::write(repo.top.join(".git/modules/c/config"), "[broken\n").unwrap();
    let env = repo.env("").await;
    assert_eq!(value(&env, "diff.x.command"), Some(NO_DIFF_PROGRAM));
    for name in ["a", "b", "d", "e"] {
        let key = format!("filter.{name}.clean");
        assert_eq!(value(&env, &key), Some(""), "{key}");
    }
}

/// A rewrite in a submodule's config that could name a program loses the
/// transport, as one in the folder's own does; a transport its config
/// allows is still only git's there.
#[tokio::test]
async fn a_submodules_config_lets_no_transport_through() {
    let repo = Repo::checked_out();
    let allowed = |env: &[(String, String)]| {
        let said = env.iter().find(|(k, _)| k == "GIT_ALLOW_PROTOCOL");
        said.map(|(_, v)| v.clone())
    };
    let before = allowed(&repo.env("").await);
    assert_eq!(before.as_deref(), Some("https:ssh:http:git"));
    let config = ".git/modules/s/config";
    repo.set_in(config, &[("protocol.ext.allow", "always")]);
    assert_eq!(allowed(&repo.env("").await), before);
    repo.set_in(config, &[("url.ssh::x.insteadOf", "https://a/")]);
    let after = allowed(&repo.env("").await);
    assert_eq!(after.as_deref(), Some("https:http:git"));
}

/// Where there's no other config, reading them starts no other git, for the
/// environment with hooks and the one without together.
#[tokio::test]
async fn one_git_reads_the_config_where_theres_no_other() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::filtered();
    // Forge takes no git from a temporary folder: beside the tests' program.
    let tests = std::env::current_exe().unwrap();
    let bin = tempfile::tempdir_in(tests.parent().unwrap()).unwrap();
    let (git, log) = (bin.path().join("git"), bin.path().join("log"));
    let script = format!(
        "#!/bin/sh\necho \"$1\" >> '{}'\nexec /usr/bin/git \"$@\"\n",
        log.display()
    );
    std::fs::write(&git, script).unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.path().display());
    let env = [("PATH".to_string(), path)];
    repo.set("hook.lint.command", "lint");
    let started = async || {
        let _ = std::fs::remove_file(&log);
        let configs = Configs::read(&repo.top, &env).await;
        let read = std::fs::read_to_string(&log).unwrap();
        for hooks in [Hooks::Off, Hooks::Run] {
            let made = safe_env(&repo.top, &env, hooks).await;
            assert_eq!(configs.env(hooks), made);
        }
        read
    };
    assert_eq!(started().await, "config\n");
    run_git(&repo.top, &["init", "-q", "--bare", ".git/modules/s"]);
    assert_eq!(started().await, "config\nconfig\n");
}
