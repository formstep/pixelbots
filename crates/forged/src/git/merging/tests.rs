use super::*;
use crate::git::safe_env;
use forge_core::permissions::Hooks;
use std::os::unix::fs::PermissionsExt;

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
        let git = forge_testkit::git::Racing::new(before, does);
        let env = git.env(repo.env().await);
        let step = Move {
            branch: "main",
            from,
            to,
        };
        let came = bring_in(&repo.at, &env, Some(&repo.at), step).await;
        assert!(git.happened(), "nothing changed in between");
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

/// Your files can't come along, and Git won't move the branch back either.
/// The work is in only if the branch has it: you may have moved or deleted
/// the branch in that moment.
#[tokio::test]
async fn a_branch_that_cant_be_moved_back_has_the_work_only_if_its_there() {
    for (what, expected) in [
        ("it's locked", "stays"),
        ("you committed on the merge", "stays"),
        ("you reset it", "moved"),
        ("you moved it elsewhere", "moved"),
        ("you deleted it", "gone"),
    ] {
        let repo = Repo::with_card(&[("a.txt", "the card's\n")]);
        let (main, merge) = repo.merge().await;
        let tree = format!("{merge}^{{tree}}");
        let commit = |on: &str| repo.git(&["commit-tree", &tree, "-p", on, "-m", "yours"]);
        let to = |sha: &str| format!("/usr/bin/git update-ref refs/heads/main {sha}");
        let does = match what {
            "it's locked" => ": > .git/refs/heads/main.lock".into(),
            "you committed on the merge" => to(&commit(&merge)),
            "you reset it" => to(&main),
            "you moved it elsewhere" => to(&commit(&main)),
            _ => "/usr/bin/git update-ref -d refs/heads/main".into(),
        };
        let does = format!("echo mine > a.txt; {does}");
        let git = forge_testkit::git::Racing::new(" read-tree -m ", &does);
        let step = Move {
            branch: "main",
            from: &main,
            to: &merge,
        };
        let env = git.env(repo.env().await);
        let came = bring_in(&repo.at, &env, Some(&repo.at), step).await;
        assert!(git.happened(), "{what}: nothing changed in between");
        let came = match came.expect_err(what) {
            NotIn::Stays { on_it, .. } if on_it == repo.at => "stays",
            NotIn::Moved => "moved",
            NotIn::Gone => "gone",
            other => panic!("{what}: {other:?}"),
        };
        assert_eq!(came, expected, "{what}");
        assert_eq!(repo.read("a.txt"), "mine\n", "{what}");
    }
}

/// Git fails at the move, or as your files come along, and at all after it:
/// nothing says where the branch is, so it's neither in nor elsewhere.
#[tokio::test]
async fn a_branch_that_cant_be_read_any_more_is_neither_in_nor_moved() {
    for before in [" update-ref ", " read-tree -m "] {
        let repo = Repo::with_card(&[("a.txt", "the card's\n")]);
        let (main, merge) = repo.merge().await;
        let git = forge_testkit::git::Racing::new(before, "echo '[' >> .git/config");
        let step = Move {
            branch: "main",
            from: &main,
            to: &merge,
        };
        let env = git.env(repo.env().await);
        let came = bring_in(&repo.at, &env, Some(&repo.at), step).await;
        assert!(git.happened(), "{before}: Git didn't fail");
        assert!(matches!(came, Err(NotIn::Unread(_))), "{before}: {came:?}");
        assert_eq!(repo.read("a.txt"), "one\n", "{before}");
    }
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

/// The card's branch checked out, with `main` being merged into it: `card`
/// and `main` each change what both began with, `base`.
async fn merging_main(
    base: &[(&str, &str)],
    card: impl FnOnce(&Repo),
    main: impl FnOnce(&Repo),
) -> (Repo, Vec<(String, String)>) {
    let repo = Repo::new();
    for (path, text) in base {
        repo.write(path, text);
    }
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "both begin with it"]);
    repo.git(&["checkout", "-q", "-b", "card"]);
    card(&repo);
    repo.git(&["commit", "-q", "-m", "the card's"]);
    repo.git(&["checkout", "-q", "main"]);
    main(&repo);
    repo.git(&["commit", "-q", "-m", "main's"]);
    repo.git(&["checkout", "-q", "card"]);
    let env = repo.env().await;
    let with = repo.sha("main");
    begin(&repo.at, &env, &with).await.expect("begun");
    (repo, env)
}

