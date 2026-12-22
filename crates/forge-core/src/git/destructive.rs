//! Which git commands can lose work, and what they'd lose.

use super::args::Args;
use super::fetch::moves;
use super::{Destructive, RefAtRisk, RefName};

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
    // Any occurrence counts, even one git would cancel or take as a value:
    // a snapshot too many costs nothing.
    let has = |long: &str| args.may_have(long);
    let first = args.words.first().copied();
    let known = match sub {
        "reset" if has("hard") || has("merge") || has("keep") => Some(Destructive::ResetHard),
        // Without `--force` it deletes too, when it asks which files
        // (`-i`) or your config lets it (`clean.requireForce`): only a dry
        // run, as git takes it, deletes nothing.
        "clean" if has("force") || !args.has("dry-run") => Some(Destructive::Clean),
        // Given up, or a commit passed over, it's reset as `reset --merge`
        // or `--hard` resets: what was edited to settle a conflict goes.
        "merge" | "rebase" | "cherry-pick" | "revert" | "am" if has("abort") || has("skip") => {
            Some(Destructive::ResetHard)
        }
        // `git checkout x` discards your edits to `x` when it names a
        // file, which can't be told from a branch here: any checkout with
        // a target may discard, and the snapshot is skipped when nothing
        // is uncommitted.
        "checkout" if first.is_some() || has("force") => Some(Destructive::DiscardChanges),
        "switch" if has("force") || has("discard-changes") => Some(Destructive::DiscardChanges),
        // Moved onto a file that's there, `mv -f` replaces it.
        "rm" | "mv" if has("force") => Some(Destructive::DiscardChanges),
        // `--reset -u` overwrites the worktree with the tree read.
        "read-tree" if has("reset") && args.has_short('u') => Some(Destructive::DiscardChanges),
        // The index only if git takes `--staged` as given.
        "restore" if !args.has("staged") || has("worktree") => Some(Destructive::DiscardChanges),
        "push" if drops_there(args) => Some(Destructive::ForcePush),
        // Moved or copied onto a branch that exists, `-M` and `-C` replace
        // it, reflog and all.
        "branch"
            if args.has_short('D')
                || args.has_short('M')
                || args.has_short('C')
                || ((has("delete") || has("move") || has("copy")) && has("force")) =>
        {
            Some(Destructive::DeleteBranch)
        }
        // A tag keeps no reflog: a commit only it reached goes with `gc`.
        "tag" if has("delete") || has("force") => Some(Destructive::DeleteRef),
        // A fetch can move a tag by force too: a `+` refspec, or `--force`;
        // or hide one by naming it in another case.
        "fetch" | "pull" if !moves(sub, args).is_empty() => Some(Destructive::DeleteRef),
        // It can delete or move any ref, a tag or `refs/stash` too.
        "update-ref" => Some(Destructive::DeleteRef),
        // Setting one replaces the ref that was there, a tag too.
        "symbolic-ref" if args.words.len() > 1 => Some(Destructive::DeleteRef),
        "stash" if matches!(first, Some("drop" | "clear")) => Some(Destructive::DropStash),
        _ => None,
    };
    // An option Forge doesn't know may be the one that loses work.
    known.or_else(|| args.unknown.and_then(|_| at_worst(sub)))
}

/// Whether a push can drop commits on the remote: by force, or with a
/// branch it deletes there. `:` alone pushes the branches both have.
fn drops_there(args: &Args<'_>) -> bool {
    let options = ["force", "force-with-lease", "delete", "prune"];
    options.iter().any(|option| args.may_have(option))
        || args
            .words
            .iter()
            .any(|w| w.starts_with('+') || (w.starts_with(':') && w.len() > 1))
}

/// Whether a push can change branches of the remote that its words don't
/// name: `--prune`, `--all`, or a refspec with a pattern.
fn pushes_many(args: &Args<'_>) -> bool {
    let options = ["prune", "all", "branches"];
    options.iter().any(|option| args.may_have(option)) || args.words.iter().any(|w| w.contains('*'))
}

