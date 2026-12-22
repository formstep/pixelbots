//! git as a test runs it: the `git` command, without the git settings the
//! test inherited from whoever ran `cargo test`.
//!
//! A bot's command runner sets `GIT_CONFIG_COUNT` and its
//! `GIT_CONFIG_KEY_<n>`/`GIT_CONFIG_VALUE_<n>` pairs (spec §8.6), such as
//! `safe.bareRepository=explicit` and `protocol.file.allow=never`. They
//! would reach every git a test starts and make it fail only there. What
//! each test sets for its git itself is left to it.

use std::path::Path;
use std::process::Command;

/// `git`, with every `GIT_CONFIG*` variable the test inherited removed.
/// Set any it needs (`GIT_CONFIG_GLOBAL`, `GIT_CONFIG_NOSYSTEM`) after.
pub fn command() -> Command {
    let mut git = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| n.starts_with("GIT_CONFIG")) {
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
    let out = command()
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("HOME", dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::run;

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