fn undecided(path: &str, clash: Clash) -> Unsolved {
    let (path, why) = (path.into(), Unsure::Undecided(clash));
    Unsolved { path, why }
}

/// Nothing is marked in these, so a commit of them as they are would drop
/// what one side did: each needs somebody to add it, change it or delete
/// it.
#[tokio::test]
async fn a_file_with_nothing_marked_isnt_solved_until_its_decided() {
    // A side writes this text, or deletes the file.
    let makes = |path: &'static str, text: Option<&'static str>| {
        move |repo: &Repo| match text {
            Some(text) => {
                repo.write(path, text);
                repo.git(&["add", path]);
            }
            None => drop(repo.git(&["rm", "-q", path])),
        }
    };
    let base = [("logo.png", "\0one\n"), ("old.txt", "one\n")];
    let (card, main) = (Some("the card's\n"), Some("main's\n"));
    let binary = (Some("\0the card's\n"), Some("\0main's\n"));
    for (path, (card, main), clash, left) in [
        ("logo.png", binary, Clash::BothChanged, "\0the card's\n"),
        ("old.txt", (card, None), Clash::YoursDeleted, "the card's\n"),
        ("old.txt", (None, main), Clash::CardDeleted, "main's\n"),
    ] {
        let begun = async || merging_main(&base, makes(path, card), makes(path, main)).await;
        let (repo, env) = begun().await;
        assert_eq!(repo.read(path), left, "{clash:?}");
        let at = &repo.at;
        let open = Ok(vec![undecided(path, clash)]);
        assert_eq!(unsolved(at, &env).await, open);
        // Written again as it was, it's as undecided.
        repo.write(path, left);
        assert_eq!(unsolved(at, &env).await, open);
        repo.git(&["add", path]);
        assert_eq!(unsolved(at, &env).await, Ok(vec![]), "{clash:?}: added");

        let (repo, env) = begun().await;
        repo.write(path, "\0both\n");
        let now = unsolved(&repo.at, &env).await;
        assert_eq!(now, Ok(vec![]), "{clash:?}: changed");

        let (repo, env) = begun().await;
        std::fs::remove_file(repo.at.join(path)).expect("removed");
        let now = unsolved(&repo.at, &env).await;
        assert_eq!(now, Ok(vec![]), "{clash:?}: deleted");
    }
}

fn writes(text: &'static str) -> impl FnOnce(&Repo) {
    move |repo| {
        repo.write("a.txt", text);
        repo.git(&["add", "a.txt"]);
    }
}

#[tokio::test]
async fn a_retry_needs_the_original_merge_and_no_other_edits() {
    let (repo, env) = merging_main(&[], writes("card\n"), writes("main\n")).await;
    let open = [marked("a.txt")];
    repo.write("build.log", "ignored\n");
    assert_eq!(untouched(&repo.at, &env, &open).await, Ok(true));
    repo.write("b.txt", "mine\n");
    assert_eq!(untouched(&repo.at, &env, &open).await, Ok(false));
    repo.write("b.txt", "one\n");
    repo.git(&["update-ref", "-d", "AUTO_MERGE"]);
    let why = untouched(&repo.at, &env, &open).await.expect_err("no tree");
    assert!(why.contains("AUTO_MERGE"), "{why}");
}

