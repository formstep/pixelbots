use super::*;
use crate::git::safe_env;
use forge_core::permissions::Hooks;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// Your repository, on `main`, and a card's branch `card` beside it.
struct Repo {
    _home: tempfile::TempDir,
    at: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let home = tempfile::tempdir().expect("a folder");
        let at = home.path().canonicalize().expect("its path").join("shop");
        std::fs::create_dir(&at).expect("a repository");
        let repo = Self { _home: home, at };
        repo.write("a.txt", "one\n");
        repo.write("b.txt", "one\n");
        repo.write(".gitignore", "*.log\n");
        repo.git(&["init", "-q", "-b", "main"]);
        repo.commit("one");
        repo
    }

    /// With `files` changed on the card's branch, and `main` checked out.
    fn with_card(files: &[(&str, &str)]) -> Self {
        let repo = Self::new();
        repo.git(&["checkout", "-q", "-b", "card"]);
        for (path, text) in files {
            repo.write(path, text);
        }
        repo.git(&["add", "-A", "-f"]);
        repo.git(&["commit", "-q", "-m", "the card's"]);
        repo.git(&["checkout", "-q", "main"]);
        repo
    }

    fn write(&self, path: &str, text: &str) {
        forge_testkit::write(&self.at, path, text);
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.at.join(path)).unwrap_or_default()
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn git(&self, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(&self.at)
            .output()
            .expect("git");
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn sha(&self, name: &str) -> String {
        self.git(&["rev-parse", name])
    }

    async fn env(&self) -> Vec<(String, String)> {
        let base = [("PATH".to_string(), "/usr/bin:/bin".to_string())];
        safe_env(&self.at, &base, Hooks::Off).await
    }

    /// The commit that merges the card into `main` as it is.
    async fn merge(&self) -> (String, String) {
        let (env, main, card) = (self.env().await, self.sha("main"), self.sha("card"));
        let tree = match merged(&self.at, &env, &main, &card).await.expect("merged") {
            Merged::Fits { tree } => tree,
            other @ Merged::Conflicts(_) => panic!("{other:?}"),
        };
        let both = (main.as_str(), card.as_str());
        let sha = write(&self.at, &env, &tree, both, "Export").await;
        (main, sha.expect("written"))
    }

    async fn bring(&self, from: &str, to: &str) -> Result<(), NotIn> {
        let step = Move {
            branch: "main",
            from,
            to,
        };
        bring_in(&self.at, &self.env().await, Some(&self.at), step).await
    }
}

#[tokio::test]
async fn a_merge_changes_no_file_and_no_branch_until_its_brought_in() {
    let repo = Repo::with_card(&[("a.txt", "the card's\n"), ("new/c.txt", "new\n")]);
    repo.write("b.txt", "main's\n");
    repo.commit("main's");
    let (main, merge) = repo.merge().await;
    assert_eq!(repo.sha("main"), main);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(repo.read("a.txt"), "one\n");

    repo.bring(&main, &merge).await.expect("in");
    assert_eq!(repo.sha("main"), merge);
    assert_eq!(repo.git(&["status", "--porcelain"]), "", "its files too");
    assert_eq!(repo.read("a.txt"), "the card's\n");
    assert_eq!(repo.read("new/c.txt"), "new\n");
    let parents = repo.git(&["log", "-1", "--format=%P %s", "main"]);
    assert_eq!(parents, format!("{main} {} Export", repo.sha("card")));
}

#[tokio::test]
async fn a_branch_that_moved_or_is_gone_isnt_moved() {
    let repo = Repo::with_card(&[("a.txt", "the card's\n")]);
    let (main, merge) = repo.merge().await;
    repo.write("b.txt", "main's\n");
    repo.commit("main's");
    let now = repo.sha("main");
    repo.write("a.txt", "main's\n");
    repo.commit("main's, where the card's is");
    assert_eq!(repo.bring(&main, &merge).await, Err(NotIn::Moved));
    repo.git(&["reset", "-q", "--hard", &now]);
    // Nor one you took back: what's gone from it stays gone.
    let (from, onto_newer) = repo.merge().await;
    repo.git(&["reset", "-q", "--hard", &main]);
    assert_eq!(repo.bring(&from, &onto_newer).await, Err(NotIn::Moved));
    assert_eq!((repo.sha("main"), from), (main.clone(), now));
    repo.git(&["checkout", "-q", "card"]);
    repo.git(&["branch", "-q", "-D", "main"]);
    assert_eq!(repo.bring(&main, &merge).await, Err(NotIn::Gone));
}

