//! That no key of a config has git start a program the command didn't
//! name, and that what people set those keys for works as before.

use super::super::*;
use super::{gits, run_as_a_bot, run_git};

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