#[tokio::test]
async fn a_retry_keeps_even_line_ending_edits_inside_a_conflict() {
    let base = [(".gitattributes", "*.txt text eol=lf\n")];
    let (repo, env) = merging_main(&base, writes("card\n"), writes("main\n")).await;
    let marks = repo.read("a.txt");
    assert!(marks.contains("<<<<<<<"));
    let open = [marked("a.txt")];
    assert_eq!(untouched(&repo.at, &env, &open).await, Ok(true));
    repo.write("a.txt", &marks.replace('\n', "\r\n"));
    assert_eq!(untouched(&repo.at, &env, &open).await, Ok(false));
}

#[tokio::test]
async fn a_retry_stops_if_the_marks_are_in_a_file_too_long_to_compare() {
    let (repo, env) = merging_main(&[], writes("card\n"), writes("main\n")).await;
    let mut marks = repo.read("a.txt");
    marks.push_str(&"x".repeat(usize::try_from(MOST_READ).expect("size")));
    repo.write("a.txt", &marks);
    let open = unsolved(&repo.at, &env).await.expect("found the marks");
    assert_eq!(open, [marked("a.txt")]);
    assert_eq!(
        untouched(&repo.at, &env, &open).await,
        Err(format!("a.txt is longer than {MOST_READ_MIB} MiB"))
    );
}

/// A text file is solved with one side's version too: the merge left it
/// marked, so somebody chose that.
#[tokio::test]
async fn a_marked_file_made_one_sides_is_solved() {
    let (repo, env) = merging_main(&[], writes("the card's\n"), writes("main's\n")).await;
    for solved in ["the card's\n", "main's\n"] {
        repo.write("a.txt", solved);
        assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]), "{solved}");
    }
}

/// Ten lines, the second and the ninth said by `who`: two conflicts, and
/// enough between them that Git marks each by itself.
fn two_places(who: &str) -> String {
    let line = |n| match n {
        2 | 9 => format!("{who} {n}\n"),
        _ => format!("line {n}\n"),
    };
    (1..=10).map(line).collect()
}

/// `text` with its first conflict solved: both sides stay, the marks go.
fn first_solved(text: &str) -> String {
    let mut open = true;
    let mut solved = String::new();
    for line in text.lines() {
        let mark = ["<", "=", ">"].iter().any(|mark| line.starts_with(mark));
        if !(open && mark) {
            solved.push_str(line);
            solved.push('\n');
        }
        open &= !line.starts_with('>');
    }
    solved
}

fn marked(path: &str) -> Unsolved {
    let (path, why) = (path.into(), Unsure::Marked);
    Unsolved { path, why }
}

/// The repository sets how long the marks in a file are: they're seen at
/// that length, and text that only looks like the usual ones isn't one.
#[tokio::test]
async fn marks_are_seen_at_the_length_the_repository_sets() {
    let writes = |who: &'static str| {
        move |repo: &Repo| {
            repo.write("a.txt", &two_places(who));
            repo.git(&["add", "a.txt"]);
        }
    };
    let both = two_places("both");
    for (set, size) in [
        ("conflict-marker-size=12", 12),
        ("conflict-marker-size=3", 3),
        ("conflict-marker-size=0", 7),
        ("conflict-marker-size", 7),
        ("-conflict-marker-size", 7),
        ("text", 7),
    ] {
        let attributes = format!("*.txt {set}\n");
        let base = two_places("base");
        let base = [(".gitattributes", &*attributes), ("a.txt", &*base)];
        let (repo, env) = merging_main(&base, writes("card"), writes("main")).await;
        let begins = |size: usize| format!("{} ", "<".repeat(size));
        let half = first_solved(&repo.read("a.txt"));
        let left = half.lines().filter(|l| l.starts_with(&begins(size)));
        assert_eq!(left.count(), 1, "{set}: {half}");

        repo.write("a.txt", &half);
        let open = Ok(vec![marked("a.txt")]);
        assert_eq!(unsolved(&repo.at, &env).await, open, "{set}: half solved");
        // Whoever made them: `git checkout --conflict` names other sides.
        let theirs = repo.sha("main");
        let again = half.replace("HEAD", "ours").replace(&theirs, "theirs");
        repo.write("a.txt", &again);
        assert_eq!(unsolved(&repo.at, &env).await, open, "{set}: made again");
        repo.git(&["add", "a.txt"]);
        assert_eq!(unsolved(&repo.at, &env).await, open, "{set}: added");

        let other = if size == 7 { 12 } else { 7 };
        let text = format!("{}ours\n{} theirs\n", begins(other), ">".repeat(other));
        repo.write("a.txt", &format!("{both}{text}"));
        let now = unsolved(&repo.at, &env).await;
        assert_eq!(now, Ok(vec![]), "{set}: solved, with text like marks");
    }
}