/// Your branch, or a file of yours, changes in the moment between the look
/// and the move: `git` here is one that does it just before.
#[tokio::test]
async fn what_changes_in_the_last_moment_is_kept() {
    let racing = async |repo: &Repo, before: &str, does: &str, (from, to): (&str, &str)| {
        // Forge starts no `git` out of a temporary folder.
        let built = std::env::current_exe().expect("this test");
        let bin = tempfile::tempdir_in(built.parent().expect("its folder")).expect("a folder");
        let bin = bin.path();
        let git = bin.join("git");
        let once = bin.join("done");
        let script = format!(
            "#!/bin/sh\ncase \" $* \" in *\"{before}\"*)\n\
             [ -e {once} ] || {{ : > {once}; {does}; }};; esac\nexec /usr/bin/git \"$@\"\n",
            once = once.display()
        );
        std::fs::write(&git, script).expect("a git");
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).expect("runs");
        let mut env = repo.env().await;
        env.retain(|(key, _)| key != "PATH");
        env.push(("PATH".into(), format!("{}:/usr/bin:/bin", bin.display())));
        let step = Move {
            branch: "main",
            from,
            to,
        };
        let came = bring_in(&repo.at, &env, Some(&repo.at), step).await;
        assert!(once.exists(), "nothing changed in between");
        came
    };

    let repo = Repo::with_card(&[("a.txt", "the card's\n")]);
    let (main, merge) = repo.merge().await;
    repo.git(&["commit", "-q", "--allow-empty", "-m", "yours"]);
    let yours = repo.sha("main");
    repo.git(&["reset", "-q", "--hard", &main]);
    let moves = format!("/usr/bin/git update-ref refs/heads/main {yours}");
    let came = racing(&repo, " update-ref ", &moves, (&main, &merge)).await;
    assert_eq!(came, Err(NotIn::Moved));
    assert_eq!(
        (repo.sha("main"), repo.read("a.txt")),
        (yours, "one\n".into())
    );

    let repo = Repo::with_card(&[("a.txt", "the card's\n")]);
    let (main, merge) = repo.merge().await;
    let writes = format!("echo mine > {}", repo.at.join("a.txt").display());
    let came = racing(&repo, " read-tree -m ", &writes, (&main, &merge)).await;
    assert!(matches!(came, Err(NotIn::Refused(_))), "{came:?}");
    assert_eq!(
        (repo.sha("main"), repo.read("a.txt")),
        (main, "mine\n".into())
    );
}

/// Changed, staged, new, and one Git ignores: each is yours, and each has to
/// be where the card's work goes.
#[tokio::test]
async fn nothing_of_yours_is_written_over() {
    let card = [
        ("a.txt", "the card's\n"),
        ("new.txt", "the card's\n"),
        ("notes.log", "the card's\n"),
        ("dir/x.txt", "the card's\n"),
        ("flat", "the card's\n"),
    ];
    for (yours, path, stage) in [
        ("a.txt", "a.txt", false),
        ("a.txt", "a.txt", true),
        ("new.txt", "new.txt", false),
        ("notes.log", "notes.log", false),
        ("dir", "dir", false),
        ("flat/x.txt", "flat/x.txt", false),
    ] {
        let repo = Repo::with_card(&card);
        let (main, merge) = repo.merge().await;
        repo.write(path, "mine\n");
        if stage {
            repo.git(&["add", path]);
        }
        let refused = repo.bring(&main, &merge).await.expect_err(path);
        let NotIn::InTheWay(files) = &refused else {
            panic!("{path}: {refused:?}");
        };
        assert!(
            files.iter().any(|f| f == yours || yours.starts_with(f)),
            "{path}: {files:?}"
        );
        assert_eq!((repo.sha("main"), repo.read(path)), (main, "mine\n".into()));
    }
    // One that isn't in the way stays, changed as it was.
    let repo = Repo::with_card(&card);
    let (main, merge) = repo.merge().await;
    repo.write("b.txt", "mine\n");
    repo.write("other.log", "mine\n");
    repo.bring(&main, &merge).await.expect("in");
    assert_eq!(repo.git(&["status", "--porcelain"]), "M b.txt");
    assert_eq!(repo.read("other.log"), "mine\n");
}

/// A forged stopped once the branch had moved finds the files where they
/// were, and brings them along.
#[tokio::test]
async fn files_left_behind_by_a_stop_are_brought_along() {
    let repo = Repo::with_card(&[("a.txt", "the card's\n")]);
    let (main, merge) = repo.merge().await;
    repo.git(&["update-ref", "refs/heads/main", &merge]);
    assert_eq!(repo.git(&["status", "--porcelain"]), "M  a.txt");
    for _ in 0..2 {
        repo.bring(&main, &merge).await.expect("in");
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
        assert_eq!(repo.read("a.txt"), "the card's\n");
    }
}

/// The git a killed forged had started goes on without it: until that ends,
/// the files are its to bring along, and nothing went wrong.
#[tokio::test]
async fn files_another_git_still_brings_along_are_waited_for() {
    let repo = Repo::with_card(&[("a.txt", "the card's\n")]);
    let (main, merge) = repo.merge().await;
    repo.git(&["update-ref", "refs/heads/main", &merge]);
    let lock = repo.at.join(".git/index.lock");
    std::fs::write(&lock, "").expect("a lock");
    let ends = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        std::fs::remove_file(&lock).expect("it ended");
    };
    let (came, ()) = tokio::join!(repo.bring(&main, &merge), ends);
    assert_eq!(came, Ok(()));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(repo.read("a.txt"), "the card's\n");
}

