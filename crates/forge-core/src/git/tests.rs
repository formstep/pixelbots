use super::*;

#[test]
fn a_snapshot_kind_reads_back_as_written() {
    let kinds = Destructive::ALL
        .iter()
        .map(|d| SnapshotKind::Before(*d))
        .chain([SnapshotKind::Restore]);
    for kind in kinds {
        assert_eq!(SnapshotKind::parse(kind.as_str()), Some(kind));
    }
    for not in ["", "Restore", "reset-hard", "before"] {
        assert_eq!(SnapshotKind::parse(not), None, "{not}");
    }
}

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

fn at_risk(cmd: &str) -> Vec<RefAtRisk> {
    git(cmd).unwrap().at_risk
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
        at_risk("git push -f -o ci.skip origin main"),
        [remote("origin", Some("main"))],
        "an option's value isn't the remote"
    );
    assert_eq!(
        at_risk("git push origin +topic:refs/heads/main next"),
        [
            remote("origin", Some("main")),
            remote("origin", Some("next"))
        ]
    );
    assert_eq!(at_risk("git push --force"), [remote("origin", None)]);
    assert_eq!(
        at_risk("git branch -D a b"),
        [RefAtRisk::Branch("a".into()), RefAtRisk::Branch("b".into())]
    );
    assert_eq!(
        at_risk("git stash drop -q stash@{2}"),
        [RefAtRisk::StashEntry("stash@{2}".into())]
    );
    assert_eq!(
        at_risk("git stash drop"),
        [RefAtRisk::StashEntry("stash@{0}".into())]
    );
    assert_eq!(at_risk("git stash clear"), [RefAtRisk::AllStashes]);
    assert_eq!(at_risk("git reset --hard"), []);
    assert_eq!(at_risk("git push origin main"), [], "not destructive");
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
fn knows_git_by_its_program_name() {
    let argv = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    assert!(is_git(&argv("git status")));
    assert!(is_git(&argv("/usr/bin/git status")));
    assert!(is_git(&argv("GIT config a b")), "one program on a Mac");
    assert!(is_git(&argv("Git status")));
    assert!(is_git(&argv("/Library/Developer/git-core/git-config a b")));
    assert!(!is_git(&argv("gitk")));
    assert!(!is_git(&argv("legit status")));
    // Git's own programs are classified as their command.
    assert_eq!(classify(&argv("GIT config a b")), Err(GitRefusal::Config));
    assert_eq!(classify(&argv("git-config a b")), Err(GitRefusal::Config));
    assert_eq!(
        classify(&argv("git-upload-pack .")),
        Err(GitRefusal::Unknown("upload-pack".into()))
    );
    assert_eq!(
        classify(&argv("git-commit -m x")).map(|c| c.action),
        Ok(GitAction::Write)
    );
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
        "git branch -vv --sort=-committerdate",
        "git branch --show-current",
        "git tag",
        "git tag -l -n3",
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
        // Flags only, but they change things.
        "git branch --set-upstream-to=origin/main",
        "git branch --unset-upstream",
        "git branch --edit-description",
        "git branch -u origin/main",
        "git tag -d",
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

#[test]
fn every_option_git_lists_reads() {
    let mut names: Vec<&str> = options::SUBCOMMANDS.iter().map(|s| s.name).collect();
    let all = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all, "a command listed twice");
    for sub in options::SUBCOMMANDS {
        for token in sub.options.split_whitespace() {
            assert!(
                token == "#" || args::Spec::parse(token).is_some(),
                "git {}: `{token}`",
                sub.name
            );
        }
    }
}

