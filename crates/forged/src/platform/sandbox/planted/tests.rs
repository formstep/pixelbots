use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

fn tree(paths: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    for path in paths {
        let at = dir.path().join(path);
        if let Some(folder) = path.strip_suffix('/') {
            fs::create_dir_all(dir.path().join(folder)).expect("a folder");
        } else {
            fs::create_dir_all(at.parent().expect("a parent")).expect("a folder");
            fs::write(&at, "x").expect("a file");
        }
    }
    dir
}

fn named(work: &Path) -> Vec<String> {
    let mut names: Vec<String> = found(work)
        .into_iter()
        .map(|f| f.strip_prefix(work).unwrap().display().to_string())
        .collect();
    names.sort();
    names
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("a mode");
}

/// Each thing git would obey is found, wherever it is, in any case; a
/// project's ordinary files aren't.
#[test]
fn what_git_would_obey_is_found() {
    let dir = tree(&[
        ".git/HEAD",
        ".git/objects/ab/cd",
        ".git/objects/info/alternates",
        ".git/refs/heads/main",
        ".git/refs/heads/x/.git/config",
        "sub/.git/config",
        "deep/a/b/.GIT/",
        "file/.git",
        "bare/HEAD",
        "bare/objects/",
        "bare/refs/",
        "store/objects/",
        "store/refs/",
        "evil/head",
        "evil/commondir",
        "components/Head/index.js",
        ".github/workflows/ci.yml",
        ".gitignore",
    ]);
    let work = dir.path();
    symlink("/x", work.join(".git/logs")).unwrap();
    symlink("/x", work.join("link")).unwrap();
    symlink("../bare/HEAD", work.join("store/HEAD")).unwrap();
    // A pipe, which the sandbox lets through: git reads `HEAD` all the same.
    fs::create_dir(work.join("fifo")).unwrap();
    nix::unistd::mkfifo(&work.join("fifo/Head"), nix::sys::stat::Mode::S_IRWXU).unwrap();
    assert_eq!(
        named(work),
        [
            ".git/logs",
            ".git/objects/info/alternates",
            ".git/refs/heads/x/.git",
            "bare/HEAD",
            "deep/a/b/.GIT",
            "evil/head",
            "fifo/Head",
            "file/.git",
            "store/HEAD",
            "sub/.git",
        ]
    );
}

/// What was there before stays; what was moved in, even to the place of
/// what was, is moved to the quarantine folder, and nothing is deleted.
#[test]
fn only_what_was_planted_is_moved_out() {
    let dir = tree(&[".git/HEAD", "vendor/lib/.git/config", "src/lib.rs"]);
    let quarantine = tempfile::tempdir().expect("a folder");
    let work = dir.path();
    let plants = Plants::before(work, quarantine.path(), false);
    assert_eq!(plants.take_out(), Ok(String::new()));

    let made = tree(&["r/.git/config", "lg/x"]);
    symlink(work.join("src/lib.rs"), made.path().join("lg/HEAD")).unwrap();
    fs::rename(made.path().join("r"), work.join("nest")).unwrap();
    fs::rename(made.path().join("lg"), work.join(".git/logs")).unwrap();
    fs::rename(work.join("vendor/lib"), made.path().join("old")).unwrap();
    let swapped = tree(&["lib/.git/config"]);
    fs::rename(swapped.path().join("lib"), work.join("vendor/lib")).unwrap();

    let said = plants.take_out().expect("all moved out");
    assert_eq!(said.lines().count(), 3, "{said}");
    assert!(named(work).is_empty(), "{:?}", named(work));
    assert!(work.join(".git/logs").exists(), "its folder stays");
    assert_eq!(fs::read_to_string(work.join("src/lib.rs")).unwrap(), "x");
    let moved = fs::read_dir(quarantine.path()).unwrap();
    let moved = moved
        .filter(|e| e.as_ref().unwrap().file_name() != *plants.list_file().file_name().unwrap());
    assert_eq!(moved.count(), 3);
}

/// A run taken up again reads its folder of yours as its first command found
/// it: what was planted meanwhile goes, and what was there stays, whatever
/// it's called. Another run starts from what's there now, and so does this
/// one in another folder.
#[test]
fn a_run_taken_up_again_knows_what_its_first_command_found() {
    let dir = tree(&["vendor/a\nb/.git/config", "lib/.git/config"]);
    let quarantine = tempfile::tempdir().expect("a folder");
    let (work, quarantine) = (dir.path(), quarantine.path());
    let first = Plants::of_run(work, quarantine, "run");
    assert_eq!(first.take_out(), Ok(String::new()));
    let made = tree(&["r/.git/config"]);
    fs::rename(made.path().join("r"), work.join("later")).unwrap();

    let other = Plants::of_run(work, quarantine, "other");
    assert_eq!(other.take_out(), Ok(String::new()), "yours, to another run");
    let elsewhere = tree(&["theirs/.git/config"]);
    let moved = Plants::of_run(elsewhere.path(), quarantine, "run");
    assert_eq!(moved.take_out(), Ok(String::new()));
    let again = Plants::of_run(work, quarantine, "run");
    let said = again.take_out().expect("moved out");
    assert!(said.contains("moved `later/.git`"), "{said}");
    assert_eq!(said.lines().count(), 1, "{said}");
    assert_eq!(named(work), ["lib/.git", "vendor/a\nb/.git"]);

    Plants::forget_run(quarantine, "run");
    assert!(!again.list_file().exists() && !moved.list_file().exists());
    assert!(other.list_file().exists());
}

