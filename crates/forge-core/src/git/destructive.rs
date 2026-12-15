//! Which git commands can lose work, and what they'd lose.

use super::args::{has_short, positionals};
use super::{Destructive, RefAtRisk};

/// `git branch`, `git tag`, `git stash list`, `git remote -v` and the like
/// only list things.
pub(super) fn lists_only(sub: &str, args: &[&str]) -> bool {
    let only_flags = args.iter().all(|a| a.starts_with('-'));
    match sub {
        // Only flags known to list: `--set-upstream-to=x` and
        // `--edit-description` are flags too, and change things.
        "branch" => args.iter().all(|a| lists(a, "arvl")),
        "tag" => args.iter().all(|a| lists(a, "ln0123456789")),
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

pub(super) fn destructive(sub: &str, args: &[&str]) -> Option<Destructive> {
    let long = |flag: &str| args.contains(&flag);
    let flag = |short: char, long_form: &str| has_short(args, short) || long(long_form);
    let first = positionals(sub, args).first().copied();
    match sub {
        "reset" if long("--hard") || long("--merge") || long("--keep") => {
            Some(Destructive::ResetHard)
        }
        "clean" if flag('f', "--force") => Some(Destructive::Clean),
        // `git checkout x` discards your edits to `x` when it names a
        // file, which can't be told from a branch here: any checkout with
        // a target may discard, and the snapshot is skipped when nothing
        // is uncommitted.
        "checkout" if first.is_some() || flag('f', "--force") => Some(Destructive::DiscardChanges),
        "switch" if flag('f', "--force") || long("--discard-changes") => {
            Some(Destructive::DiscardChanges)
        }
        "rm" if flag('f', "--force") => Some(Destructive::DiscardChanges),
        "reflog" if matches!(first, Some("expire" | "delete")) => Some(Destructive::DropReflog),
        "restore" if !flag('S', "--staged") || flag('W', "--worktree") => {
            Some(Destructive::DiscardChanges)
        }
        "push"
            if flag('f', "--force")
                || args.iter().any(|a| a.starts_with("--force-with-lease"))
                || positionals(sub, args).iter().any(|p| p.starts_with('+')) =>
        {
            Some(Destructive::ForcePush)
        }
        "branch" if has_short(args, 'D') || (flag('d', "--delete") && flag('f', "--force")) => {
            Some(Destructive::DeleteBranch)
        }
        "stash" if matches!(first, Some("drop" | "clear")) => Some(Destructive::DropStash),
        _ => None,
    }
}

/// The refs besides `HEAD` that a destructive `sub` loses.
pub(super) fn at_risk(sub: &str, args: &[&str]) -> Vec<RefAtRisk> {
    let plain = positionals(sub, args);
    match (sub, plain.as_slice()) {
        ("branch", names) => names
            .iter()
            .map(|b| RefAtRisk::Branch((*b).into()))
            .collect(),
        ("stash", ["clear", ..]) => vec![RefAtRisk::AllStashes],
        ("stash", [_drop, entry, ..]) => vec![RefAtRisk::StashEntry((*entry).into())],
        ("stash", _) => vec![RefAtRisk::StashEntry("stash@{0}".into())],
        ("push", [remote, specs @ ..]) if !specs.is_empty() => specs
            .iter()
            .map(|spec| {
                let spec = spec.trim_start_matches('+');
                let dst = spec.rsplit(':').next().unwrap_or(spec);
                RefAtRisk::RemoteBranch {
                    remote: (*remote).into(),
                    branch: Some(dst.strip_prefix("refs/heads/").unwrap_or(dst).into()),
                }
            })
            .collect(),
        ("push", remote) => vec![RefAtRisk::RemoteBranch {
            remote: remote.first().map_or("origin", |r| *r).into(),
            branch: None,
        }],
        _ => Vec::new(),
    }
}

/// A `branch` or `tag` argument that only changes how things are listed:
/// short flags from `letters`, or a long listing option.
fn lists(arg: &str, letters: &str) -> bool {
    const LONG: &[&str] = &[
        "--list",
        "--all",
        "--remotes",
        "--verbose",
        "--show-current",
        "--ignore-case",
        "--omit-empty",
        "--color",
        "--no-color",
        "--column",
        "--no-column",
        "--abbrev",
        "--no-abbrev",
        "--sort",
        "--format",
    ];
    let name = arg.split('=').next().unwrap_or(arg);
    LONG.contains(&name)
        || arg
            .strip_prefix('-')
            .is_some_and(|r| !r.is_empty() && r.chars().all(|c| letters.contains(c)))
}