/// The most a command can lose.
fn at_worst(sub: &str) -> Option<Destructive> {
    match sub {
        "reset" | "merge" | "rebase" | "cherry-pick" | "revert" | "am" => {
            Some(Destructive::ResetHard)
        }
        "clean" => Some(Destructive::Clean),
        "checkout" | "switch" | "rm" | "mv" | "restore" | "read-tree" => {
            Some(Destructive::DiscardChanges)
        }
        "push" => Some(Destructive::ForcePush),
        "branch" => Some(Destructive::DeleteBranch),
        "stash" => Some(Destructive::DropStash),
        "reflog" => Some(Destructive::DropReflog),
        "tag" => Some(Destructive::DeleteRef),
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
        // `refs/stash` holds every entry in its reflog, in any case.
        ("stash", ["clear", ..]) => vec![RefAtRisk::AllStashes],
        ("update-ref", [name, ..]) if RefName::from(*name).is("refs/stash") => {
            vec![RefAtRisk::AllStashes]
        }
        // git takes `1` for `stash@{1}`.
        ("stash", [_drop, entry, ..]) if entry.bytes().all(|b| b.is_ascii_digit()) => {
            vec![RefAtRisk::StashEntry(format!("stash@{{{entry}}}"))]
        }
        ("stash", [_drop, entry, ..]) => vec![RefAtRisk::StashEntry((*entry).into())],
        ("stash", _) => vec![RefAtRisk::StashEntry("stash@{0}".into())],
        ("tag", names) => names
            .iter()
            .map(|t| RefAtRisk::Ref(format!("refs/tags/{t}").into()))
            .collect(),
        ("update-ref" | "symbolic-ref", [name, ..]) => vec![RefAtRisk::Ref((*name).into())],
        ("fetch" | "pull", _) => moves(sub, args),
        ("push", words) if pushes_many(args) => {
            let remote = words.first().copied().unwrap_or("origin");
            vec![RefAtRisk::RefsUnder(
                format!("refs/remotes/{remote}/").into(),
            )]
        }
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

    /// What settles a conflict is uncommitted work: giving a merge up, or
    /// passing a commit over, resets it as `reset --merge` or `--hard` does.
    #[test]
    fn giving_up_or_passing_over_discards_what_was_edited() {
        for cmd in [
            "git merge --abort",
            "git rebase --abort",
            "git rebase --skip",
            "git cherry-pick --abort",
            "git cherry-pick --skip",
            "git revert --abort",
            "git revert --skip",
            "git am --abort",
            "git am --skip",
            "git rebase --ab",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::ResetHard), "{cmd}");
        }
        for cmd in [
            "git merge topic",
            "git merge --continue",
            "git merge --quit",
            "git rebase main",
            "git rebase --continue",
            "git rebase --quit",
            "git cherry-pick --continue",
            "git revert HEAD",
            "git am --quit",
            "git am fix.patch",
        ] {
            assert_eq!(destroys(cmd), None, "{cmd}");
        }
    }

    /// `mv -f` replaces the file it moves onto, edits and all; `clean`
    /// deletes without `--force` too, when it asks which files (`-i`) or
    /// your config lets it (`clean.requireForce`).
    #[test]
    fn a_move_onto_a_file_and_a_clean_that_isnt_a_dry_run_lose_files() {
        for cmd in [
            "git mv -f a.rs b.rs",
            "git mv --force a.rs b.rs",
            "git mv -kf a b",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::DiscardChanges), "{cmd}");
        }
        assert_eq!(destroys("git mv a.rs b.rs"), None);
        assert_eq!(destroys("git mv -n a.rs b.rs"), None);
        for cmd in [
            "git clean",
            "git clean -i",
            "git clean -d",
            "git clean -n -f",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::Clean), "{cmd}");
        }
        for cmd in ["git clean -n", "git clean --dry-run -d", "git clean -dn"] {
            assert_eq!(destroys(cmd), None, "{cmd}");
        }
        // git takes the last of them.
        for cmd in [
            "git clean -n --no-dry-run",
            "git clean -n --no-dry-run -i",
            "git clean --dry-run --no-dry-run",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::Clean), "{cmd}");
        }
        assert_eq!(destroys("git clean --no-dry-run -n"), None);
    }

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
            destroys("git restore --no-staged --staged src/a.rs"),
            None,
            "git reads the last"
        );
        for cmd in [
            "git restore --staged --no-staged src/a.rs",
            // `--staged` is the value `-s` takes, not the option.
            "git restore -s --staged src/a.rs",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::DiscardChanges), "{cmd}");
        }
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
            refs_at_risk("git stash drop 1"),
            [RefAtRisk::StashEntry("stash@{1}".into())]
        );
        assert_eq!(
            refs_at_risk("git stash drop"),
            [RefAtRisk::StashEntry("stash@{0}".into())]
        );
        assert_eq!(refs_at_risk("git stash clear"), [RefAtRisk::AllStashes]);
        assert_eq!(refs_at_risk("git reset --hard"), []);
        assert_eq!(refs_at_risk("git push origin main"), [], "not destructive");
    }

    /// A push that deletes a branch on the remote takes the ref here that
    /// kept its commits along, and one of many branches can take each.
    #[test]
    fn a_push_that_deletes_or_overwrites_branches_there_can_lose_them() {
        let remote = |branch: &str| RefAtRisk::RemoteBranch {
            remote: "origin".into(),
            branch: Some(branch.into()),
        };
        for (cmd, risked) in [
            (
                "git push origin --delete a b",
                vec![remote("a"), remote("b")],
            ),
            ("git push -d origin topic", vec![remote("topic")]),
            (
                "git push origin main :topic",
                vec![remote("main"), remote("topic")],
            ),
            ("git push origin :refs/heads/topic", vec![remote("topic")]),
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::ForcePush), "{cmd}");
            assert_eq!(refs_at_risk(cmd), risked, "{cmd}");
        }
        for (cmd, under) in [
            ("git push --prune", "refs/remotes/origin/"),
            (
                "git push --prune up refs/heads/t/*:refs/heads/t/*",
                "refs/remotes/up/",
            ),
            ("git push --all --force up", "refs/remotes/up/"),
            ("git push --branches -f", "refs/remotes/origin/"),
            ("git push up +refs/heads/*:refs/heads/*", "refs/remotes/up/"),
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::ForcePush), "{cmd}");
            assert_eq!(
                refs_at_risk(cmd),
                [RefAtRisk::RefsUnder(under.into())],
                "{cmd}"
            );
        }
        // `:` pushes the branches both have.
        for cmd in [
            "git push origin :",
            "git push origin main:topic",
            "git push --all",
        ] {
            assert_eq!(destroys(cmd), None, "{cmd}");
        }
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
    fn flags_what_deletes_or_moves_a_ref_no_reflog_keeps() {
        for cmd in [
            "git branch -M old new",
            "git branch -C old new",
            "git branch -M new",
            "git branch --move --force old new",
            "git branch -m -f old new",
            "git branch -c -f old new",
            "git branch --cop --forc old new",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::DeleteBranch), "{cmd}");
        }
        for cmd in [
            "git tag -d v1",
            "git tag --delete v1 v2",
            "git tag -f v1 main",
            "git tag -fa v1 -m release",
            "git tag v1 --force",
            "git update-ref -d refs/heads/topic",
            "git update-ref refs/tags/v1 main",
            "git update-ref -d refs/stash",
            "git symbolic-ref refs/tags/v1 refs/heads/main",
            "git symbolic-ref HEAD refs/heads/topic",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::DeleteRef), "{cmd}");
        }
        // Reading or deleting a symbolic ref leaves its target alone.
        for cmd in [
            "git symbolic-ref HEAD",
            "git symbolic-ref --short HEAD",
            "git symbolic-ref -d refs/remotes/origin/HEAD",
        ] {
            assert_eq!(destroys(cmd), None, "{cmd}");
        }
        // A branch's reflog keeps what it pointed at.
        for cmd in [
            "git branch -m old new",
            "git branch -c old new",
            "git branch -f topic main",
            "git tag v1",
            "git tag -a v1 -m release",
        ] {
            assert_eq!(destroys(cmd), None, "{cmd}");
        }
        let tag = |t: &str| RefAtRisk::Ref(format!("refs/tags/{t}").into());
        assert_eq!(
            refs_at_risk("git symbolic-ref refs/tags/v1 refs/heads/main"),
            [tag("v1")]
        );
        assert_eq!(
            refs_at_risk("git branch -M old new"),
            [
                RefAtRisk::Branch("old".into()),
                RefAtRisk::Branch("new".into())
            ]
        );
        assert_eq!(refs_at_risk("git tag -d a b"), [tag("a"), tag("b")]);
        assert_eq!(refs_at_risk("git tag -f v1 main"), [tag("v1"), tag("main")]);
        assert_eq!(
            refs_at_risk("git update-ref -d refs/heads/x"),
            [RefAtRisk::Ref("refs/heads/x".into())]
        );
        // Every spelling a Mac's disk takes for `refs/stash` drops every
        // entry; those besides ASCII are refused.
        for cmd in [
            "git update-ref -d refs/stash",
            "git update-ref -d refs/Stash",
            "git update-ref -d refs/STASH",
            "git update-ref refs/StAsH main",
        ] {
            assert_eq!(refs_at_risk(cmd), [RefAtRisk::AllStashes], "{cmd}");
        }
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
