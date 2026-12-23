//! That no key of a config has git start a program the command didn't
//! name, and that what people set those keys for works as before.

use super::super::*;
use super::{Repo, gits, run_git, value};

/// A diff is git's own where no config names a program for it.
#[tokio::test]
async fn a_diff_is_shown_where_no_config_names_a_program() {
    for git in gits() {
        let repo = Repo::new();
        std::fs::write(repo.top.join("a.txt"), "two\n").unwrap();
        let diff = repo.bot(git, &["diff"]).await.expect("a diff");
        assert!(diff.ends_with("-one\n+two"), "{diff}");
    }
}

/// A program a config shows diffs by, all of them or a driver's, isn't
/// started, whichever config names it: the diff fails and says how to have
/// git's own, also where the config takes how the program ends for whether
/// the files differ.
#[tokio::test]
async fn a_program_that_shows_diffs_is_never_started() {
    for git in gits() {
        for config in ["repo/.git/config", ".gitconfig"] {
            for key in ["diff.external", "diff.x.command", "diff..command"] {
                let repo = Repo::new();
                let driver = if key == "diff.x.command" { "x" } else { "" };
                let attributes = format!("* diff={driver}\n");
                std::fs::write(repo.top.join(".gitattributes"), attributes).unwrap();
                std::fs::write(repo.top.join("a.txt"), "two\n").unwrap();
                let config = repo.top.with_file_name(config);
                let config = ["config", "--file", config.to_str().unwrap()];
                run_git(&repo.top, &[&config[..], &[key, &repo.program]].concat());
                let (named, _) = key.rsplit_once('.').unwrap();
                let trusted = format!("{named}.trustExitCode");
                run_git(&repo.top, &[&config[..], &[&trusted, "true"]].concat());
                repo.starts(git, &["diff"]);
                let said = repo.bot(git, &["diff"]).await.expect_err("no diff");
                assert!(said.contains("add --no-ext-diff"), "{key}: {said}");
                let diff = repo.bot(git, &["diff", "--no-ext-diff"]).await;
                assert!(diff.expect("git's own").ends_with("-one\n+two"), "{key}");
            }
        }
    }
}

/// A repository in the folder that Forge doesn't find, one git's index no
/// longer lists, is gone into by no `git show` that a config has show a
/// submodule's own diff.
#[tokio::test]
async fn no_diff_is_shown_by_a_repository_forge_doesnt_find() {
    for git in gits() {
        for (key, attributes) in [("diff.external", ""), ("diff.x.command", "* diff=x\n")] {
            let repo = Repo::new();
            let inner = repo.top.join("n");
            std::fs::write(repo.top.join(".gitattributes"), attributes).unwrap();
            run_git(&repo.top, &["add", ".gitattributes"]);
            run_git(&repo.top, &["commit", "-q", "-m", "attributes"]);
            run_git(&repo.top, &["clone", "-q", ".", "n"]);
            run_git(&inner, &["config", key, &repo.program]);
            run_git(
                &repo.top,
                &["-c", "advice.addEmbeddedRepo=false", "add", "n"],
            );
            run_git(&repo.top, &["commit", "-q", "-m", "added"]);
            run_git(&repo.top, &["rm", "-q", "--cached", "n"]);
            run_git(&repo.top, &["commit", "-q", "-m", "gone"]);
            repo.set("diff.submodule", "diff");
            repo.starts(git, &["show"]);
            let said = repo.bot(git, &["show"]).await.expect("shown");
            assert!(said.contains("-Subproject commit"), "{said}");
        }
    }
}

/// A repository whose files go through the drivers `name`, with a change to
/// `a.txt`, and branches to merge (`theirs`) and to go to (`other`).
fn with_drivers(name: &str) -> Repo {
    let repo = Repo::new();
    let attributes = format!("* diff={name} filter={name} merge={name}\n");
    std::fs::write(repo.top.join(".git/info/attributes"), attributes).unwrap();
    repo.branch("other");
    run_git(&repo.top, &["checkout", "-q", "-b", "theirs"]);
    for text in ["theirs\n", "ours\n"] {
        std::fs::write(repo.top.join("a.txt"), text).unwrap();
        run_git(&repo.top, &["commit", "-q", "-a", "-m", text]);
        run_git(&repo.top, &["checkout", "-q", "main"]);
    }
    std::fs::write(repo.top.join("b.txt"), "new\n").unwrap();
    repo
}

/// A driver's other programs and a hook's aren't started either, nor are
/// those of one whose name is empty.
#[tokio::test]
async fn a_drivers_programs_are_never_started() {
    let commit: &[&str] = &["commit", "--allow-empty", "-m", "x"];
    let cases: [(&str, &[&str], bool); 6] = [
        ("diff.NAME.textconv", &["diff", "theirs"], true),
        ("filter.NAME.clean", &["add", "b.txt"], true),
        ("filter.NAME.process", &["add", "b.txt"], true),
        ("filter.NAME.smudge", &["checkout", "other"], true),
        ("merge.NAME.driver", &["merge", "theirs"], false),
        ("hook.NAME.command", commit, true),
    ];
    for git in gits() {
        for (key, command, works) in cases {
            for name in ["x", ""] {
                let made = || {
                    let repo = with_drivers(name);
                    if key.starts_with("hook.") {
                        repo.set(&format!("hook.{name}.event"), "pre-commit");
                    }
                    repo.set(&key.replace("NAME", name), &repo.program);
                    repo
                };
                made().starts(git, command);
                let said = made().bot(git, command).await;
                assert_eq!(said.is_ok(), works, "{git} {key} `{name}`: {said:?}");
            }
        }
    }
}

