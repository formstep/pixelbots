//! The forms of git commands Forge refuses whatever the rules say, besides
//! the options its table refuses.

use super::args::Args;
use super::fetch::{destination, given, writes_local_refs};
use super::{GitRefusal, RefName};

/// The commands refused by what they are, not by an option: the filter,
/// merge and diff tools, `submodule foreach` and `bisect run`, `view` and
/// `visualize` run other programs; `maintenance register` and `start`
/// write your git config and schedule git with launchd, outside the
/// project. What a bisect does is its first word that isn't an option (git
/// refuses an option before it): `view` after it is a branch or a path.
pub(super) fn refused_command(sub: &str, rest: &[&str]) -> Option<GitRefusal> {
    if matches!(
        sub,
        "filter-branch" | "filter-repo" | "mergetool" | "difftool"
    ) || (sub == "submodule" && rest.contains(&"foreach"))
        || (sub == "bisect"
            && rest
                .iter()
                .find(|w| !w.starts_with('-'))
                .is_some_and(|w| matches!(*w, "run" | "view" | "visualize")))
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

/// git's own merge strategies.
const STRATEGIES: [&str; 6] = ["ort", "recursive", "resolve", "octopus", "ours", "subtree"];

/// The first merge strategy given that isn't one of git's own, with its
/// command: git takes any other name for a program, `git-merge-<name>`,
/// and tries each strategy given. `git notes merge` has strategies of its
/// own, which start nothing.
pub(super) fn strategy_not_gits(sub: &str, args: &Args<'_>) -> Option<String> {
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

/// The commands that take the address of another repository, as a word
/// or for a remote to keep.
const TAKE_AN_ADDRESS: [&str; 6] = ["clone", "fetch", "pull", "push", "remote", "submodule"];

/// The transports git speaks itself to a server, as the daemon lets them
/// through, `ssh` by its two other spellings too, and `file`, which
/// [`names_outside`] refuses.
const GITS_OWN: [&str; 7] = ["https", "ssh", "http", "git", "git+ssh", "ssh+git", "file"];

/// The program git would start for an address, by the `<name>` in
/// `git-remote-<name>`: for `<name>::<rest>` whatever the name, and for a
/// `<name>://` that isn't one of [`GITS_OWN`], compared as written, as
/// git does. A name is what git reads as one: a letter or digit, then
/// letters, digits, `+`, `-` and `.`, so `user@host:path`, `[::1]:path`
/// and a refspec name none. A word is read whole, and a long option from
/// its `=` too (`--repo=<address>`), whatever the table says the option
/// takes; not what follows a `=` in any other word, which is a push
/// option's value (`-o merge_request.title=std::fmt`).
pub(super) fn remote_helper<'a>(sub: &str, word: &'a str) -> Option<&'a str> {
    if !TAKE_AN_ADDRESS.contains(&sub) {
        return None;
    }
    let value = word
        .strip_prefix("--")
        .and_then(|option| option.split_once('='))
        .map(|(_, value)| value);
    [Some(word), value]
        .into_iter()
        .flatten()
        .find_map(|address| {
            let named = address
                .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
                .unwrap_or(address.len());
            let (name, rest) = address.split_at(named);
            let starts = name.starts_with(|c: char| c.is_ascii_alphanumeric());
            let program =
                rest.starts_with("::") || (rest.starts_with("://") && !GITS_OWN.contains(&name));
            (starts && program).then_some(name)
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
/// commands that name refs, not for this. Every `--repo` counts, and the
/// first word: git pushes to the first word if there is one, whatever
/// `--repo` says.
pub(super) fn pushes_to_itself(sub: &str, args: &Args<'_>) -> bool {
    let mut repos = args
        .options
        .iter()
        .filter(|o| o.spec.long == "repo")
        .filter_map(|o| o.value)
        .chain(args.words.first().copied());
    sub == "push"
        && repos.any(|r| {
            let r = r.trim_end_matches('/');
            matches!(r.strip_prefix("./").unwrap_or(r), "." | ".git")
        })
}

/// The first ref name besides ASCII that a command writes or deletes: a
/// fetch's destinations, the ref `update-ref` sets, both names of a
/// `symbolic-ref` (a ref written through it is written to its target),
/// the names `tag` and `branch` make, move or delete, the branch a
/// `checkout`, `switch` or `worktree add` makes, and what a push names
/// (which updates the remote-tracking branches here). A Mac's disk takes
/// some other letters for ASCII ones, so `update-ref -d refs/ſtash` is
/// `refs/stash` there and `refſ/forge/` is `refs/forge/`: no name Forge
/// compares could tell (see [`super::RefName`]).
pub(super) fn ref_not_ascii(sub: &str, args: &Args<'_>) -> Option<String> {
    let names: Vec<RefName> = match sub {
        "fetch" | "pull" => given(args)
            .iter()
            .filter_map(|spec| destination(spec).map(RefName::from))
            .collect(),
        "update-ref" => args.words.iter().take(1).map(|w| (*w).into()).collect(),
        "symbolic-ref" => args.words.iter().map(|w| (*w).into()).collect(),
        // With `--list`, the words are patterns to list by: as git reads
        // it, so `--list --no-list -D x` deletes `x`.
        "tag" | "branch" if !args.has("list") => args.words.iter().map(|w| (*w).into()).collect(),
        "checkout" | "switch" | "worktree" => args
            .options
            .iter()
            .filter(|o| {
                matches!(o.spec.short, Some('b' | 'B' | 'c' | 'C')) || o.spec.long == "orphan"
            })
            .filter_map(|o| o.value.map(RefName::from))
            .collect(),
        // The first word is the remote, unless `--repo` names it.
        "push" => {
            let remote = usize::from(!args.may_have("repo"));
            args.words
                .iter()
                .skip(remote)
                .map(|w| (*w).into())
                .collect()
        }
        _ => return None,
    };
    names
        .into_iter()
        .find(|name| !name.is_ascii())
        .map(|name| name.to_string())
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
        "fetch" | "pull" if args.may_have("prune") => given(args)
            .into_iter()
            .find(|spec| writes_local_refs(spec))
            .map(|spec| format!("{sub} --prune {spec}")),
        _ => None,
    }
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

    /// `git bisect view` starts another program, as `bisect run` does,
    /// under either of its names and whatever follows. git takes what to do
    /// from the first word alone: after it, the same word is a branch or a
    /// path.
    #[test]
    fn refuses_bisect_where_it_starts_a_program() {
        for cmd in [
            "git bisect view",
            "git bisect visualize",
            "git bisect view --stat",
            "git bisect visualize status",
            "git-bisect view",
            "git bisect run make",
            "git bisect run",
            "git-bisect run make",
            // git refuses these itself: an option or `--` comes before.
            "git bisect -- view",
            "git bisect --quiet view",
            "git bisect --no-checkout run make",
            "git bisect -- run make",
        ] {
            assert_eq!(
                git(cmd),
                Err(GitRefusal::RunsPrograms("bisect".into())),
                "{cmd}"
            );
        }
        // The rest of a bisect goes on.
        for cmd in [
            "git bisect start HEAD v1.0",
            "git bisect good",
            "git bisect bad HEAD~2",
            "git bisect skip",
            "git bisect log",
            "git bisect reset",
            "git bisect start HEAD v1 -- view",
            "git bisect start HEAD v1 -- src run visualize",
            "git bisect good view",
            "git bisect bad run",
            "git bisect reset visualize",
        ] {
            assert_eq!(action(cmd), GitAction::Write, "{cmd}");
        }
    }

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

    /// For an address `<name>::<rest>`, and for a `<name>://` it doesn't
    /// speak itself, git starts a program `git-remote-<name>`: refused
    /// before git starts, typed or given to a remote, in any command that
    /// takes an address.
    #[test]
    fn refuses_an_address_git_starts_a_program_for() {
        for (cmd, name) in [
            ("git fetch ext::sh", "ext"),
            ("git fetch x::y main", "x"),
            ("git pull x::y main", "x"),
            ("git push x::y HEAD", "x"),
            ("git push --repo=x::y", "x"),
            ("git push --repo x::y", "x"),
            ("git clone x::y copy", "x"),
            ("git clone -q -- x::y copy", "x"),
            ("git remote add up x::y", "x"),
            ("git remote add -f up x::y", "x"),
            ("git remote set-url up x::y", "x"),
            ("git remote set-url --push up x::y", "x"),
            ("git remote set-url --add up x::y", "x"),
            ("git submodule add x::y sub", "x"),
            ("git submodule add -b main -- x::y sub", "x"),
            ("git submodule set-url sub x::y", "x"),
            ("git-fetch x::y", "x"),
            // A transport git speaks, named as a program: `git-remote-ssh`
            // is none of git's own, so it's whatever the `PATH` has.
            ("git fetch ssh::y", "ssh"),
            ("git fetch git::y", "git"),
            ("git fetch https::https://example.com/x", "https"),
            ("git fetch http::y", "http"),
            // A name as git reads one: letters, digits, `+`, `-`, `.`.
            ("git fetch a+b-c.d::y", "a+b-c.d"),
            ("git fetch 9p::y", "9p"),
            ("git fetch host::path", "host"),
            // A `<name>://` git has no transport of its own for.
            ("git fetch x://y", "x"),
            ("git fetch ftp://example.com/x", "ftp"),
            ("git fetch ftps://example.com/x", "ftps"),
            ("git clone rsync://example.com/x copy", "rsync"),
            ("git remote add up ftp://example.com/x", "ftp"),
            ("git submodule add ftp://example.com/x sub", "ftp"),
            ("git push --repo=ftp://example.com/x", "ftp"),
            // git compares the name as written, and a Mac's disk doesn't:
            // `git-remote-HTTPS` is `git-remote-https` there.
            ("git fetch HTTPS://example.com/x", "HTTPS"),
            ("git fetch Ssh://example.com/x", "Ssh"),
            // Wherever in the command it stands, as an option's value too.
            ("git fetch --multiple origin x::y", "x"),
            ("git push -o x::y origin", "x"),
            ("git fetch --no-such-option=x::y", "x"),
        ] {
            let refused = git(cmd).expect_err(cmd);
            let GitRefusal::RemoteHelper(shown, program) = &refused else {
                panic!("{cmd}: {refused:?}");
            };
            assert_eq!(program, name, "{cmd}");
            assert!(shown.contains(name), "{cmd}: {shown}");
        }
        let said = git("git fetch ext::sh").expect_err("refused").to_string();
        assert!(said.contains("`git-remote-ext`"), "{said}");
    }

    /// What only looks like such an address, and the addresses git speaks
    /// itself: none is refused for its transport.
    #[test]
    fn an_address_git_reaches_itself_isnt_refused_for_its_transport() {
        for cmd in [
            "git fetch https://example.com/x",
            "git fetch http://example.com/x main",
            "git fetch ssh://git@example.com:22/x",
            "git fetch git://example.com/x",
            // git's other spellings of `ssh://`, for which it starts none.
            "git fetch git+ssh://example.com/x",
            "git fetch ssh+git://example.com/x",
            "git clone https://example.com/x copy",
            "git push https://example.com/x HEAD:refs/heads/main",
            "git push --repo=https://example.com/x",
            "git remote add up git@example.com:me/x.git",
            "git remote set-url up ssh://git@example.com/me/x.git",
            "git submodule add https://example.com/x sub",
            // `user@host:path`, with a port, a host by its number, and a
            // path that starts at the root.
            "git fetch git@example.com:me/x.git",
            "git fetch example.com:me/x.git",
            "git fetch [::1]:me/x.git",
            "git fetch git@[::1]:me/x.git",
            "git fetch ssh://[::1]:22/me/x.git",
            "git fetch example.com:/srv/x.git",
            // A remote by its name, and refspecs.
            "git fetch origin main",
            "git fetch origin +refs/heads/*:refs/remotes/origin/*",
            "git push origin HEAD:refs/heads/topic",
            "git push origin :topic",
            "git push --force-with-lease=main:0123abc origin main",
            "git pull origin main:main",
            "git fetch -o key=value origin",
            // What a push option says, which is no address.
            "git push -o merge_request.title=std::fmt origin main",
            "git push --push-option=merge_request.title=std::fmt origin main",
            "git push -o ci.variable=URL=ftp://example.com origin main",
            // A name starts with a letter or a digit.
            "git fetch origin +x::y",
            "git push origin .x::y",
        ] {
            let read = git(cmd);
            assert!(!matches!(read, Err(GitRefusal::RemoteHelper(..))), "{cmd}");
            assert!(read.is_ok(), "{cmd}: {read:?}");
        }
        // A command that takes no address reads `::` as it did: a path
        // in a revision, a message.
        for cmd in [
            "git log --grep=x::y",
            "git commit -m x::y",
            "git show HEAD:src/a::b.rs",
            "git grep std::fmt",
        ] {
            assert!(git(cmd).is_ok(), "{cmd}: {:?}", git(cmd));
        }
        // A repository on this Mac keeps its own refusal.
        for cmd in ["git fetch file:///srv/x", "git clone FILE:///srv/x copy"] {
            assert!(matches!(git(cmd), Err(GitRefusal::Outside(_))), "{cmd}");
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
            // A later `--no-prune` may be a value git takes: still refused.
            "git fetch --prune --no-prune origin refs/heads/*:refs/heads/*",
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
    fn a_ref_named_besides_ascii_is_never_written_or_deleted() {
        for (cmd, shown) in [
            // A Mac's disk takes each for an ASCII name: `refs/stash`,
            // `refs/forge/snapshots/1`, `refs/tags/`.
            (
                "git update-ref -d refs/\u{17F}tash",
                "update-ref refs/\u{17F}tash",
            ),
            (
                "git update-ref -d refs/\u{FB06}ash",
                "update-ref refs/\u{FB06}ash",
            ),
            (
                "git update-ref ref\u{17F}/forge/snapshots/1 main",
                "update-ref ref\u{17F}/forge/snapshots/1",
            ),
            (
                "git symbolic-ref refs/heads/\u{17F}tuff refs/heads/main",
                "symbolic-ref refs/heads/\u{17F}tuff",
            ),
            (
                "git fetch origin +refs/heads/*:refs/tag\u{17F}/*",
                "fetch refs/tag\u{17F}/*",
            ),
            (
                "git fetch origin +main:refs/tags/v\u{17F}",
                "fetch refs/tags/v\u{17F}",
            ),
            (
                "git fetch -f origin tag v\u{17F}",
                "fetch refs/tags/v\u{17F}",
            ),
            (
                "git fetch --refmap=+refs/heads/*:refs/tag\u{17F}/* origin main",
                "fetch refs/tag\u{17F}/*",
            ),
            ("git pull origin +main:\u{17F}tuff", "pull \u{17F}tuff"),
            ("git tag -d v\u{17F}", "tag v\u{17F}"),
            ("git tag -f v\u{17F} main", "tag v\u{17F}"),
            ("git branch -D \u{17F}tuff", "branch \u{17F}tuff"),
            ("git branch -M a \u{17F}tuff", "branch \u{17F}tuff"),
            // A ref written through a symbolic one is written to its target.
            (
                "git symbolic-ref refs/heads/x ref\u{17F}/forge/snapshots/1",
                "symbolic-ref ref\u{17F}/forge/snapshots/1",
            ),
            ("git checkout -b \u{17F}tuff", "checkout \u{17F}tuff"),
            ("git checkout -B \u{17F}tuff main", "checkout \u{17F}tuff"),
            ("git checkout --orphan \u{17F}tuff", "checkout \u{17F}tuff"),
            ("git switch -c \u{17F}tuff", "switch \u{17F}tuff"),
            ("git switch -C \u{17F}tuff", "switch \u{17F}tuff"),
            ("git switch --orphan \u{17F}tuff", "switch \u{17F}tuff"),
            ("git worktree add -b \u{17F}tuff x", "worktree \u{17F}tuff"),
            ("git push origin main:\u{17F}tuff", "push main:\u{17F}tuff"),
            ("git push -f origin :\u{17F}tuff", "push :\u{17F}tuff"),
            ("git push --repo=origin \u{17F}tuff", "push \u{17F}tuff"),
            // git reads the last of `--list` and `--no-list`.
            (
                "git branch --list --no-list -D \u{17F}tuff",
                "branch \u{17F}tuff",
            ),
            // `--list` here is the message, which `-m` takes.
            ("git tag -m --list \u{17F}tuff", "tag \u{17F}tuff"),
        ] {
            assert_eq!(
                git(cmd),
                Err(GitRefusal::RefNotAscii(shown.into())),
                "{cmd}"
            );
        }
        // What git only reads, or names on the remote, may be in any letters.
        for cmd in [
            "git fetch origin \u{17F}tuff",
            "git fetch origin refs/heads/\u{17F}tuff:refs/remotes/origin/x",
            "git branch --list \u{17F}*",
            "git tag -l v\u{17F}*",
            "git commit -m caf\u{E9}",
            "git log \u{17F}tuff",
            "git update-ref refs/heads/x \u{17F}tuff",
            "git checkout \u{17F}tuff",
            "git push https://example.com/caf\u{E9}.git main",
        ] {
            assert!(git(cmd).is_ok(), "{cmd}");
        }
    }

    #[test]
    fn refuses_aliases_and_unknown_commands() {
        assert_eq!(git("git co main"), Err(GitRefusal::Unknown("co".into())));
        assert_eq!(git("git"), Err(GitRefusal::Missing));
        assert_eq!(git("git --no-pager"), Err(GitRefusal::Missing));
    }
}
