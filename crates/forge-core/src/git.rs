//! What a bot's `git` command does, and the forms Forge refuses (spec §8.6).
//!
//! Bots may use git freely in project repos, with a safety net: forms that
//! change git's configuration or run arbitrary programs are refused, every
//! command is classified as a read, a write or a push for the permission
//! check, and destructive commands are flagged so the daemon can save a
//! snapshot ref first. Running git and saving snapshots is the daemon's job.

use std::fmt;

/// What a git command needs permission for (`git = { read, write, push }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GitAction {
    Read,
    Write,
    Push,
}

impl GitAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Push => "push",
        }
    }
}

/// A command that can lose work; the daemon saves a snapshot ref before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destructive {
    /// `reset --hard` or `reset --merge`/`--keep`: discards changes.
    ResetHard,
    /// `clean -f`: deletes untracked files.
    Clean,
    /// `checkout -- <paths>`, `checkout .`, `restore <paths>`: discards edits.
    DiscardChanges,
    /// `push --force` or a `+refspec`: can drop commits on the remote.
    ForcePush,
    /// `branch -D`: deletes an unmerged branch.
    DeleteBranch,
    /// `stash drop` or `stash clear`.
    DropStash,
    /// `reflog expire` or `reflog delete`: drops the history of refs.
    DropReflog,
}

impl Destructive {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ResetHard => "reset_hard",
            Self::Clean => "clean",
            Self::DiscardChanges => "discard_changes",
            Self::ForcePush => "force_push",
            Self::DeleteBranch => "delete_branch",
            Self::DropStash => "drop_stash",
            Self::DropReflog => "drop_reflog",
        }
    }
}