#[test]
fn refuses_options_in_any_spelling() {
    let refused = |cmds: &[&str], why: fn(&GitRefusal) -> bool| {
        for cmd in cmds {
            assert!(git(cmd).as_ref().is_err_and(why), "{cmd}: {:?}", git(cmd));
        }
    };
    // A value attached in a cluster is checked like any other.
    refused(
        &[
            "git commit -qF../outside/secret",
            "git commit -qF/etc/hosts",
            "git commit -qt../tmpl",
            "git diff -RO../order",
        ],
        |e| matches!(e, GitRefusal::Outside(_)),
    );
    // Files git reads or writes that Forge can't check.
    refused(
        &[
            "git apply --unsafe-paths p.diff",
            "git apply --unsafe p.diff",
            "git hash-object -w --stdin-paths",
            "git hash-object -w --stdin-p",
            "git init --template=tmpl sub",
            "git init --temp=tmpl sub",
            "git clone --template=tmpl . sub",
            "git gc --expire-to=old",
            "git maintenance register",
            "git maintenance start",
            "git maintenance unregister",
            "git maintenance stop",
            // An abbreviation that could mean a refused option.
            "git log --out=x",
        ],
        |e| matches!(e, GitRefusal::OtherFiles(_)),
    );
    // `refs/forge/` by pattern or mirror.
    refused(
        &[
            "git push --prune . refs/heads/*:refs/*",
            "git push -f . refs/heads/*:refs/*",
            "git push origin refs/*:refs/*",
            "git push origin refs/*",
            "git push origin +refs/heads/*:refs/*",
            "git push --mirror origin",
            "git push --mirr origin",
            "git push --mirror .",
            "git remote add --mirr=fetch backup sub.git",
        ],
        |e| matches!(e, GitRefusal::ForgeRefs(_)),
    );
    refused(
        &[
            "git push . HEAD:main",
            "git push ./ main",
            "git push --repo=. main",
        ],
        |e| matches!(e, GitRefusal::PushToItself),
    );
    // Ignored files a snapshot can't save.
    refused(
        &[
            "git clean -f -e !.env",
            "git clean -f --exclude=!.env",
            "git clean -f --excl=x",
            "git clean -fe!.env",
        ],
        |e| matches!(e, GitRefusal::Unrecoverable(_)),
    );
    // A browser or an info reader.
    refused(&["git help -w commit", "git help --web commit"], |e| {
        matches!(e, GitRefusal::RunsPrograms(_))
    });
}

#[test]
fn every_option_the_table_refuses_is_refused_in_every_form() {
    for sub in options::SUBCOMMANDS {
        for spec in sub.options.split_whitespace().filter_map(args::Spec::parse) {
            let args::Kind::Refused(why) = spec.kind else {
                continue;
            };
            let short = spec.short.map(|s| format!("-{s}"));
            let long = (!spec.long.is_empty()).then(|| format!("--{}", spec.long));
            let forms = short
                .iter()
                .flat_map(|s| {
                    [
                        s.clone(),
                        format!("{s}x"),
                        format!("{s} x"),
                        format!("-q{}", &s[1..]),
                    ]
                })
                .chain(
                    long.iter()
                        .flat_map(|l| [l.clone(), format!("{l}=x"), format!("{l} x")]),
                );
            for form in forms {
                let cmd = format!("git {} {form}", sub.name);
                let refused = git(&cmd);
                let right = match (why, &refused) {
                    (args::Refused::OtherFiles, Err(GitRefusal::OtherFiles(_)))
                    | (args::Refused::RunsPrograms, Err(GitRefusal::RunsPrograms(_)))
                    | (args::Refused::Config, Err(GitRefusal::Config))
                    | (args::Refused::ForgeRefs, Err(GitRefusal::ForgeRefs(_)))
                    | (args::Refused::Unrecoverable, Err(GitRefusal::Unrecoverable(_))) => true,
                    // `-q` doesn't mean quiet everywhere.
                    _ => form.starts_with("-q") && refused.is_err(),
                };
                assert!(right, "{cmd}: {refused:?}");
            }
        }
    }
}

#[test]
fn an_option_forge_doesnt_know_is_named() {
    let unknown = |cmd: &str| git(cmd).expect(cmd).unknown;
    for (cmd, option) in [
        ("git commit --frobnicate", "--frobnicate"),
        ("git status --no-such-thing", "--no-such-thing"),
        ("git commit -qQ", "-qQ"),
        // Could mean `--all`, `--amend` or `--author`.
        ("git commit --a", "--a"),
        // A value git refuses for an option that takes none.
        ("git commit --amend=x", "--amend=x"),
    ] {
        assert_eq!(unknown(cmd).as_deref(), Some(option), "{cmd}");
    }
    for cmd in [
        "git commit -am fix",
        "git commit --amend --no-edit",
        "git commit --no-verify -m x",
        "git log --oneline -3",
        "git log -n 3 --format=%h",
        "git push -u origin main",
        "git status -sb",
        "git diff --stat HEAD~1",
        "git tag -l -n3",
        "git checkout -b topic",
        "git stash push -m wip",
    ] {
        assert_eq!(unknown(cmd), None, "{cmd}");
    }
}

