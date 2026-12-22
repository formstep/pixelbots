//! What git takes from a config whatever settings Forge forces after it:
//! it goes by the first value it finds, or by all of them. Where that
//! starts a program or publishes Forge's snapshots, the daemon refuses the
//! command.

use super::GitRefusal;
use super::args::Args;

/// A key of a config that no setting forced after it changes, for a
/// command that goes by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unforced {
    /// Commits are replayed by the merge strategy the first `pull.twohead`
    /// names; for one that isn't its own git starts a program.
    Strategy,
    /// Every `gc.recentObjectsHook` is started before objects are pruned.
    RecentObjects,
    /// A push that names no ref sends what every `remote.<name>.push` says,
    /// which may be all refs, Forge's snapshots among them.
    Push,
}

impl Unforced {
    /// The refusal of the command `shown`, where the config sets the key to
    /// a program, or to what publishes snapshots.
    pub fn refusal(self, shown: String) -> GitRefusal {
        match self {
            Self::Strategy => GitRefusal::ConfigStrategy(shown),
            Self::RecentObjects => GitRefusal::ConfigHook(shown),
            Self::Push => GitRefusal::ConfigPublishes(shown),
        }
    }
}

/// What `git sub` goes by.
///
/// It's the strategy for a rebase, a cherry-pick or a revert, a pull that
/// may rebase and a submodule that may be updated by one. Naming one with
/// `--strategy` stands before the config's; ending one that was started
/// replays nothing. For a push it's the remote's refspecs, unless a word
/// after the remote's name is one.
pub(super) fn unforced(sub: &str, args: &Args<'_>) -> Option<Unforced> {
    match sub {
        "rebase" | "cherry-pick" | "revert" | "pull" | "submodule" => {
            let others = ["strategy", "abort", "quit"];
            (!others.iter().any(|o| args.has(o))).then_some(Unforced::Strategy)
        }
        "gc" | "prune" | "maintenance" => Some(Unforced::RecentObjects),
        "push" => (args.words.len() < 2).then_some(Unforced::Push),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::git::testing::*;
    use crate::git::*;

    /// What replays commits goes by the config's strategy, but where the
    /// command names one, or only ends what was started.
    #[test]
    fn what_may_replay_by_the_configs_strategy() {
        let replays = |cmd: &str| git(cmd).unwrap().unforced == Some(Unforced::Strategy);
        for cmd in [
            "git rebase main",
            "git rebase --continue",
            "git rebase --strategy ort --no-strategy main",
            "git cherry-pick topic",
            "git revert HEAD",
            "git pull",
            "git pull --rebase",
            "git submodule update --rebase",
        ] {
            assert!(replays(cmd), "{cmd}");
        }
        for cmd in [
            "git merge topic",
            "git commit -m x",
            "git rebase --strategy ort main",
            "git rebase --abort",
            "git cherry-pick --quit",
            "git cherry-pick --strategy=ort topic",
            "git pull -s ort",
        ] {
            assert!(!replays(cmd), "{cmd}");
        }
    }

    #[test]
    fn what_prunes_objects_goes_by_the_configs_hook() {
        for cmd in [
            "git gc",
            "git gc --prune=now",
            "git prune",
            "git maintenance run",
        ] {
            let found = git(cmd).unwrap().unforced;
            assert_eq!(found, Some(Unforced::RecentObjects), "{cmd}");
        }
        assert_eq!(git("git worktree prune").unwrap().unforced, None);
    }

    #[test]
    fn a_push_that_names_no_ref_goes_by_the_configs() {
        for cmd in [
            "git push",
            "git push origin",
            "git push -u origin",
            "git push --repo origin",
        ] {
            let found = git(cmd).unwrap().unforced;
            assert_eq!(found, Some(Unforced::Push), "{cmd}");
        }
        for cmd in ["git push origin main", "git push origin HEAD:topic"] {
            assert_eq!(git(cmd).unwrap().unforced, None, "{cmd}");
        }
    }

    #[test]
    fn which_refspecs_of_a_config_publish_snapshots() {
        for spec in [
            "refs/*:refs/*",
            "+refs/*",
            "+refs/f*:refs/heads/f*",
            "*:refs/heads/*",
            "refs/forge/*:refs/forge/*",
            "refs/Forge/snapshots/s:refs/heads/x",
            "refs/heads/*:refs/forge/*",
        ] {
            assert!(publishes_snapshots(spec), "{spec}");
        }
        for spec in [
            ":",
            "HEAD",
            "main",
            "+refs/heads/*:refs/heads/*",
            "refs/tags/*",
            "^refs/forge/*",
        ] {
            assert!(!publishes_snapshots(spec), "{spec}");
        }
    }
}
