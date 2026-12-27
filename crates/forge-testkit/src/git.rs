//! git as a test runs it: the `git` command, without the git settings the
//! test inherited from whoever ran `cargo test`.
//!
//! A bot's command runner sets `GIT_CONFIG_COUNT` and its
//! `GIT_CONFIG_KEY_<n>`/`GIT_CONFIG_VALUE_<n>` pairs (spec §8.6), such as
//! `safe.bareRepository=explicit`, and `GIT_ALLOW_PROTOCOL` without
//! `file`. They would reach every git a test starts and make it fail only
//! there. What each test sets for its git itself is left to it.

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

/// `git`, with every `GIT_*` variable the test inherited removed.
/// Set any it needs (`GIT_CONFIG_GLOBAL`, `GIT_CONFIG_NOSYSTEM`) after.
pub fn command() -> Command {
    let mut git = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| n.starts_with("GIT_")) {
            git.env_remove(name);
        }
    }
    git
}

/// Run `git <args>` in `dir` as the test, not as a bot: with none of your
/// git configuration (signing, hooks, templates), as a fixed author. What
/// it printed, trimmed.
///
/// # Panics
///
/// If git can't be started or fails, with what it said.
pub fn run(dir: &Path, args: &[&str]) -> String {
    tried(dir, args).unwrap_or_else(|said| panic!("git {args:?}: {said}"))
}

/// What `git worktree list --porcelain` prints in the repository `dir`.
/// `None` while another git is just writing a new worktree down: git can't
/// list any then, so look again.
///
/// # Panics
///
/// If git can't be started or fails for another reason, with what it said.
pub fn worktrees(dir: &Path) -> Option<String> {
    match tried(dir, &["worktree", "list", "--porcelain"]) {
        Ok(listed) => Some(listed),
        // It's made, and empty for a moment.
        Err(said) if said.contains("/commondir") => None,
        Err(said) => panic!("git worktree list: {said}"),
    }
}

/// What `git <args>` printed, or else what it said as it failed.
fn tried(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = command()
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("HOME", dir)
        .output()
        .expect("git runs");
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A `git` that has something change just before one of its commands runs,
/// once: what may happen between a look and what's done after it.
#[derive(Debug)]
pub struct Racing {
    bin: TempDir,
}

impl Racing {
    /// Before the first command whose words have `before`, the shell runs
    /// `does`, which has to name git as `/usr/bin/git`.
    ///
    /// # Panics
    ///
    /// If it can't be written.
    pub fn new(before: &str, does: &str) -> Self {
        // Forge starts no `git` out of a temporary folder.
        let built = std::env::current_exe().expect("this test");
        let beside = built.parent().expect("its folder");
        let racing = Self {
            bin: tempfile::tempdir_in(beside).expect("a folder"),
        };
        let script = format!(
            "#!/bin/sh\ncase \" $* \" in *\"{before}\"*)\n\
             [ -e '{once}' ] || {{ : > '{once}'; {does}; }};; esac\nexec /usr/bin/git \"$@\"\n",
            once = racing.once().display()
        );
        let git = racing.bin.path().join("git");
        std::fs::write(&git, script).expect("a git");
        std::fs::set_permissions(&git, Permissions::from_mode(0o755)).expect("it may run");
        racing
    }

    /// `env`, in which `git` is this one.
    pub fn env(&self, mut env: Vec<(String, String)>) -> Vec<(String, String)> {
        env.retain(|(name, _)| name != "PATH");
        let path = format!("{}:/usr/bin:/bin", self.bin.path().display());
        env.push(("PATH".into(), path));
        env
    }

    /// Whether the change was made.
    pub fn happened(&self) -> bool {
        self.once().exists()
    }

    fn once(&self) -> PathBuf {
        self.bin.path().join("done")
    }
}

#[cfg(test)]
mod tests {
    use super::{run, worktrees};

    /// Git makes a worktree's `commondir`, then writes it.
    #[test]
    fn worktrees_arent_listed_while_one_is_written_down() {
        let dir = tempfile::tempdir().expect("a folder");
        run(dir.path(), &["init", "-q", "-b", "main"]);
        run(dir.path(), &["commit", "-q", "--allow-empty", "-m", "one"]);
        run(dir.path(), &["worktree", "add", "-q", "wt"]);
        let commondir = dir.path().join(".git/worktrees/wt/commondir");
        let written = std::fs::read(&commondir).expect("it's written");
        std::fs::write(&commondir, "").expect("empty");
        assert_eq!(worktrees(dir.path()), None);
        std::fs::write(&commondir, written).expect("written");
        let listed = worktrees(dir.path()).expect("listed");
        assert!(listed.contains("branch refs/heads/wt"), "{listed}");
    }

    #[test]
    fn git_runs_as_a_fixed_author_and_says_what_it_printed() {
        let dir = tempfile::tempdir().expect("a folder");
        run(dir.path(), &["init", "-q"]);
        run(dir.path(), &["commit", "-q", "--allow-empty", "-m", "one"]);
        assert_eq!(
            run(dir.path(), &["log", "--format=%an <%ae> %s"]),
            "Test <test@example.com> one"
        );
    }

    #[test]
    #[should_panic(expected = "git [\"rev-parse\", \"nothing\"]: fatal:")]
    fn a_git_that_fails_says_what_git_said() {
        let dir = tempfile::tempdir().expect("a folder");
        run(dir.path(), &["init", "-q"]);
        run(dir.path(), &["rev-parse", "nothing"]);
    }
}