/// Git makes marks of another length than it says afterwards where the
/// merge brings the attribute, and where both sides moved the file.
#[tokio::test]
async fn marks_of_this_merge_are_seen_at_any_length() {
    let base = two_places("base");
    let changes = |who: &'static str, to: &'static str| {
        move |repo: &Repo| {
            repo.git(&["mv", "old.txt", to]);
            repo.write(to, &two_places(who));
            repo.git(&["add", to]);
        }
    };
    let main = |repo: &Repo| {
        repo.write(".gitattributes", "*.txt conflict-marker-size=12\n");
        repo.write("old.txt", &two_places("main"));
        repo.git(&["add", "-A"]);
    };
    let card = |repo: &Repo| {
        repo.write("old.txt", &two_places("card"));
        repo.git(&["add", "-A"]);
    };
    let base = [("old.txt", &*base)];
    let brought = merging_main(&base, card, main).await;
    let moved = merging_main(
        &base,
        changes("card", "card.txt"),
        changes("main", "main.txt"),
    )
    .await;
    for ((repo, env), paths, size) in [
        (brought, vec!["old.txt"], 7),
        (moved, vec!["card.txt", "main.txt"], 8),
    ] {
        for path in &paths {
            let half = first_solved(&repo.read(path));
            let begins = format!("\n{} HEAD", "<".repeat(size));
            assert_eq!(half.matches(&begins).count(), 1, "{path}: {half}");
            repo.write(path, &half);
        }
        let open = paths.iter().map(|path| marked(path)).collect();
        assert_eq!(unsolved(&repo.at, &env).await, Ok(open));
        for path in &paths {
            repo.write(path, &two_places("both"));
        }
        assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]), "{paths:?}");
    }
}

/// What Git can't say the length of isn't solved, whatever is in it.
#[tokio::test]
async fn a_file_whose_marks_have_no_known_length_isnt_solved() {
    let (repo, env) = merging_main(&[], writes("card\n"), writes("main\n")).await;
    repo.write("a.txt", "both\n");
    for value in ["12abc", "long", "99999999999"] {
        let set = format!("*.txt conflict-marker-size={value}\n");
        repo.write(".gitattributes", &set);
        let (path, why) = ("a.txt".into(), Unsure::NoMarkSize);
        let left = Ok(vec![Unsolved { path, why }]);
        assert_eq!(unsolved(&repo.at, &env).await, left, "{value}");
    }
    repo.write(".gitattributes", "");
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]));

    // Nor is anything where Git doesn't answer.
    let git = forge_testkit::git::Racing::new(" check-attr ", "exit 1");
    let failed = unsolved(&repo.at, &git.env(env)).await;
    assert!(git.happened() && failed.is_err(), "{failed:?}");
}

/// Where Git writes other line ends than it keeps, a file is still as the
/// merge left it.
#[tokio::test]
async fn line_ends_that_git_writes_decide_nothing() {
    let base = [
        (".gitattributes", "*.txt text eol=crlf\n"),
        ("old.txt", "one\n"),
    ];
    let card = |repo: &Repo| {
        repo.write("old.txt", "the card's\r\n");
        repo.git(&["add", "old.txt"]);
    };
    let main = |repo: &Repo| {
        repo.git(&["rm", "-q", "old.txt"]);
    };
    let (repo, env) = merging_main(&base, card, main).await;
    assert_eq!(repo.read("old.txt"), "the card's\r\n");
    let left = undecided("old.txt", Clash::YoursDeleted);
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![left]));
}