#[tokio::test]
async fn a_conflict_names_its_files_and_is_left_marked_the_other_way() {
    let repo = Repo::with_card(&[("a.txt", "the card's\n"), ("c.txt", "c\n")]);
    repo.write("a.txt", "main's\n");
    repo.commit("main's");
    let (env, main, card) = (repo.env().await, repo.sha("main"), repo.sha("card"));
    let found = merged(&repo.at, &env, &main, &card).await;
    assert_eq!(found, Ok(Merged::Conflicts(vec!["a.txt".into()])));

    repo.git(&["checkout", "-q", "card"]);
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]));
    begin(&repo.at, &env, &main).await.expect("begun");
    assert_eq!(repo.sha("card"), card, "nothing is committed");
    assert_eq!(under_way(&repo.at, &env).await, Some(main.clone()));
    let both = repo.read("a.txt");
    assert!(
        both.contains("the card's\n") && both.contains("main's\n"),
        "{both}"
    );
    let left = |why| {
        Ok(vec![Unsolved {
            path: "a.txt".into(),
            why,
        }])
    };
    assert_eq!(unsolved(&repo.at, &env).await, left(Unsure::Marked));
    // Saying it's solved doesn't take the marks out.
    repo.git(&["add", "-A"]);
    assert_eq!(unsolved(&repo.at, &env).await, left(Unsure::Marked));

    // Nor does what keeps Forge from seeing them: too much before them, or
    // a file it may not read.
    let most = usize::try_from(MOST_READ).expect("a length");
    repo.write("a.txt", &format!("{}\n{both}", "x".repeat(most)));
    assert_eq!(unsolved(&repo.at, &env).await, left(Unsure::TooLong));
    repo.write("a.txt", &both);
    let may = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(repo.at.join("a.txt"), mode).expect("its mode");
    };
    may(0o000);
    let denied = Unsure::Unreadable(std::io::ErrorKind::PermissionDenied);
    assert_eq!(unsolved(&repo.at, &env).await, left(denied));
    may(0o644);
    // As long as is looked through is still looked through whole.
    repo.write("a.txt", &"x".repeat(most));
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]));
    std::fs::remove_file(repo.at.join("a.txt")).expect("removed");
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]), "gone is solved");

    repo.write("a.txt", "both\n");
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]));
    let said = step::Said {
        bot: "developer",
        message: "Solved",
    };
    let work = step::commit(&repo.at, &env, "card", said, Some(&main)).await;
    let work = work.expect("written").expect("a commit");
    step::land(&repo.at, &env, &work).await.expect("landed");
    quit(&repo.at, &env).await.expect("forgotten");
    assert_eq!(under_way(&repo.at, &env).await, None);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    let parents = repo.git(&["log", "-1", "--format=%P", "card"]);
    assert_eq!(parents, format!("{card} {main}"));
}

/// Merging, writing the merge, moving the branch with the files and merging
/// the other way: a repository's programs run at none of them.
#[tokio::test]
async fn no_hook_filter_or_merge_driver_of_the_repository_runs() {
    let repo = Repo::with_card(&[("a.txt", "the card's\n"), ("d.txt", "the card's\n")]);
    repo.git(&["checkout", "-q", "-b", "other"]);
    repo.write("a.txt", "another's\n");
    repo.commit("another's");
    let other = repo.sha("other");
    repo.git(&["checkout", "-q", "main"]);
    let ran = repo.at.with_file_name("ran");
    let touch = format!("touch {}", ran.display());
    repo.write(".git/info/attributes", "*.txt filter=f\na.txt merge=m\n");
    for (key, value) in [
        ("filter.f.smudge", format!("{touch}; cat")),
        ("filter.f.clean", format!("{touch}; cat")),
        ("merge.m.driver", format!("{touch}; true")),
        ("core.fsmonitor", touch.clone()),
    ] {
        repo.git(&["config", key, &value]);
    }
    for hook in [
        "pre-merge-commit",
        "prepare-commit-msg",
        "post-merge",
        "post-checkout",
        "post-index-change",
        "reference-transaction",
    ] {
        let at = repo.at.join(".git/hooks").join(hook);
        std::fs::create_dir_all(at.parent().expect("a folder")).expect("hooks");
        std::fs::write(&at, format!("#!/bin/sh\n{touch}\n")).expect("a hook");
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).expect("runs");
    }
    let (main, merge) = repo.merge().await;
    repo.bring(&main, &merge).await.expect("in");
    assert_eq!(repo.read("a.txt"), "the card's\n");
    assert!(!ran.exists(), "something of the repository's ran");

    // Both sides changed the file the driver is for.
    let env = repo.env().await;
    let found = merged(&repo.at, &env, &merge, &other).await;
    assert_eq!(found, Ok(Merged::Conflicts(vec!["a.txt".into()])));
    begin(&repo.at, &env, &other).await.expect("begun");
    assert!(!ran.exists(), "something of the repository's ran");
}
