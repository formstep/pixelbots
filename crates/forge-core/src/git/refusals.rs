//! The forms of git commands Forge refuses whatever the rules say, besides
//! the options its table refuses.

use super::GitRefusal;
use super::args::Args;

/// The commands refused by what they are, not by an option: the filter,
/// merge and diff tools and `submodule foreach` and `bisect run` run other
/// programs; `maintenance register` and `start` write your git config and
/// schedule git with launchd, outside the project.
pub(super) fn refused_command(sub: &str, rest: &[&str]) -> Option<GitRefusal> {
    if matches!(
        sub,
        "filter-branch" | "filter-repo" | "mergetool" | "difftool"
    ) || (sub == "submodule" && rest.contains(&"foreach"))
        || (sub == "bisect" && rest.contains(&"run"))
    {
        return Some(GitRefusal::RunsPrograms(sub.into()));
    }
    if sub == "maintenance"
        && let Some(what) = rest
            .iter()
            .find(|w| matches!(**w, "register" | "unregister" | "start" | "stop"))
    {
        return Some(GitRefusal::OtherFiles(format!("maintenance {what}")));
    }
    None
}

/// Whether a word, or an option's value, names a path that may be outside
/// the project: absolute, from home, a `file:` URL, or through `..`. Git
/// diffs two such paths without `--no-index` and reads or writes them for
/// `commit -F`, `hash-object`, `worktree add`, `bundle create`, `clone`
/// and more, which the file permissions never see. Revision ranges like
/// `main..topic` have no `..` part and stay allowed.
pub(super) fn names_outside(word: &str) -> bool {
    let mut values = vec![word];
    if let Some((_, value)) = word.split_once('=') {
        values.push(value);
    }
    // A short option's value can be attached: `-F/etc/passwd`.
    if !word.starts_with("--")
        && let Some(value) = word.strip_prefix('-').and_then(|w| w.get(1..))
    {
        values.push(value);
    }
    values.into_iter().any(|v| {
        v.starts_with('/')
            || v.starts_with('~')
            || v.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("file:"))
            || v.split('/').any(|part| part == "..")
    })
}

/// Whether a refspec could change or publish `refs/forge/` without naming
/// it: a pattern covering it where refs are written (a fetch's
/// destination, deleted too with `--prune`), and for a push on either side
/// (the source is published, the destination overwritten or pruned).
pub(super) fn may_touch_forge_refs(sub: &str, word: &str) -> bool {
    let sides = match (sub, word.split_once(':')) {
        ("fetch" | "pull" | "remote" | "clone", Some((_, dst))) => [dst, ""],
        ("push", Some((src, dst))) => [src, dst],
        ("push", None) => [word, ""],
        _ => return false,
    };
    sides.into_iter().any(|side| {
        let side = side.trim_start_matches('+').to_ascii_lowercase();
        side.split_once('*')
            .is_some_and(|(prefix, _)| "refs/forge/".starts_with(prefix))
    })
}

/// Whether a push goes to this repository itself (`git push . a:b`), which
/// changes its refs by refspec: the `refs/forge` checks are made for the
/// commands that name refs, not for this.
pub(super) fn pushes_to_itself(sub: &str, args: &Args<'_>) -> bool {
    let repo = args
        .options
        .iter()
        .find(|o| o.spec.long == "repo")
        .and_then(|o| o.value)
        .or_else(|| args.words.first().copied());
    sub == "push"
        && repo.is_some_and(|r| {
            let r = r.trim_end_matches('/');
            matches!(r.strip_prefix("./").unwrap_or(r), "." | ".git")
        })
}

/// The forms that lose what a snapshot can't bring back, beyond the
/// options the table refuses: `clean` forced twice also deletes nested
/// repositories; `worktree remove --force` deletes another worktree's
/// uncommitted work; a fetch with `--prune` into anywhere but
/// `refs/remotes/` deletes local branches or tags, reflogs and all;
/// `reflog expire`, `delete` and `drop` delete reflog entries, and the
/// commits only they reach go with the next `gc` (a snapshot keeps `HEAD`
/// and the worktree, not every reflog).
pub(super) fn loses_unrecoverably(sub: &str, args: &Args<'_>) -> Option<String> {
    let forced = args
        .options
        .iter()
        .filter(|o| o.spec.long == "force")
        .count();
    let first = args.words.first().copied();
    match sub {
        "clean" if forced >= 2 => Some("clean -ff".into()),
        "worktree" if first == Some("remove") && forced >= 1 => {
            Some("worktree remove --force".into())
        }
        // git reads its subcommand from the first word after `reflog`,
        // which is the first word here too.
        "reflog" if matches!(first, Some("expire" | "delete" | "drop")) => {
            first.map(|what| format!("reflog {what}"))
        }
        "fetch" | "pull" if args.has("prune") => {
            let refmaps = args
                .options
                .iter()
                .filter(|o| o.spec.long == "refmap")
                .filter_map(|o| o.value);
            // The first word is the repository; refspecs follow it.
            let specs = refspecs(args.words.get(1..).unwrap_or_default());
            refmaps
                .map(String::from)
                .chain(specs)
                .find(|spec| writes_local_refs(spec))
                .map(|spec| format!("{sub} --prune {spec}"))
        }
        _ => None,
    }
}

