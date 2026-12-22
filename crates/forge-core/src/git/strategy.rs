//! Merge strategies. For any name besides its own git starts a program,
//! `git-merge-<name>` from the `PATH`, whether the command names it or your
//! git config does.

use super::args::Args;

/// git's own.
const STRATEGIES: [&str; 6] = ["ort", "recursive", "resolve", "octopus", "ours", "subtree"];

/// The first merge strategy given that isn't one of git's own, with its
/// command: git takes any other name for a program, `git-merge-<name>`,
/// and tries each strategy given. `git notes merge` has strategies of its
/// own, which start nothing.
pub(super) fn not_gits(sub: &str, args: &Args<'_>) -> Option<String> {
    if sub == "notes" {
        return None;
    }
    args.options
        .iter()
        .filter(|o| o.spec.long == "strategy")
        .filter_map(|o| o.value)
        .find(|name| !STRATEGIES.contains(name))
        .map(|name| format!("{sub} --strategy {name}"))
}

/// Whether git merges by its own strategies alone where a config sets
/// `pull.twohead` or `pull.octopus` to `value`: one or more, a space
/// between each, as git splits it.
pub fn only_gits(value: &str) -> bool {
    value.split(' ').all(|name| STRATEGIES.contains(&name))
}

/// Whether what a config adds to every merge into a branch
/// (`branch.<name>.mergeOptions`) is what a bot's own merge may be given.
///
/// That's no strategy but git's, no file git opens and nothing Forge
/// doesn't know. git splits it like a shell does; here one with a quote, a
/// backslash or anything unseen in it doesn't fit, so the two can't read it
/// differently.
pub fn merge_options_fit(value: &str) -> bool {
    let plain = |c: char| (c.is_ascii_graphic() && !matches!(c, '\'' | '"' | '\\')) || c == ' ';
    let merge = ["git", "merge"].into_iter().chain(value.split_whitespace());
    let argv: Vec<String> = merge.map(String::from).collect();
    value.chars().all(plain)
        && super::classify(&argv).is_ok_and(|git| git.files.is_empty() && git.unknown.is_none())
}

/// Whether `git sub` may replay commits by the strategy a config's
/// `pull.twohead` names: a rebase, a cherry-pick or a revert, a pull that
/// rebases and a submodule updated by a rebase. Naming one with
/// `--strategy` stands before the config's; ending one that was started
/// replays nothing.
pub(super) fn from_config(sub: &str, args: &Args<'_>) -> bool {
    matches!(
        sub,
        "rebase" | "cherry-pick" | "revert" | "pull" | "submodule"
    ) && !["strategy", "abort", "quit"].iter().any(|o| args.has(o))
}

#[cfg(test)]
mod tests {
    use crate::git::testing::*;
    use crate::git::*;

    /// A merge strategy that isn't git's own is a program git starts.
    #[test]
    fn refuses_a_merge_strategy_that_isnt_gits_own() {
        for (cmd, shown) in [
            ("git merge -s theirs topic", "merge --strategy theirs"),
            ("git merge -stheirs topic", "merge --strategy theirs"),
            (
                "git merge --strategy=theirs topic",
                "merge --strategy theirs",
            ),
            (
                "git merge --strategy theirs topic",
                "merge --strategy theirs",
            ),
            // git tries each one given.
            (
                "git merge -s ours -s theirs topic",
                "merge --strategy theirs",
            ),
            ("git merge -s Ours topic", "merge --strategy Ours"),
            ("git merge -s ./ours topic", "merge --strategy ./ours"),
            ("git pull -s theirs", "pull --strategy theirs"),
            ("git pull --rebase -s theirs", "pull --strategy theirs"),
            ("git rebase -s theirs main", "rebase --strategy theirs"),
            ("git rebase -is theirs main", "rebase --strategy theirs"),
            (
                "git cherry-pick --strategy=theirs main",
                "cherry-pick --strategy theirs",
            ),
            (
                "git revert --strategy theirs HEAD",
                "revert --strategy theirs",
            ),
        ] {
            assert_eq!(
                git(cmd),
                Err(GitRefusal::RunsPrograms(shown.into())),
                "{cmd}"
            );
        }
        // What could be `--strategy-option` too, git refuses; it's asked about.
        let short = git("git merge --strat=theirs topic").unwrap();
        assert_eq!(short.unknown.as_deref(), Some("--strat=theirs"));
        // git's own, and what only reads like one.
        for cmd in [
            "git merge -s ort topic",
            "git merge -s recursive -X theirs topic",
            "git merge --strategy=resolve topic",
            "git merge -s octopus a b",
            "git merge -s ours topic",
            "git merge -s subtree topic",
            "git merge -X theirs topic",
            "git pull -s ours",
            "git rebase -s ort -X ours main",
            "git cherry-pick --strategy=recursive -X theirs main",
            "git cherry-pick -s main",
            "git revert -s HEAD",
            "git notes merge -s union other",
        ] {
            assert_eq!(action(cmd), GitAction::Write, "{cmd}");
        }
    }

    #[test]
    fn a_configs_strategies_are_gits_own_or_not() {
        for own in ["ort", "recursive resolve", "ours", "octopus", "subtree"] {
            assert!(only_gits(own), "{own}");
        }
        // git takes what stands between two spaces, or none, for a name.
        for other in [
            "theirs",
            "ort theirs",
            "",
            "ort  resolve",
            "ort\tours",
            "Ours",
            "./ort",
        ] {
            assert!(!only_gits(other), "{other:?}");
        }
    }

    #[test]
    fn a_configs_merge_options_fit_as_a_bots_own_would() {
        for fits in [
            "",
            "--no-ff",
            "--no-ff --no-commit -s ours",
            "-X theirs --log=5",
            "--strategy=ort",
        ] {
            assert!(merge_options_fit(fits), "{fits:?}");
        }
        for not in [
            "-s theirs",
            "--no-ff --strategy=theirs",
            "-qstheirs",
            "-s ours -s theirs",
            // A file git opens, in the project or not.
            "-F /etc/hosts",
            "--file=notes.txt",
            "--frobnicate",
            // Read by git otherwise than here.
            "-s 'the'irs",
            "-s \"theirs\"",
            "-s th\\eirs",
            "-s\u{c}ort",
            "-s ort\u{a0}",
        ] {
            assert!(!merge_options_fit(not), "{not:?}");
        }
    }

    /// What replays commits goes by the config's strategy, but where the
    /// command names one, or only ends what was started.
    #[test]
    fn what_may_replay_by_the_configs_strategy() {
        let replays = |cmd: &str| git(cmd).unwrap().replays;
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
}
