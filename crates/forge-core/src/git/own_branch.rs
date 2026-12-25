//! What a git command may not write from a card's copy of the repository
//! (spec §8.6): all copies share the repository's branches, tags and stash
//! with your checkout, so a command there whose words write any but the
//! card's own branch is refused. What its words don't show (a commit after
//! `git checkout topic`) is kept by the snapshots, as anywhere.

use super::RefName;
use super::args::Args;
use super::fetch::{destination, given};

/// What `git sub` writes besides `branch` as its words say, as Forge shows
/// it; `None` if that's nothing. For a command that doesn't only list.
pub(super) fn writes_elsewhere(sub: &str, args: &Args<'_>, branch: &str) -> Option<String> {
    let own = Own(branch);
    let found = match sub {
        // One stash for all, whatever is done to it.
        "stash" => Some(String::new()),
        // Other copies are worktrees too, which these remove, move or lock,
        // and a new one makes a branch named after its folder.
        "worktree" => args.words.first().map(ToString::to_string),
        "tag" if !args.has("list") => args.words.first().map(ToString::to_string),
        "branch" if !args.has("list") => branch_command(args, &own),
        "checkout" | "switch" => checked_out(sub, args, &own),
        "fetch" | "pull" => fetched(args, &own),
        "push" => pushed(args, &own),
        "rebase" => rebased(args, &own),
        "update-ref" => {
            let name = args.words.first().copied();
            name.filter(|name| *name != "HEAD" && own.is_other(name))
                .map(String::from)
        }
        // Anything but `HEAD` to the branch itself has a later commit write
        // through it to another.
        "symbolic-ref" => match args.words.as_slice() {
            ["HEAD", to] if own.is(to) => None,
            // Alone, it's read, unless it's deleted.
            [_] if !args.may_have("delete") => None,
            words => words.last().map(ToString::to_string),
        },
        _ => None,
    };
    found.map(|what| format!("{sub} {what}").trim_end().to_string())
}

/// The card's branch, by its short name.
struct Own<'a>(&'a str);

impl Own<'_> {
    /// Whether `name` is its full name, in the very letters: on a Mac's disk
    /// another case is the same file, and to git another branch.
    fn is(&self, name: &str) -> bool {
        name.strip_prefix("refs/heads/") == Some(self.0)
    }

    /// Whether the ref `name`, as `update-ref` takes it, is a branch or a tag
    /// but this one, the stash, or a ref of another worktree, whose `HEAD`
    /// leads to the branch it's on.
    fn is_other(&self, name: &str) -> bool {
        let shared = [
            "refs/heads/",
            "refs/tags/",
            "refs/stash",
            "main-worktree/",
            "worktrees/",
        ];
        let name_on_disk = RefName::from(name);
        !self.is(name) && shared.iter().any(|at| name_on_disk.starts_with(at))
    }
}

/// `git branch` with the name of another branch, or that renames or copies
/// one: this one, by another name, is another.
fn branch_command(args: &Args<'_>, own: &Own<'_>) -> Option<String> {
    for (long, short, upper) in [("move", 'm', 'M'), ("copy", 'c', 'C')] {
        if args.may_have(long) || args.has_short(short) || args.has_short(upper) {
            return Some(format!("--{long}"));
        }
    }
    if args.may_have("delete-merged") {
        return Some("--delete-merged".into());
    }
    // Each word is one to delete; else the first is the branch, and what
    // follows is where it starts.
    let deletes = args.may_have("delete") || args.has_short('D');
    let branches = if deletes { args.words.len() } else { 1 };
    let mut written = args.words.iter().take(branches);
    written
        .find(|name| **name != own.0)
        .map(ToString::to_string)
}