/// Links and submodules are never marked either.
#[tokio::test]
async fn a_link_or_a_submodule_that_both_changed_is_undecided() {
    use std::os::unix::fs::symlink;
    let link = |to: &'static str| {
        move |repo: &Repo| {
            symlink(to, repo.at.join("link")).expect("a link");
            repo.git(&["add", "link"]);
        }
    };
    let (repo, env) = merging_main(&[], link("a.txt"), link("b.txt")).await;
    let left = undecided("link", Clash::BothChanged);
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![left]));
    std::fs::remove_file(repo.at.join("link")).expect("removed");
    symlink("b.txt", repo.at.join("link")).expect("a link");
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]), "it's another");

    let module = |digit: &'static str| {
        move |repo: &Repo| {
            let at = format!("160000,{},lib", digit.repeat(40));
            repo.git(&["update-index", "--add", "--cacheinfo", &at]);
        }
    };
    let (repo, env) = merging_main(&[], module("1"), module("2")).await;
    let left = undecided("lib", Clash::BothChanged);
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![left]));
}

/// Both moved a file, each to another place: both places are there and
/// undecided, and the old one, where nothing is, isn't named.
#[tokio::test]
async fn a_file_moved_two_ways_is_undecided_at_both_places() {
    let moves = |to: &'static str| {
        move |repo: &Repo| {
            repo.git(&["mv", "old.txt", to]);
        }
    };
    let base = [("old.txt", "one\ntwo\nthree\n")];
    let (repo, env) = merging_main(&base, moves("card.txt"), moves("main.txt")).await;
    let both = ["card.txt", "main.txt"].map(|path| undecided(path, Clash::Names));
    assert_eq!(unsolved(&repo.at, &env).await, Ok(both.into()));
    let (main, card) = (repo.sha("main"), repo.sha("card"));
    let found = merged(&repo.at, &env, &main, &card).await;
    let files = vec!["card.txt".into(), "main.txt".into()];
    assert_eq!(found, Ok(Merged::Conflicts(files)));

    // Moved back, it's decided too.
    for path in ["card.txt", "main.txt"] {
        std::fs::remove_file(repo.at.join(path)).expect("removed");
    }
    repo.write("old.txt", "one\ntwo\nthree\n");
    assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![]));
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

/// Looking whether a file is as the merge left it has Git write it out, which
/// is when it would start a filter the repository names for it.
#[tokio::test]
async fn no_filter_runs_to_see_whether_a_file_is_decided() {
    let card = |repo: &Repo| {
        repo.write("old.txt", "the card's\n");
        repo.git(&["add", "old.txt"]);
    };
    let main = |repo: &Repo| {
        repo.git(&["rm", "-q", "old.txt"]);
    };
    for kind in ["smudge", "process"] {
        let (repo, _) = merging_main(&[("old.txt", "one\n")], card, main).await;
        let ran = repo.at.with_file_name("ran");
        repo.write(".git/info/attributes", "*.txt filter=f\n");
        let program = format!("touch {}; cat", ran.display());
        repo.git(&["config", &format!("filter.f.{kind}"), &program]);

        let left = undecided("old.txt", Clash::YoursDeleted);
        let env = repo.env().await;
        assert_eq!(unsolved(&repo.at, &env).await, Ok(vec![left]), "{kind}");
        assert!(!ran.exists(), "the repository's {kind} ran");

        // It's the environment that keeps it from running: without it, it
        // does, whatever Git then makes of what it said.
        let open = [("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let _ = unsolved(&repo.at, &open).await;
        assert!(ran.exists(), "nothing would have run the {kind}");
    }
}