#[test]
fn names_the_files_git_opens_itself() {
    let files = |cmd: &str| git(cmd).expect(cmd).files;
    for (cmd, named) in [
        ("git commit -F msg.txt", &["msg.txt"][..]),
        ("git commit -qFmsg.txt", &["msg.txt"]),
        ("git commit --file=msg.txt", &["msg.txt"]),
        ("git commit -t tmpl.txt", &["tmpl.txt"]),
        ("git add --pathspec-from-file=list", &["list"]),
        ("git hash-object -w link/secret", &["link/secret"]),
        ("git apply p.diff q.diff", &["p.diff", "q.diff"]),
        ("git am series.mbox", &["series.mbox"]),
        ("git init sub", &["sub"]),
        ("git clone https://example.com/x.git copy", &["copy"]),
        ("git clone sub.git copy", &["sub.git", "copy"]),
        ("git worktree add wt main", &["wt", "main"]),
        ("git grep -f patterns main", &["patterns"]),
        // A repository can be a folder, and one name is any other.
        ("git fetch link main", &["link", "main"]),
        ("git fetch https://example.com/x.git main", &["main"]),
        ("git push origin main", &["origin", "main"]),
        ("git push host:repo.git main", &["main"]),
        ("git remote add mine sub.git", &["mine", "sub.git"]),
        // Stdin, and words git resolves in the repository.
        ("git commit -F -", &[]),
        ("git commit -m msg.txt", &[]),
        ("git add src/a.rs", &[]),
        ("git worktree list", &[]),
    ] {
        assert_eq!(files(cmd), named, "{cmd}");
    }
}

#[test]
fn abbreviated_options_count_for_the_safety_net() {
    for (cmd, kind) in [
        ("git reset --har", Destructive::ResetHard),
        ("git reset --ha HEAD~1", Destructive::ResetHard),
        ("git switch --discard main", Destructive::DiscardChanges),
        ("git clean --forc", Destructive::Clean),
        (
            "git restore --staged --work src/a.rs",
            Destructive::DiscardChanges,
        ),
        ("git push --forc origin main", Destructive::ForcePush),
        ("git push --force-with origin main", Destructive::ForcePush),
        ("git branch --del --forc topic", Destructive::DeleteBranch),
        // An option Forge doesn't know may be the one that loses work.
        ("git reset --frobnicate", Destructive::ResetHard),
        ("git switch --frobnicate main", Destructive::DiscardChanges),
    ] {
        assert_eq!(destroys(cmd), Some(kind), "{cmd}");
    }
    assert_eq!(destroys("git reset --soft HEAD~1"), None);
    assert_eq!(destroys("git restore --staged src/a.rs"), None);
}