/// A branch `sub`, `checkout` or `switch`, makes, moves or goes on.
fn checked_out(sub: &str, args: &Args<'_>, own: &Own<'_>) -> Option<String> {
    let made = args.options.iter().find_map(|o| {
        let makes = matches!(o.spec.short, Some('b' | 'B' | 'c' | 'C'))
            || matches!(o.spec.long, "orphan" | "create" | "force-create");
        o.value.filter(|name| makes && *name != own.0)
    });
    if let Some(name) = made {
        return Some(name.into());
    }
    // `-t origin/topic` makes `topic`.
    let tracks = args.may_have("track") && !args.has("detach");
    let named = args.options.iter().any(|o| o.value == Some(own.0));
    if tracks && !named {
        return Some("--track".into());
    }
    if args.may_have("ignore-other-worktrees") {
        return Some("--ignore-other-worktrees".into());
    }
    // `switch` takes only a branch, which the next commit would write;
    // `checkout` may as well name a file or a commit.
    let goes_on = sub == "switch" && !named && !args.has("detach") && !args.has_short('d');
    let to = args.words.first().filter(|to| goes_on && **to != own.0);
    to.map(ToString::to_string)
}

/// Where a fetch writes, but for remote-tracking refs.
fn fetched(args: &Args<'_>, own: &Own<'_>) -> Option<String> {
    if args.may_have("tags") {
        return Some("--tags".into());
    }
    given(args).into_iter().find(|spec| {
        destination(spec).is_some_and(|to| {
            let tracks = to.starts_with("refs/remotes/") || to.starts_with("remotes/");
            !(tracks || to == own.0 || own.is(to))
        })
    })
}

/// A branch or tag a push writes there but the one of this name.
fn pushed(args: &Args<'_>, own: &Own<'_>) -> Option<String> {
    let many = ["all", "branches", "tags", "follow-tags", "prune"];
    if let Some(many) = many.into_iter().find(|long| args.may_have(long)) {
        return Some(format!("--{many}"));
    }
    // The first word is the remote, unless `--repo` may name it: then each
    // is looked at.
    let remote = usize::from(!args.may_have("repo"));
    let mut specs = args.words.iter().skip(remote);
    let other = specs.find(|spec| {
        let to = spec.trim_start_matches('+');
        let to = to.split_once(':').map_or(to, |(_, to)| to);
        // `HEAD` alone is the branch it's on, by its name.
        !(to == own.0 || own.is(to) || (to == "HEAD" && !spec.contains(':')))
    });
    other.map(ToString::to_string)
}