/// A list that can't be read isn't taken for one that was never made.
#[test]
fn a_list_that_cant_be_read_stops_the_run() {
    let dir = tree(&["src/lib.rs"]);
    let quarantine = tempfile::tempdir().expect("a folder");
    let first = Plants::of_run(dir.path(), quarantine.path(), "run");
    fs::remove_file(first.list_file()).expect("it was kept");
    fs::create_dir(first.list_file()).unwrap();
    let again = Plants::of_run(dir.path(), quarantine.path(), "run");
    let told = again.take_out().expect_err("stopped");
    assert!(
        told.contains("couldn't read what was in the folder"),
        "{told}"
    );
}

/// A folder forged can't read could hide anything: nothing more runs
/// there, and in a worktree Forge made a later run's list says so too,
/// until you've looked; once the worktree is made again, it's new.
#[test]
fn what_cant_be_read_stops_all() {
    let dir = tree(&["src/lib.rs"]);
    let quarantine = tempfile::tempdir().expect("a folder");
    let work = dir.path();
    Plants::made(work, quarantine.path());
    let plants = Plants::before(work, quarantine.path(), true);
    let made = tree(&["n/.git/config"]);
    fs::rename(made.path().join("n"), work.join("n")).unwrap();
    mode(&work.join("n"), 0o111);

    let told = plants.take_out().expect_err("stopped");
    assert!(told.contains("couldn't read `n`"), "{told}");
    mode(&work.join("n"), 0o755);
    assert!(plants.take_out().is_err(), "it stays stopped");
    let later = Plants::before(work, quarantine.path(), true);
    assert_eq!(later.take_out(), Err(told));
    Plants::forget(work, quarantine.path());
    fs::rename(work.join("n"), quarantine.path().join("n")).unwrap();
    Plants::made(work, quarantine.path());
    let again = Plants::before(work, quarantine.path(), true);
    assert_eq!(again.take_out(), Ok(String::new()));
}

/// In a worktree Forge made, the list it took as it made it is the one
/// every run checks against: what a process left running planted between
/// runs is new. A folder of yours is read anew each time: what you add
/// to it between runs, a submodule, is yours.
#[test]
fn whats_planted_between_runs_is_new_in_a_worktree_forge_made() {
    let dir = tree(&["src/lib.rs"]);
    let quarantine = tempfile::tempdir().expect("a folder");
    let work = dir.path();
    assert!(!Plants::were_kept(work, quarantine.path()), "half made");
    Plants::made(work, quarantine.path());
    assert!(Plants::were_kept(work, quarantine.path()));
    let made = tree(&["n/.git/config", "m/.git/config"]);
    fs::rename(made.path().join("n"), work.join("n")).unwrap();
    let later = Plants::before(work, quarantine.path(), true);
    let said = later.take_out().expect("moved out");
    assert!(said.contains("moved `n/.git`"), "{said}");
    Plants::forget(work, quarantine.path());
    assert!(!Plants::were_kept(work, quarantine.path()), "gone");

    let yours = tree(&["src/lib.rs"]);
    drop(Plants::before(yours.path(), quarantine.path(), false));
    fs::rename(made.path().join("m"), yours.path().join("m")).unwrap();
    let later = Plants::before(yours.path(), quarantine.path(), false);
    assert_eq!(later.take_out(), Ok(String::new()));
    assert!(yours.path().join("m/.git").exists());
    assert!(
        !quarantine
            .path()
            .join(format!("{}.before", key(yours.path())))
            .exists()
    );
}

/// A folder on the way swapped for a link isn't followed, nor is anything
/// moved that isn't what was found: what's outside stays as it is.
#[test]
fn nothing_outside_is_moved_through_a_link() {
    let dir = tree(&["sub/x/.git/config"]);
    let outside = tree(&["x/.git/config"]);
    let quarantine = tempfile::tempdir().expect("a folder");
    let work = dir.path();
    let plants = Plants::before(work, quarantine.path(), false);
    let planted = fs::symlink_metadata(work.join("sub/x/.git")).unwrap();
    let theirs = fs::symlink_metadata(outside.path().join("x/.git")).unwrap();
    fs::rename(work.join("sub"), work.join("was")).unwrap();
    symlink(outside.path(), work.join("sub")).unwrap();
    for (dev, ino) in [(planted.dev(), planted.ino()), (theirs.dev(), theirs.ino())] {
        let found = Found {
            path: work.join("sub/x/.git"),
            dev,
            ino,
        };
        assert!(plants.quarantine(&found).is_err());
    }
    // Back in place, but another inode than was found.
    fs::remove_file(work.join("sub")).unwrap();
    fs::rename(work.join("was"), work.join("sub")).unwrap();
    let stale = Found {
        path: work.join("sub/x/.git"),
        dev: planted.dev(),
        ino: planted.ino() + 1,
    };
    assert_eq!(plants.quarantine(&stale), Err(Errno::ESTALE));
    assert!(outside.path().join("x/.git/config").exists());
    assert!(work.join("sub/x/.git/config").exists());
}
