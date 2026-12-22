//! git as a test runs it: the `git` command, without the git settings the
//! test inherited from whoever ran `cargo test`.
//!
//! A bot's command runner sets `GIT_CONFIG_COUNT` and its
//! `GIT_CONFIG_KEY_<n>`/`GIT_CONFIG_VALUE_<n>` pairs (spec §8.6), such as
//! `safe.bareRepository=explicit` and `protocol.file.allow=never`. They
//! would reach every git a test starts and make it fail only there. What
//! each test sets for its git itself is left to it.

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
