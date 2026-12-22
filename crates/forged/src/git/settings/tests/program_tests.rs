//! That no key of a config has git start a program the command didn't
//! name, and that what people set those keys for works as before.

use super::{Repo, gits, run_git};
use std::path::Path;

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