/// The git subcommand and its arguments, after global options.
pub fn subcommand(argv: &[String]) -> Option<(&str, Vec<&str>)> {
    let mut words = argv.iter().skip(1).map(String::as_str);
    let sub = words.find(|w| !w.starts_with('-'))?;
    Some((sub, words.collect()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GitCommand {
    pub action: GitAction,
    pub destructive: Option<Destructive>,
}

/// Why a git command is refused, whatever the bot's permissions.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitRefusal {
    #[error("`git config` is refused; Forge sets git's configuration")]
    Config,
    #[error("`git {0}` is refused: it changes git's configuration for this command")]
    GlobalOption(String),
    #[error("`git {0}` is refused: it runs other programs")]
    RunsPrograms(String),
    #[error("`git {0}` isn't a git command Forge knows; aliases are refused")]
    Unknown(String),
    #[error("`git` needs a command, e.g. `git status`")]
    Missing,
    #[error("`{0}` is refused: `refs/forge/` holds Forge's snapshots")]
    ForgeRefs(String),
}

/// Whether a command runs git: its program is `git`, by name or path.
pub fn is_git(argv: &[String]) -> bool {
    argv.first()
        .is_some_and(|p| p.rsplit('/').next() == Some("git"))
}

impl fmt::Display for GitAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Global options that change nothing about what git may touch.
const HARMLESS_GLOBAL: &[&str] = &[
    "--no-pager",
    "-P",
    "--no-optional-locks",
    "--literal-pathspecs",
];

const READS: &[&str] = &[
    "status",
    "log",
    "diff",
    "show",
    "blame",
    "grep",
    "ls-files",
    "ls-tree",
    "rev-parse",
    "describe",
    "shortlog",
    "cat-file",
    "show-ref",
    "merge-base",
    "name-rev",
    "for-each-ref",
    "count-objects",
    "rev-list",
    "diff-tree",
    "diff-index",
    "diff-files",
    "whatchanged",
    "check-ignore",
    "check-attr",
    "version",
    "help",
    "range-diff",
];

const WRITES: &[&str] = &[
    "add",
    "commit",
    "checkout",
    "switch",
    "restore",
    "reset",
    "rm",
    "mv",
    "merge",
    "rebase",
    "cherry-pick",
    "revert",
    "clean",
    "fetch",
    "pull",
    "am",
    "apply",
    "init",
    "clone",
    "worktree",
    "notes",
    "gc",
    "prune",
    "format-patch",
    "remote",
    "branch",
    "tag",
    "stash",
    "submodule",
    "bisect",
    "sparse-checkout",
    "update-ref",
    "update-index",
    "read-tree",
    "write-tree",
    "commit-tree",
    "hash-object",
    "symbolic-ref",
    "pack-refs",
    "maintenance",
    "archive",
    "reflog",
];

/// Classify `argv`, a command whose first word is `git`.
pub fn classify(argv: &[String]) -> Result<GitCommand, GitRefusal> {
    let mut words = argv.iter().skip(1).map(String::as_str).peekable();
    let sub = loop {
        match words.next() {
            None => return Err(GitRefusal::Missing),
            Some(w) if HARMLESS_GLOBAL.contains(&w) => {}
            Some(w) if w.starts_with('-') => return Err(GitRefusal::GlobalOption(w.into())),
            Some(w) => break w,
        }
    };
    let rest: Vec<&str> = words.collect();
    let has = |flag: &str| rest.contains(&flag);
    let flag_prefix = |p: &str| rest.iter().any(|a| a.starts_with(p));

    if sub == "config" || (sub == "clone" && (has("-c") || flag_prefix("--config"))) {
        return Err(GitRefusal::Config);
    }
    if let Some(what) = runs_programs(sub, &rest) {
        return Err(GitRefusal::RunsPrograms(what));
    }

    let action = if sub == "push" {
        GitAction::Push
    } else if READS.contains(&sub) || lists_only(sub, &rest) {
        GitAction::Read
    } else if WRITES.contains(&sub) {
        GitAction::Write
    } else {
        return Err(GitRefusal::Unknown(sub.into()));
    };
    if action != GitAction::Read && rest.iter().any(|a| a.contains("refs/forge")) {
        return Err(GitRefusal::ForgeRefs(format!("git {sub}")));
    }
    Ok(GitCommand {
        action,
        destructive: destructive(sub, &rest),
    })
}

/// The forms that make git run another program: `rebase --exec`,
/// `filter-branch`, the merge and diff tools, `--upload-pack` and its
/// kin, and a pager for `grep`'s matches.
fn runs_programs(sub: &str, args: &[&str]) -> Option<String> {
    let has = |flag: &str| args.contains(&flag);
    let flag_prefix = |p: &str| args.iter().any(|a| a.starts_with(p));
    if sub == "rebase" && (args.iter().any(|a| is_short_flag(a, 'x')) || flag_prefix("--exec")) {
        return Some("rebase --exec".into());
    }
    if matches!(
        sub,
        "filter-branch" | "filter-repo" | "mergetool" | "difftool"
    ) || (sub == "submodule" && has("foreach"))
        || (sub == "bisect" && has("run"))
    {
        return Some(sub.to_string());
    }
    for option in [
        "--upload-pack",
        "--receive-pack",
        "--exec",
        "--open-files-in-pager",
    ] {
        if flag_prefix(option) {
            return Some(format!("{sub} {option}"));
        }
    }
    if sub == "clone" && args.iter().any(|a| is_short_flag(a, 'u')) {
        return Some("clone -u".into());
    }
    if sub == "grep" && args.iter().any(|a| a.starts_with("-O")) {
        return Some("grep -O".into());
    }
    None
}

/// `git branch`, `git tag`, `git stash list`, `git remote -v` and the like
/// only list things.
fn lists_only(sub: &str, args: &[&str]) -> bool {
    let only_flags = args.iter().all(|a| a.starts_with('-'));
    match sub {
        "branch" | "tag" => {
            only_flags
                && !args.iter().any(|a| {
                    matches!(
                        *a,
                        "-d" | "-D" | "--delete" | "-m" | "-M" | "-c" | "-C" | "-f"
                    )
                })
        }
        "remote" => {
            only_flags
                || args
                    .first()
                    .is_some_and(|a| matches!(*a, "show" | "get-url"))
        }
        "stash" => args.first().is_some_and(|a| matches!(*a, "list" | "show")),
        "worktree" => args.first() == Some(&"list"),
        "notes" => args.first().is_some_and(|a| matches!(*a, "list" | "show")),
        "reflog" => args
            .first()
            .is_none_or(|a| a.starts_with('-') || matches!(*a, "show" | "exists")),
        _ => false,
    }
}

fn destructive(sub: &str, args: &[&str]) -> Option<Destructive> {
    let has = |flag: &str| args.contains(&flag);
    match sub {
        "reset" if has("--hard") || has("--merge") || has("--keep") => Some(Destructive::ResetHard),
        "clean"
            if args
                .iter()
                .any(|a| is_short_flag(a, 'f') || *a == "--force") =>
        {
            Some(Destructive::Clean)
        }
        // `git checkout x` discards your edits to `x` when it names a
        // file, which can't be told from a branch here: any checkout with
        // a target may discard, and the snapshot is skipped when nothing
        // is uncommitted.
        "checkout" if args.iter().any(|a| !a.starts_with('-')) || has("-f") || has("--force") => {
            Some(Destructive::DiscardChanges)
        }
        "switch" if has("-f") || has("--force") || has("--discard-changes") => {
            Some(Destructive::DiscardChanges)
        }
        "rm" if args
            .iter()
            .any(|a| is_short_flag(a, 'f') || *a == "--force") =>
        {
            Some(Destructive::DiscardChanges)
        }
        "reflog"
            if args
                .first()
                .is_some_and(|a| matches!(*a, "expire" | "delete")) =>
        {
            Some(Destructive::DropReflog)
        }
        "restore" if !has("--staged") || has("--worktree") || has("-W") => {
            Some(Destructive::DiscardChanges)
        }
        "push"
            if has("-f")
                || has("--force")
                || args
                    .iter()
                    .any(|a| a.starts_with("--force-with-lease") || a.starts_with('+')) =>
        {
            Some(Destructive::ForcePush)
        }
        "branch" if has("-D") || (has("-d") && has("--force")) => Some(Destructive::DeleteBranch),
        "stash" if args.first().is_some_and(|a| matches!(*a, "drop" | "clear")) => {
            Some(Destructive::DropStash)
        }
        _ => None,
    }
}

/// `-f`, or a cluster of short flags containing it like `-fd`.
fn is_short_flag(arg: &str, flag: char) -> bool {
    arg.strip_prefix('-')
        .is_some_and(|rest| !rest.starts_with('-') && rest.contains(flag))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(cmd: &str) -> Result<GitCommand, GitRefusal> {
        let argv: Vec<String> = cmd.split_whitespace().map(String::from).collect();
        classify(&argv)
    }

    fn action(cmd: &str) -> GitAction {
        git(cmd).unwrap().action
    }

    fn destroys(cmd: &str) -> Option<Destructive> {
        git(cmd).unwrap().destructive
    }

    #[test]
    fn refuses_config_and_its_back_doors() {
        assert_eq!(git("git config user.name x"), Err(GitRefusal::Config));
        assert_eq!(
            git("git -c core.hooksPath=/tmp commit"),
            Err(GitRefusal::GlobalOption("-c".into()))
        );
        assert_eq!(
            git("git --config-env=a=b status"),
            Err(GitRefusal::GlobalOption("--config-env=a=b".into()))
        );
        assert_eq!(
            git("git -C /etc status"),
            Err(GitRefusal::GlobalOption("-C".into()))
        );
        assert_eq!(
            git("git --git-dir=/tmp/x status"),
            Err(GitRefusal::GlobalOption("--git-dir=/tmp/x".into()))
        );
        assert_eq!(
            git("git --work-tree=/ status"),
            Err(GitRefusal::GlobalOption("--work-tree=/".into()))
        );
    }

    #[test]
    fn refuses_forms_that_run_programs() {
        for cmd in [
            "git rebase --exec make main",
            "git rebase -x make main",
            "git rebase --exec=make main",
            "git filter-branch --tree-filter rm",
            "git filter-repo --path x",
            "git submodule foreach make",
            "git bisect run make",
            "git mergetool",
            "git difftool HEAD",
            "git fetch --upload-pack=touch origin",
            "git clone -u touch ../a b",
            "git push --receive-pack=touch origin main",
            "git archive --exec=touch --remote=x HEAD",
            "git grep -Otouch main",
            "git grep --open-files-in-pager=touch main",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::RunsPrograms(_))),
                "{cmd}"
            );
        }
        assert_eq!(
            git("git clone -c core.fsmonitor=touch ../a b"),
            Err(GitRefusal::Config)
        );
        assert_eq!(
            git("git clone --config=core.hooksPath=x ../a b"),
            Err(GitRefusal::Config)
        );
        // `push -u` sets the upstream; it runs nothing.
        assert_eq!(action("git push -u origin topic"), GitAction::Push);
    }

    #[test]
    fn refuses_changing_forges_snapshots() {
        for cmd in [
            "git update-ref -d refs/forge/snapshots/1",
            "git push origin refs/forge/snapshots/1",
            "git tag -d refs/forge/snapshots/1",
        ] {
            assert!(matches!(git(cmd), Err(GitRefusal::ForgeRefs(_))), "{cmd}");
        }
        assert_eq!(action("git show refs/forge/snapshots/1"), GitAction::Read);
    }

    #[test]
    fn knows_git_by_its_program_name() {
        let argv = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert!(is_git(&argv("git status")));
        assert!(is_git(&argv("/usr/bin/git status")));
        assert!(!is_git(&argv("gitk")));
        assert!(!is_git(&argv("legit status")));
    }

    #[test]
    fn refuses_aliases_and_unknown_commands() {
        assert_eq!(git("git co main"), Err(GitRefusal::Unknown("co".into())));
        assert_eq!(git("git"), Err(GitRefusal::Missing));
        assert_eq!(git("git --no-pager"), Err(GitRefusal::Missing));
    }

    #[test]
    fn classifies_reads_writes_and_pushes() {
        for cmd in [
            "git status",
            "git --no-pager log --oneline",
            "git diff HEAD~1",
            "git branch -a",
            "git tag",
            "git stash list",
            "git remote -v",
            "git reflog",
            "git reflog show main",
        ] {
            assert_eq!(action(cmd), GitAction::Read, "{cmd}");
        }
        for cmd in [
            "git reflog expire --expire=now --all",
            "git reflog delete HEAD@{1}",
        ] {
            assert_eq!(action(cmd), GitAction::Write, "{cmd}");
        }
        for cmd in [
            "git commit -m fix",
            "git branch topic",
            "git branch -D topic",
            "git tag v1",
            "git stash",
            "git remote add evil https://x",
            "git reset --hard",
        ] {
            assert_eq!(action(cmd), GitAction::Write, "{cmd}");
        }
        assert_eq!(action("git push origin main"), GitAction::Push);
    }

    #[test]
    fn flags_destructive_commands() {
        assert_eq!(
            destroys("git reset --hard HEAD~1"),
            Some(Destructive::ResetHard)
        );
        assert_eq!(destroys("git reset --soft HEAD~1"), None);
        assert_eq!(destroys("git clean -fd"), Some(Destructive::Clean));
        assert_eq!(destroys("git clean -n"), None);
        assert_eq!(
            destroys("git checkout -- ."),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(
            destroys("git checkout ."),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(
            destroys("git checkout src/a.rs"),
            Some(Destructive::DiscardChanges),
            "a path without `--` discards edits too"
        );
        assert_eq!(destroys("git switch main"), None);
        assert_eq!(
            destroys("git switch --discard-changes main"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(
            destroys("git rm -f a.rs"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(destroys("git rm --cached a.rs"), None);
        assert_eq!(
            destroys("git reflog expire --expire=now --all"),
            Some(Destructive::DropReflog)
        );
        assert_eq!(
            destroys("git restore src/a.rs"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(destroys("git restore --staged src/a.rs"), None);
        assert_eq!(
            destroys("git push --force origin main"),
            Some(Destructive::ForcePush)
        );
        assert_eq!(
            destroys("git push origin +main"),
            Some(Destructive::ForcePush)
        );
        assert_eq!(
            destroys("git push --force-with-lease origin main"),
            Some(Destructive::ForcePush)
        );
        assert_eq!(destroys("git push origin main"), None);
        assert_eq!(
            destroys("git branch -D topic"),
            Some(Destructive::DeleteBranch)
        );
        assert_eq!(destroys("git stash drop"), Some(Destructive::DropStash));
        assert_eq!(destroys("git commit -am x"), None);
    }
}