/// Everyday git, as bots and people type it: none of it asks for want of
/// knowing an option.
const EVERYDAY: &[&str] = &[
    "git status",
    "git status -s",
    "git status -sb",
    "git status --short --branch",
    "git status --porcelain",
    "git status --porcelain=v1 -z",
    "git log",
    "git log --oneline",
    "git log --oneline -10",
    "git log -n 5",
    "git log --graph --oneline --all --decorate",
    "git log -p -1",
    "git log --stat",
    "git log --author=dev --since=2.weeks",
    "git log --format=%H%x09%s",
    "git log --pretty=format:%h",
    "git log -S needle",
    "git log -G regex",
    "git log --follow -- src/a.rs",
    "git log main..HEAD",
    "git log --name-only --no-merges",
    "git log --name-status",
    "git log -1 --format=%cd --date=iso",
    "git log --oneline -3 -- api/src/orders/",
    "git diff",
    "git diff --cached",
    "git diff --staged",
    "git diff --stat",
    "git diff --name-only",
    "git diff HEAD~1",
    "git diff main...HEAD",
    "git diff -U0",
    "git diff --word-diff",
    "git diff --color=never",
    "git diff --check",
    "git diff --merge-base main",
    "git diff -- src/",
    "git diff --numstat",
    "git diff --name-status HEAD",
    "git show",
    "git show HEAD",
    "git show --stat HEAD",
    "git show HEAD:src/a.rs",
    "git show --name-only HEAD~2",
    "git show -s --format=%B",
    "git add .",
    "git add -A",
    "git add -u",
    "git add --all",
    "git add src/a.rs",
    "git commit -m fix",
    "git commit -am fix",
    "git commit -qam change",
    "git commit --amend --no-edit",
    "git commit --amend -m fix",
    "git commit -m title -m body",
    "git commit --allow-empty -m empty",
    "git commit --fixup HEAD",
    "git commit -s -m signed",
    "git checkout main",
    "git checkout -b topic",
    "git checkout -B topic",
    "git checkout -- src/a.rs",
    "git checkout HEAD~1 -- src/a.rs",
    "git switch main",
    "git switch -c topic",
    "git switch -",
    "git restore src/a.rs",
    "git restore --staged src/a.rs",
    "git restore --source=HEAD~1 src/a.rs",
    "git reset",
    "git reset HEAD src/a.rs",
    "git reset --soft HEAD~1",
    "git reset --hard HEAD",
    "git reset --mixed",
    "git rm src/a.rs",
    "git rm --cached src/a.rs",
    "git rm -r dir",
    "git mv a.rs b.rs",
    "git merge topic",
    "git merge --no-ff topic",
    "git merge --abort",
    "git merge --squash topic",
    "git merge -m merge topic",
    "git rebase main",
    "git rebase --continue",
    "git rebase --abort",
    "git rebase --onto main a b",
    "git cherry-pick abc123",
    "git cherry-pick --continue",
    "git cherry-pick -x abc123",
    "git cherry-pick --no-commit abc123",
    "git revert abc123",
    "git revert --no-edit abc123",
    "git stash",
    "git stash -u",
    "git stash push -m wip",
    "git stash list",
    "git stash pop",
    "git stash apply",
    "git stash show -p",
    "git stash drop stash@{1}",
    "git branch",
    "git branch -a",
    "git branch -vv",
    "git branch -d topic",
    "git branch -D topic",
    "git branch -m old new",
    "git branch --show-current",
    "git branch --merged",
    "git tag",
    "git tag v1",
    "git tag -a v1 -m release",
    "git tag -l",
    "git tag -d v1",
    "git fetch",
    "git fetch origin",
    "git fetch --all",
    "git fetch --prune",
    "git fetch origin main",
    "git fetch --tags",
    "git pull",
    "git pull --rebase",
    "git pull --ff-only",
    "git pull origin main",
    "git push",
    "git push origin main",
    "git push -u origin topic",
    "git push --force-with-lease",
    "git push --tags",
    "git push origin --delete topic",
    "git push -f -o ci.skip origin main",
    "git blame src/a.rs",
    "git blame -L 10,20 src/a.rs",
    "git grep needle",
    "git grep -n needle",
    "git grep -i needle -- src/",
    "git ls-files",
    "git ls-files --others --exclude-standard",
    "git ls-files -m",
    "git rev-parse HEAD",
    "git rev-parse --abbrev-ref HEAD",
    "git rev-parse --show-toplevel",
    "git rev-parse --short HEAD",
    "git worktree list",
    "git worktree add wt -b topic",
    "git remote -v",
    "git remote add origin https://example.com/x.git",
    "git remote show origin",
    "git clean -fd",
    "git clean -n",
    "git describe --tags",
    "git describe --always --dirty",
    "git shortlog -sn",
    "git apply p.diff",
    "git apply --check p.diff",
    "git apply --3way p.diff",
    "git am p.mbox",
    "git format-patch -1 HEAD",
    "git bisect start",
    "git bisect good",
    "git bisect bad",
    "git bisect reset",
    "git init",
    "git init -b main",
    "git clone https://example.com/x.git",
    "git clone --depth 1 https://example.com/x.git",
    "git cat-file -p HEAD",
    "git cat-file -t abc123",
    "git reflog",
    "git reflog show main",
    "git merge-base main HEAD",
    "git rev-list --count HEAD",
    "git submodule update --init --recursive",
    "git sparse-checkout list",
    "git count-objects -v",
    "git check-ignore -v src/a.rs",
    "git notes list",
    "git version",
];

#[test]
fn everyday_git_is_known() {
    let asked: Vec<String> = EVERYDAY
        .iter()
        .filter_map(|cmd| match git(cmd) {
            Err(e) => Some(format!("{cmd}: {e}")),
            Ok(read) => read.unknown.map(|o| format!("{cmd}: {o}")),
        })
        .collect();
    assert!(asked.is_empty(), "{asked:#?}");
}

#[test]
fn a_refused_option_never_hides_behind_a_value() {
    // If the table is wrong that the option before takes the next word,
    // the refused one is still seen.
    for cmd in [
        "git log --expand-tabs --output=x.txt",
        "git diff -U --output=x.txt",
        "git commit -m --pathspec-from-file=/etc/x",
        "git rebase -s --exec=make main",
    ] {
        assert!(git(cmd).is_err(), "{cmd}: {:?}", git(cmd));
    }
    assert_eq!(
        destroys("git reset -q --pathspec-from-file - --hard"),
        Some(Destructive::ResetHard)
    );
}
