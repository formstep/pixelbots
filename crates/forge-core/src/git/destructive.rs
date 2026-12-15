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
        // `--reset -u` overwrites the worktree with the tree read.
        "read-tree" if has("reset") && args.has_short('u') => Some(Destructive::DiscardChanges),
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
        "checkout" | "switch" | "rm" | "restore" | "read-tree" => Some(Destructive::DiscardChanges),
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

#[cfg(test)]
mod tests {
    use crate::git::testing::*;
    use crate::git::*;

    #[test]
    fn short_flags_count_in_clusters() {
        for cmd in [
            "git push -fu origin main",
            "git push -uf origin main",
            "git push origin main -f",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::ForcePush), "{cmd}");
        }
        for cmd in [
            "git branch -df topic",
            "git branch -Dq topic",
            "git branch --delete -f topic",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::DeleteBranch), "{cmd}");
        }
        assert_eq!(
            destroys("git branch -d topic"),
            None,
            "merged only: git refuses to lose it"
        );
        assert_eq!(
            destroys("git switch -fc topic"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(destroys("git restore -S src/a.rs"), None, "the index only");
        assert_eq!(
            destroys("git restore -SW src/a.rs"),
            Some(Destructive::DiscardChanges)
        );
    }

    #[test]
    fn the_refs_a_destructive_command_can_lose() {
        let remote = |remote: &str, branch: Option<&str>| RefAtRisk::RemoteBranch {
            remote: remote.into(),
            branch: branch.map(String::from),
        };
        assert_eq!(
            refs_at_risk("git push -f -o ci.skip origin main"),
            [remote("origin", Some("main"))],
            "an option's value isn't the remote"
        );
        assert_eq!(
            refs_at_risk("git push origin +topic:refs/heads/main next"),
            [
                remote("origin", Some("main")),
                remote("origin", Some("next"))
            ]
        );
        assert_eq!(refs_at_risk("git push --force"), [remote("origin", None)]);
        assert_eq!(
            refs_at_risk("git branch -D a b"),
            [RefAtRisk::Branch("a".into()), RefAtRisk::Branch("b".into())]
        );
        assert_eq!(
            refs_at_risk("git stash drop -q stash@{2}"),
            [RefAtRisk::StashEntry("stash@{2}".into())]
        );
        assert_eq!(
            refs_at_risk("git stash drop"),
            [RefAtRisk::StashEntry("stash@{0}".into())]
        );
        assert_eq!(refs_at_risk("git stash clear"), [RefAtRisk::AllStashes]);
        assert_eq!(refs_at_risk("git reset --hard"), []);
        assert_eq!(refs_at_risk("git push origin main"), [], "not destructive");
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
        assert!(
            matches!(
                git("git reflog expire --expire=now --all"),
                Err(GitRefusal::Unrecoverable(_))
            ),
            "refused: a snapshot doesn't keep what it drops"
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

    #[test]
    fn refuses_dropped_reflogs_and_flags_a_reset_read_tree() {
        assert_eq!(
            git("git reflog drop main"),
            Err(GitRefusal::Unrecoverable("reflog drop".into())),
            "a snapshot doesn't keep what it drops"
        );
        assert_eq!(
            destroys("git reflog --frobnicate"),
            Some(Destructive::DropReflog),
            "an option Forge doesn't know may drop it"
        );
        assert_eq!(
            destroys("git read-tree --reset -u HEAD"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(destroys("git read-tree HEAD"), None, "the index only");
    }
}