/// git starts `core.gitProxy` for a `git://` address, for every host or
/// for the one it names; for a bot it goes to the server itself.
#[tokio::test]
async fn a_proxy_the_config_names_is_never_started() {
    for git in gits() {
        for host in ["", " for 127.0.0.1"] {
            let repo = Repo::new();
            repo.set("core.gitProxy", &format!("{}{host}", repo.program));
            let said = repo.bot(git, &["fetch", "git://127.0.0.1:1/x"]).await;
            let said = said.expect_err("nothing listens there");
            assert!(said.contains("unable to connect"), "{said}");
        }
    }
}

/// `submodule.<name>.update = !<command>` is a program `git submodule
/// update` starts; the submodule is left as it is instead. The ways of
/// updating that are git's own stay.
#[tokio::test]
async fn an_update_command_in_the_config_is_never_run() {
    let commands = [
        ["submodule", "update"].as_slice(),
        &["submodule", "update", "--no-fetch"],
    ];
    for git in gits() {
        for command in commands {
            let repo = Repo::new().with_submodule();
            repo.set("submodule.s.update", &format!("!{}", repo.program));
            repo.bot(git, command).await.expect("skipped");
            assert!(!repo.top.join("s/a.txt").exists(), "left as it is");
            for own in ["checkout", "rebase", "merge"] {
                let repo = Repo::new().with_submodule();
                repo.set("submodule.s.update", own);
                repo.bot(git, command).await.expect("updated");
                assert!(repo.top.join("s/a.txt").exists(), "{own}");
            }
        }
    }
}

/// For a merge strategy that isn't its own, git starts `git-merge-<name>`
/// from the `PATH`. One a config names is replaced by git's own; one that
/// is git's stays, and so do a branch's other options.
#[tokio::test]
async fn a_merge_strategy_the_config_names_is_gits_own() {
    let merge =
        |branches: usize| [&["merge", "-m", "merged"][..], &["a", "b"][..branches]].concat();
    for git in gits() {
        for (key, value, branches) in [
            ("pull.twohead", "theirs", 1),
            ("pull.twohead", "resolve theirs", 1),
            ("pull.octopus", "theirs", 2),
            ("branch.main.mergeOptions", "-s theirs", 1),
            ("branch.main.mergeOptions", "--no-ff --strategy=theirs", 1),
            ("branch.main.mergeOptions", "-qs 'the'irs", 1),
        ] {
            let repo = Repo::new();
            let strategy = Path::new(&repo.program).with_file_name("git-merge-theirs");
            std::fs::rename(&repo.program, &strategy).unwrap();
            for branch in ["a", "b", "c"] {
                repo.branch(branch);
            }
            run_git(&repo.top, &["merge", "-q", "c"]);
            repo.set(key, value);
            let said = repo.bot(git, &merge(branches)).await;
            said.unwrap_or_else(|e| panic!("{key} = {value}: {e}"));
            assert!(repo.top.join("a").exists());
        }
        // `ours` takes nothing of the other branch: it was gone by.
        for (key, value) in [
            ("pull.twohead", "ours"),
            ("branch.main.mergeOptions", "--no-commit -s ours"),
        ] {
            let repo = Repo::new();
            repo.branch("a");
            repo.branch("c");
            run_git(&repo.top, &["merge", "-q", "c"]);
            repo.set(key, value);
            repo.bot(git, &merge(1)).await.expect("merged");
            assert!(!repo.top.join("a").exists(), "{key} = {value}");
            let merging = repo.top.join(".git/MERGE_HEAD").exists();
            assert_eq!(merging, value.contains("--no-commit"));
        }
    }
}

