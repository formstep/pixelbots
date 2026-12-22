//! That no key of a config has git start a program the command didn't
//! name, and that what people set those keys for works as before.

use super::super::*;
use super::{gits, run_as_a_bot, run_git};
use std::path::PathBuf;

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

    /// What `git` says run as a bot's command does, or how it fails; and
    /// that the program wasn't started.
    async fn bot(&self, git: &str, args: &[&str]) -> Result<String, String> {
        let bin = Path::new(&self.program).parent().unwrap();
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let env = [("PATH", path.as_str()), ("EMAIL", "bot@example.com")];
        let env = env.map(|(k, v)| (k.to_string(), v.to_string()));
        let env = safe_env(&self.top, &env, Hooks::Off).await;
        let said = run_as_a_bot(git, &self.top, &env, args);
        let shown = args.join(" ");
        assert!(!self.ran.exists(), "`{git} {shown}` started it: {said:?}");
        said
    }
}

/// git starts `core.gitProxy` for a `git://` address, for every host or
/// for the one it names; for a bot it goes to the server itself.
#[tokio::test]
async fn a_proxy_the_config_names_is_never_started() {
    for git in gits() {
        for host in ["", " for 127.0.0.1"] {
            let repo = Repo::new();
            repo.set("core.gitProxy", &format!("{}{host}", repo.program));
            let said = repo.bot(git, &["fetch", "git://127.0.0.1:1/x"]).await;
            let said = said.expect_err("nothing listens there");
            assert!(said.contains("unable to connect"), "{said}");
        }
    }
}

impl Repo {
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

/// `submodule.<name>.update = !<command>` is a program `git submodule
/// update` starts; the submodule is left as it is instead. The ways of
/// updating that are git's own stay.
#[tokio::test]
async fn an_update_command_in_the_config_is_never_run() {
    let commands = [
        ["submodule", "update"].as_slice(),
        &["submodule", "update", "--no-fetch"],
    ];
    for git in gits() {
        for command in commands {
            let repo = Repo::new().with_submodule();
            repo.set("submodule.s.update", &format!("!{}", repo.program));
            repo.bot(git, command).await.expect("skipped");
            assert!(!repo.top.join("s/a.txt").exists(), "left as it is");
            for own in ["checkout", "rebase", "merge"] {
                let repo = Repo::new().with_submodule();
                repo.set("submodule.s.update", own);
                repo.bot(git, command).await.expect("updated");
                assert!(repo.top.join("s/a.txt").exists(), "{own}");
            }
        }
    }
}

/// For a merge strategy that isn't its own, git starts `git-merge-<name>`
/// from the `PATH`. One a config names is replaced by git's own; one that
/// is git's stays, and so do a branch's other options.
#[tokio::test]
async fn a_merge_strategy_the_config_names_is_gits_own() {
    let merge =
        |branches: usize| [&["merge", "-m", "merged"][..], &["a", "b"][..branches]].concat();
    for git in gits() {
        for (key, value, branches) in [
            ("pull.twohead", "theirs", 1),
            ("pull.twohead", "resolve theirs", 1),
            ("pull.octopus", "theirs", 2),
            ("branch.main.mergeOptions", "-s theirs", 1),
            ("branch.main.mergeOptions", "--no-ff --strategy=theirs", 1),
            ("branch.main.mergeOptions", "-qs 'the'irs", 1),
        ] {
            let repo = Repo::new();
            let strategy = Path::new(&repo.program).with_file_name("git-merge-theirs");
            std::fs::rename(&repo.program, &strategy).unwrap();
            for branch in ["a", "b", "c"] {
                repo.branch(branch);
            }
            run_git(&repo.top, &["merge", "-q", "c"]);
            repo.set(key, value);
            let said = repo.bot(git, &merge(branches)).await;
            said.unwrap_or_else(|e| panic!("{key} = {value}: {e}"));
            assert!(repo.top.join("a").exists());
        }
        // `ours` takes nothing of the other branch: it was gone by.
        for (key, value) in [
            ("pull.twohead", "ours"),
            ("branch.main.mergeOptions", "--no-commit -s ours"),
        ] {
            let repo = Repo::new();
            repo.branch("a");
            repo.branch("c");
            run_git(&repo.top, &["merge", "-q", "c"]);
            repo.set(key, value);
            repo.bot(git, &merge(1)).await.expect("merged");
            assert!(!repo.top.join("a").exists(), "{key} = {value}");
            let merging = repo.top.join(".git/MERGE_HEAD").exists();
            assert_eq!(merging, value.contains("--no-commit"));
        }
    }
}
