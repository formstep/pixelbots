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

    /// What `git` says run as a bot's command does, or how it fails; and
    /// that the program wasn't started.
    async fn bot(&self, git: &str, args: &[&str]) -> Result<String, String> {
        let path = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(&self.top, &path, Hooks::Off).await;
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
/// updating that are git's own stay, after a command too: git goes by the
/// last value.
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
                repo.set("submodule.s.update", &format!("!{}", repo.program));
                run_git(&repo.top, &["config", "--add", "submodule.s.update", own]);
                repo.bot(git, command).await.expect("updated");
                assert!(repo.top.join("s/a.txt").exists(), "{own}");
            }
        }
    }
}