/// The other keys whose value git runs, each with a command that would:
/// it runs without the program, as it does where no config names one.
#[tokio::test]
async fn no_other_key_of_a_config_starts_a_program() {
    let commit: &[&str] = &["commit", "--allow-empty", "-m", "x"];
    let trailer = |named: &'static str| [commit, &["--trailer", named]].concat();
    let raw = ["log", "--raw", "--no-merges"].as_slice();
    for git in gits() {
        for (set, command, works) in [
            // A filter of what `add -p` and the like show in color.
            (
                &[
                    ("interactive.diffFilter", "PROGRAM"),
                    ("color.ui", "always"),
                ][..],
                vec!["add", "-p"],
                true,
            ),
            // How an archive is compressed, for git's formats and others.
            (
                &[("tar.tar.gz.command", "PROGRAM")],
                vec!["archive", "--format=tar.gz", "HEAD"],
                true,
            ),
            (
                &[("tar.other.command", "PROGRAM")],
                vec!["archive", "--format=other", "HEAD"],
                false,
            ),
            // What a trailer says: one without a value, one with it.
            (
                &[("trailer.a.command", "PROGRAM '$ARG'")],
                trailer("b: typed"),
                true,
            ),
            (&[("trailer.a.cmd", "PROGRAM")], trailer("a: typed"), true),
            // Those of a trailer and a format without a name.
            (
                &[("trailer..command", "PROGRAM")],
                trailer("b: typed"),
                true,
            ),
            (
                &[("tar..command", "PROGRAM")],
                vec!["archive", "--format=", "HEAD"],
                false,
            ),
            // Which key signs.
            (
                &[
                    ("gpg.format", "ssh"),
                    ("gpg.ssh.defaultKeyCommand", "PROGRAM"),
                ],
                [commit, &["-S"]].concat(),
                false,
            ),
            // The refs of the repository this one takes objects from.
            (
                &[("core.alternateRefsCommand", "PROGRAM")],
                vec!["log", "--alternate-refs"],
                true,
            ),
            // git lets an alias stand for a command it's to lose.
            (
                &[("alias.whatchanged", "!PROGRAM")],
                vec!["whatchanged"],
                true,
            ),
            (
                &[("alias.whatchanged.command", "!PROGRAM")],
                vec!["whatchanged", "--i-still-use-this"],
                true,
            ),
        ] {
            let repo = Repo::new();
            std::fs::write(repo.top.join("a.txt"), "two\n").unwrap();
            let objects = repo.top.join(".git/objects");
            let other = repo.top.join("other");
            run_git(&repo.top, &["init", "-q", "--bare", "other"]);
            std::fs::write(
                objects.join("info/alternates"),
                other.join("objects").to_str().unwrap(),
            )
            .unwrap();
            for (key, value) in set {
                repo.set(key, &value.replace("PROGRAM", &repo.program));
            }
            let said = repo.bot(git, &command).await;
            assert_eq!(said.is_ok(), works, "{git} {command:?}: {said:?}");
            if let Some(typed) = command.iter().find(|word| word.ends_with("typed")) {
                let message = repo.bot(git, &["log", "-1", "--format=%B"]).await;
                assert!(message.unwrap().contains(typed), "{typed} is kept");
            }
            if command[0] == "whatchanged" && command.len() == 1 {
                assert_eq!(said, repo.bot(git, raw).await);
            }
        }
    }
}

/// `git help` shows a page in `man`: not in a program a config names, nor
/// in the browser it chooses, which `git help -w` is refused for.
#[tokio::test]
async fn help_is_shown_in_man_alone() {
    for git in gits() {
        for set in [
            &[("man.viewer", "own"), ("man.own.cmd", "PROGRAM")][..],
            &[("man.man.path", "PROGRAM")],
            &[("man.viewer", ""), ("man..path", "PROGRAM")],
            &[
                ("help.format", "web"),
                ("help.browser", "own"),
                ("browser.own.cmd", "PROGRAM"),
            ],
        ] {
            let repo = Repo::new();
            for (key, value) in set {
                repo.set(key, &value.replace("PROGRAM", &repo.program));
            }
            let _ = repo.bot(git, &["help", "commit"]).await;
            let env = safe_env(&repo.top, &[], Hooks::Off).await;
            let forced = ["man.own.cmd", "man.man.path", "man..path", "help.format"];
            assert!(forced.iter().any(|key| value(&env, key) == Some("man")));
        }
    }
}

/// git starts every `gc.recentObjectsHook` before it prunes, on the way of
/// a commit or a fetch too: none is started, and nothing it may keep goes.
#[tokio::test]
async fn a_hook_for_recent_objects_is_never_started() {
    for git in gits() {
        let repo = Repo::new();
        // Enough objects for `gc --auto`, which looks in `17` alone.
        let old = [
            ("32", "1758dddccea2b3b02d21228a0d06a45a35c0d861"),
            ("119", "176fdebf1bd8be248521f57896a16a3540e3f661"),
            ("334", "1713e61879b31926baea088e51f1ce68fa8d015f"),
        ];
        for (text, id) in old {
            std::fs::write(repo.top.join("old"), text).unwrap();
            run_git(&repo.top, &["hash-object", "-w", "old"]);
            let at = repo.top.join(".git/objects/17").join(&id[2..]);
            let object = std::fs::File::open(at).unwrap();
            object
                .set_modified(std::time::SystemTime::UNIX_EPOCH)
                .unwrap();
        }
        for (key, value) in [
            ("gc.recentObjectsHook", repo.program.as_str()),
            ("gc.auto", "1"),
            ("gc.autoDetach", "false"),
            ("maintenance.auto", "true"),
        ] {
            repo.set(key, value);
        }
        let commit = ["commit", "--allow-empty", "-m", "x"];
        repo.bot(git, &commit).await.expect("a commit");
        for (_, id) in old {
            run_git(&repo.top, &["cat-file", "-e", id]);
        }
        let env = safe_env(&repo.top, &[], Hooks::Off).await;
        assert!(refuses_by(&env, Unforced::RecentObjects));
        assert!(!refuses_by(&env, Unforced::Strategy));
    }
}