/// A fetch's refspecs as git reads them: `tag <name>` is short for
/// `refs/tags/<name>:refs/tags/<name>`.
fn refspecs(words: &[&str]) -> Vec<String> {
    let mut specs = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match (*word, words.as_slice().first()) {
            ("tag", Some(name)) => {
                specs.push(format!("refs/tags/{name}:refs/tags/{name}"));
                words.next();
            }
            _ => specs.push((*word).to_string()),
        }
    }
    specs
}

/// Whether a fetch refspec writes anywhere but remote-tracking refs: a
/// destination like `main` or `refs/heads/*` is a local branch.
fn writes_local_refs(spec: &str) -> bool {
    spec.trim_start_matches('+')
        .split_once(':')
        .is_some_and(|(_, dst)| !dst.is_empty() && !dst.starts_with("refs/remotes/"))
}

#[cfg(test)]
mod tests {
    use crate::git::testing::*;
    use crate::git::*;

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
            // Short options in a cluster, long ones abbreviated.
            "git rebase -ix make main",
            "git rebase --exe=make main",
            "git fetch --upload=touch origin",
            "git push --receive=touch origin main",
            "git clone -qu touch ../a b",
            "git grep -iOtouch main",
            "git grep --open-files=touch main",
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
        for cmd in [
            "git clone --config=core.hooksPath=x ../a b",
            "git clone -qc core.fsmonitor=touch ../a b",
            "git clone -ccore.fsmonitor=touch ../a b",
            "git clone --conf=core.hooksPath=x ../a b",
        ] {
            assert_eq!(git(cmd), Err(GitRefusal::Config), "{cmd}");
        }
        // `push -u` sets the upstream; it runs nothing.
        assert_eq!(action("git push -u origin topic"), GitAction::Push);
    }

    #[test]
    fn refuses_files_git_would_name_itself() {
        for cmd in [
            "git log --output=/Users/me/.zshrc --format=x",
            "git diff --output /tmp/x",
            "git show --outp=/tmp/x HEAD",
            "git diff --no-index /Users/me/.ssh/id_rsa /dev/null",
            "git grep --no-index secret",
            "git blame --contents=/etc/passwd src/lib.rs",
            "git archive --output=/tmp/a.tar HEAD",
            "git archive -o /tmp/a.tar HEAD",
            "git archive -vo /tmp/a.tar HEAD",
            "git format-patch -o /tmp/patches HEAD~1",
            "git format-patch --output-directory=/tmp/p HEAD~1",
            "git update-ref --stdin",
            "git fetch --stdin origin",
            "git push --stdin origin",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::OtherFiles(_))),
                "{cmd}: {:?}",
                git(cmd)
            );
        }
        // Their look-alikes still work.
        assert_eq!(action("git log --oneline"), GitAction::Read);
        assert_eq!(action("git diff main..topic"), GitAction::Read);
        assert_eq!(action("git log main...topic -- src/a.rs"), GitAction::Read);
        assert_eq!(action("git show HEAD:src/a.rs"), GitAction::Read);
        assert_eq!(
            action("git clone https://github.com/acme/shop.git shop"),
            GitAction::Write
        );
        assert_eq!(
            action("git fetch origin +refs/heads/*:refs/remotes/origin/*"),
            GitAction::Write
        );
        assert_eq!(
            action("git diff --output-indicator-new=+ HEAD"),
            GitAction::Read
        );
        assert_eq!(action("git format-patch HEAD~1"), GitAction::Write);
        assert_eq!(action("git checkout --ours src/lib.rs"), GitAction::Write);
    }

    #[test]
    fn refuses_paths_outside_the_project() {
        for cmd in [
            // `diff` without `--no-index` diffs files outside.
            "git diff ../outside/secret /dev/null",
            "git diff /Users/me/.ssh/id_rsa src/a.rs",
            "git diff src/a.rs ../../x",
            "git commit -F /Users/me/.zshrc",
            "git commit -F/Users/me/.zshrc",
            "git commit --file=/Users/me/.zshrc",
            "git tag -a v1 -F ../notes",
            "git hash-object -w /etc/passwd",
            "git add --pathspec-from-file=/tmp/list",
            "git worktree add /tmp/elsewhere",
            "git bundle create ../all.bundle --all",
            "git checkout-index -a --prefix=/tmp/copy/",
            "git clone /Users/me/other-repo copy",
            "git clone file:///Users/me/other-repo copy",
            "git fetch ~/other-repo main",
            "git remote add mine ../other-repo",
            "git log -- ~",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::Outside(_))),
                "{cmd}: {:?}",
                git(cmd)
            );
        }
    }

    #[test]
    fn refuses_cleaning_what_a_snapshot_cant_save() {
        for cmd in [
            "git clean -fdx",
            "git clean -fX",
            "git clean -x -f",
            "git clean -n -x",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::Unrecoverable(_))),
                "{cmd}: {:?}",
                git(cmd)
            );
        }
        assert_eq!(
            git("git clean -fd").map(|c| c.destructive),
            Ok(Some(Destructive::Clean))
        );
    }

    #[test]
    fn refuses_what_a_snapshot_cant_bring_back() {
        for cmd in [
            // Forced twice, clean deletes nested repositories too.
            "git clean -ff",
            "git clean -fdf",
            "git clean -f -f -d",
            "git clean --force --force",
            // Another worktree's uncommitted work.
            "git worktree remove --force wt",
            "git worktree remove -f wt",
            // Pruning into local branches or tags deletes them, reflogs
            // and all.
            "git fetch --prune origin refs/heads/*:refs/heads/*",
            "git fetch -p . refs/heads/nomatch*:refs/heads/*",
            "git fetch --prune origin main:main",
            "git fetch --prune origin +refs/tags/*:refs/tags/*",
            "git fetch --prune --refmap=+refs/heads/*:refs/heads/* origin",
            "git pull --prune origin topic:topic",
            "git fetch --prune-tags origin",
            "git fetch -P origin",
            // `tag <name>` is the refspec `refs/tags/<name>:refs/tags/<name>`.
            "git fetch --prune origin tag v*",
            "git fetch -p origin tag v1",
            "git pull --prune origin tag v*",
            "git fetch --prune origin main tag v*",
            "git fetch --prune origin tag v* main",
            // Commits only a reflog reaches go with the next `gc`.
            "git reflog expire --expire=now --all",
            "git reflog expire --expire-unreachable=now refs/heads/main",
            "git reflog delete HEAD@{1}",
            "git reflog drop main",
            "git reflog -n expire --all",
            "git reflog --verbose drop HEAD",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::Unrecoverable(_))),
                "{cmd}: {:?}",
                git(cmd)
            );
        }
        for cmd in [
            "git fetch --prune origin",
            "git fetch --prune origin main",
            "git fetch --prune origin +refs/heads/*:refs/remotes/origin/*",
            "git fetch origin main:main",
            "git fetch origin tag v1",
            "git fetch --prune origin main tag",
            "git worktree remove wt",
            "git worktree add -f wt topic",
            "git clean -fd",
            "git reflog",
            "git reflog show main",
            "git reflog exists refs/heads/main",
        ] {
            assert!(git(cmd).is_ok(), "{cmd}: {:?}", git(cmd));
        }
    }

    #[test]
    fn refuses_a_bundle_read_from_a_path() {
        assert!(
            matches!(
                git("git clone --bundle-uri=lnk/secret.bundle ./src.git d"),
                Err(GitRefusal::OtherFiles(_))
            ),
            "{:?}",
            git("git clone --bundle-uri=lnk/secret.bundle ./src.git d")
        );
    }

    #[test]
    fn refuses_changing_forges_snapshots() {
        for cmd in [
            "git update-ref -d refs/forge/snapshots/1",
            "git update-ref -d refs/Forge/snapshots/1",
            "git update-ref -d REFS/FORGE/snapshots/1",
            "git push origin refs/forge/snapshots/1",
            "git tag -d refs/forge/snapshots/1",
            // Patterns that cover it, and mirrors that fetch that way.
            "git fetch --prune origin +refs/*:refs/*",
            "git fetch -p origin refs/*:refs/*",
            "git pull origin +refs/f*:refs/f*",
            "git fetch origin +refs/*:REFS/*",
            "git remote add --mirror=fetch backup https://example.com/x.git",
            "git clone --mirror https://example.com/x.git",
        ] {
            assert!(matches!(git(cmd), Err(GitRefusal::ForgeRefs(_))), "{cmd}");
        }
        assert_eq!(action("git show refs/forge/snapshots/1"), GitAction::Read);
    }

    #[test]
    fn refuses_aliases_and_unknown_commands() {
        assert_eq!(git("git co main"), Err(GitRefusal::Unknown("co".into())));
        assert_eq!(git("git"), Err(GitRefusal::Missing));
        assert_eq!(git("git --no-pager"), Err(GitRefusal::Missing));
    }
}