/// The branch a rebase goes on first, and moves: its second word, or its
/// first with `--root`, which takes no upstream.
fn rebased(args: &Args<'_>, own: &Own<'_>) -> Option<String> {
    if args.may_have("update-refs") {
        return Some("--update-refs".into());
    }
    let at = usize::from(!args.may_have("root"));
    let named = args.words.get(at).copied();
    named
        .filter(|name| *name != own.0 && *name != "HEAD")
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use crate::git::*;

    const OWN: &str = "forge/card-80";

    fn on_it(cmd: &str) -> Result<GitCommand, GitRefusal> {
        let argv: Vec<String> = cmd.split_whitespace().map(String::from).collect();
        classify_on(&argv, Some(OWN))
    }

    #[test]
    fn from_a_copy_no_other_branch_tag_or_stash_is_written() {
        for cmd in [
            "git stash",
            "git stash push -m wip",
            "git stash pop",
            "git stash apply",
            "git stash drop",
            "git stash clear",
            "git branch topic",
            "git branch topic forge/card-80",
            "git branch -f main HEAD",
            "git branch -D main",
            "git branch -d forge/card-80 forge/card-81",
            "git branch -m topic",
            "git branch -M forge/card-80 main",
            "git branch -c topic",
            "git branch -C forge/card-80 main",
            "git branch forge/Card-80",
            "git branch heads/forge/card-80",
            "git branch -u origin/main main",
            "git tag v1",
            "git tag -a v1 -m release",
            "git tag -d v1",
            "git tag -f v1 HEAD",
            "git checkout -b topic",
            "git checkout -B main",
            "git checkout --orphan topic",
            "git checkout -t origin/topic",
            "git checkout --ignore-other-worktrees main",
            "git switch main",
            "git switch -",
            "git switch --guess topic",
            "git switch -c topic",
            "git switch -C main",
            "git switch --create=topic",
            "git switch --orphan topic",
            "git switch --ignore-other-worktrees main",
            "git worktree add wt",
            "git worktree add --detach wt",
            "git worktree add -b topic wt",
            "git worktree remove card-81",
            "git worktree move card-81 here",
            "git worktree prune",
            "git fetch origin main:main",
            "git fetch origin +refs/heads/*:refs/heads/*",
            "git fetch origin tag v1",
            "git fetch --tags",
            "git fetch --refmap=refs/heads/*:refs/tags/* origin main",
            "git pull origin main:main",
            "git pull --tags",
            "git push origin main",
            "git push origin HEAD:main",
            "git push origin HEAD:HEAD",
            "git push origin :main",
            "git push origin --delete main",
            "git push -f origin +forge/card-80:refs/heads/main",
            "git push origin tag v1",
            "git push --all origin",
            "git push --tags",
            "git push --follow-tags",
            "git push --repo=origin main",
            "git rebase main topic",
            "git rebase --onto main a b",
            "git rebase --root topic",
            "git rebase --update-refs main",
            "git update-ref refs/heads/main HEAD",
            "git update-ref REFS/heads/main HEAD",
            "git update-ref refs/heads/forge/Card-80 HEAD",
            "git update-ref -d refs/tags/v1",
            "git update-ref -d refs/stash",
            "git update-ref main-worktree/HEAD HEAD",
            "git update-ref worktrees/card-81/HEAD HEAD",
            "git symbolic-ref HEAD refs/heads/main",
            "git symbolic-ref refs/heads/forge/card-80 refs/heads/main",
            "git symbolic-ref main-worktree/HEAD refs/heads/topic",
            "git symbolic-ref -d HEAD",
            "git-stash",
        ] {
            let refused = on_it(cmd);
            assert!(
                matches!(refused, Err(GitRefusal::OtherBranch { .. })),
                "{cmd}: {refused:?}"
            );
            // Only from a copy: elsewhere it's as it was.
            let argv: Vec<String> = cmd.split_whitespace().map(String::from).collect();
            assert!(classify(&argv).is_ok(), "{cmd}");
        }
    }

    #[test]
    fn work_on_its_own_branch_goes_on() {
        for cmd in [
            "git status",
            "git add -A",
            "git commit -m fix",
            "git commit --amend --no-edit",
            "git stash list",
            "git stash show -p",
            "git branch",
            "git branch -a",
            "git branch --list topic",
            "git branch --contains HEAD",
            "git branch -u origin/main",
            "git branch -f forge/card-80 HEAD~1",
            "git tag",
            "git tag -l v1",
            "git checkout -- src/a.rs",
            "git checkout HEAD~1",
            "git checkout forge/card-80",
            "git checkout -B forge/card-80",
            "git switch forge/card-80",
            "git switch -C forge/card-80 HEAD~1",
            "git switch --detach HEAD~1",
            "git switch -d main",
            "git worktree list",
            "git merge main",
            "git rebase main",
            "git rebase main forge/card-80",
            "git rebase --continue",
            "git reset --hard HEAD~1",
            "git cherry-pick abc123",
            "git fetch",
            "git fetch origin main",
            "git fetch origin main:refs/remotes/origin/main",
            "git pull origin main",
            "git push",
            "git push -u origin forge/card-80",
            "git push origin HEAD",
            "git push origin HEAD:refs/heads/forge/card-80",
            "git update-ref refs/heads/forge/card-80 HEAD",
            "git update-ref HEAD HEAD~1",
            "git symbolic-ref HEAD",
            "git symbolic-ref HEAD refs/heads/forge/card-80",
            "git log main",
        ] {
            assert!(on_it(cmd).is_ok(), "{cmd}: {:?}", on_it(cmd));
        }
    }

    #[test]
    fn the_refusal_says_what_it_would_write_and_where_the_run_works() {
        let said = on_it("git push origin main").expect_err("refused");
        let said = said.to_string();
        assert!(said.starts_with("`git push main` is refused"), "{said}");
        assert!(said.contains("`forge/card-80`"), "{said}");
    }
}
