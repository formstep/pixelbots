//! Which git commands can lose work, and what they'd lose.

use super::args::Args;
use super::{Destructive, RefAtRisk};

/// `git branch`, `git tag`, `git stash list`, `git remote -v` and the like
/// only list things.
pub(super) fn lists_only(sub: &str, args: &Args<'_>) -> bool {
    // Only options known to list: `--set-upstream-to=x` and
    // `--edit-description` are options too, and change things.
    const LISTING: &[&str] = &[
        "list",
        "all",
        "remotes",
        "verbose",
        "show-current",
        "ignore-case",
        "omit-empty",
        "color",
        "column",
        "abbrev",
        "sort",
        "format",
    ];
    let listing = |short: Option<char>| {
        args.options.iter().all(|o| {
            LISTING.contains(&o.spec.long) || (o.spec.short.is_some() && o.spec.short == short)
        })
    };
    let first = args.words.first().copied();
    args.unknown.is_none()
        && match sub {
            "branch" => args.words.is_empty() && listing(None),
            // `-n<lines>`: how much of each tag's message to show.
            "tag" => args.words.is_empty() && listing(Some('n')),
            "remote" => first.is_none_or(|w| matches!(w, "show" | "get-url")),
            "stash" | "notes" => matches!(first, Some("list" | "show")),
            "worktree" => first == Some("list"),
            "reflog" => first.is_none_or(|w| matches!(w, "show" | "exists")),
            _ => false,
        }
}

/// Whether a command can lose work, and how.
pub(super) fn destructive(sub: &str, args: &Args<'_>) -> Option<Destructive> {
    let has = |long: &str| args.has(long);
    let first = args.words.first().copied();
    let known = match sub {
        "reset" if has("hard") || has("merge") || has("keep") => Some(Destructive::ResetHard),
        "clean" if has("force") => Some(Destructive::Clean),
        // `git checkout x` discards your edits to `x` when it names a
        // file, which can't be told from a branch here: any checkout with
        // a target may discard, and the snapshot is skipped when nothing
        // is uncommitted.
        "checkout" if first.is_some() || has("force") => Some(Destructive::DiscardChanges),
        "switch" if has("force") || has("discard-changes") => Some(Destructive::DiscardChanges),
        "rm" if has("force") => Some(Destructive::DiscardChanges),
        "reflog" if matches!(first, Some("expire" | "delete")) => Some(Destructive::DropReflog),
        "restore" if !has("staged") || has("worktree") => Some(Destructive::DiscardChanges),
        "push"
            if has("force")
                || has("force-with-lease")
                || args.words.iter().any(|w| w.starts_with('+')) =>
        {
            Some(Destructive::ForcePush)
        }
        "branch" if args.has_short('D') || (has("delete") && has("force")) => {
            Some(Destructive::DeleteBranch)
        }
        "stash" if matches!(first, Some("drop" | "clear")) => Some(Destructive::DropStash),
        _ => None,
    };
    // An option Forge doesn't know may be the one that loses work.
    known.or_else(|| args.unknown.and_then(|_| at_worst(sub)))
}

/// The most a command can lose.
fn at_worst(sub: &str) -> Option<Destructive> {
    match sub {
        "reset" => Some(Destructive::ResetHard),
        "clean" => Some(Destructive::Clean),
        "checkout" | "switch" | "rm" | "restore" => Some(Destructive::DiscardChanges),
        "push" => Some(Destructive::ForcePush),
        "branch" => Some(Destructive::DeleteBranch),
        "stash" => Some(Destructive::DropStash),
        "reflog" => Some(Destructive::DropReflog),
        _ => None,
    }
}

/// The refs besides `HEAD` that a destructive `sub` loses.
pub(super) fn at_risk(sub: &str, args: &Args<'_>) -> Vec<RefAtRisk> {
    match (sub, args.words.as_slice()) {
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
