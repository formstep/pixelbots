//! What a sandboxed command leaves in its folder that git, run there
//! outside the sandbox, would obey: another repository (a folder or file
//! named `.git`, or a folder that looks like a bare one), and in the
//! folder's own `.git` a link git would write through or another store of
//! objects.
//!
//! The sandbox refuses each of these by name, as it's made. A folder moved
//! in whole is checked by its own name only, not by the names in it: one
//! made in the temporary folder, or in `.git/objects`, where anything may
//! be written, lands with all of it in one step. So the folder is read
//! before each command and after it, without following links, and what's
//! new is taken out before Forge's git or the next command runs.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs::{self, DirEntry, FileType};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// What was in the folder before a command: what's there now and wasn't is
/// a plant. A thing is known by its place and its inode, so one moved away
/// and another moved to its place is new.
#[derive(Debug)]
pub struct Plants {
    work: PathBuf,
    before: HashSet<Found>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Found {
    path: PathBuf,
    dev: u64,
    ino: u64,
    dir: bool,
}

impl Plants {
    /// The folder `work` as it is before a command.
    pub fn before(work: &Path) -> Self {
        Self {
            work: work.to_path_buf(),
            before: scan(work).into_iter().collect(),
        }
    }

    /// Take out what the command planted, each said in a line, its path
    /// from the folder; nothing if it planted nothing. If one can't be taken
    /// out, the error says so, with all that was: nothing more may run there.
    pub fn take_out(&self) -> Result<String, String> {
        let mut said = String::new();
        let mut stuck = false;
        for found in scan(&self.work) {
            if self.before.contains(&found) {
                continue;
            }
            let shown = found.path.strip_prefix(&self.work).unwrap_or(&found.path);
            let removed = remove(&found).or_else(|_| {
                // A command may keep what it made from being removed: a flag
                // (`chflags uchg`), an ACL, or its folder's permissions.
                unlock(&found.path);
                remove(&found)
            });
            let _ = match removed {
                Ok(()) => writeln!(
                    said,
                    "forge: took out `{}`, which git, run here outside the sandbox, would obey",
                    shown.display()
                ),
                Err(why) => {
                    stuck = true;
                    writeln!(
                        said,
                        "forge: couldn't take out `{}`, which git would obey ({why}), so nothing \
                         more runs here",
                        shown.display()
                    )
                }
            };
        }
        if stuck { Err(said) } else { Ok(said) }
    }
}

fn remove(found: &Found) -> std::io::Result<()> {
    if found.dir {
        fs::remove_dir_all(&found.path)
    } else {
        fs::remove_file(&found.path)
    }
}

/// Undo what keeps `path` from being removed, without following a link:
/// the user flags `uchg` and `uappnd`, ACLs and missing permissions, on it,
/// all in it and the folder it's in. A command can set no other: the system
/// flags need root.
fn unlock(path: &Path) {
    let run = |program: &str, args: &[&str], at: &Path| {
        let _ = std::process::Command::new(program)
            .args(args)
            .arg(at)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    };
    if let Some(folder) = path.parent() {
        run("/usr/bin/chflags", &["-h", "nouchg,nouappnd"], folder);
        run("/bin/chmod", &["-h", "-N"], folder);
        run("/bin/chmod", &["-h", "u+rwx"], folder);
    }
    run("/usr/bin/chflags", &["-R", "nouchg,nouappnd"], path);
    run("/bin/chmod", &["-R", "-N"], path);
    run("/bin/chmod", &["-R", "u+rwX"], path);
}

/// Everything in `work` git would obey, as [`scan`] finds it.
#[cfg(test)]
pub fn found(work: &Path) -> Vec<PathBuf> {
    scan(work).into_iter().map(|found| found.path).collect()
}

/// Everything in `work` git would obey, without following links: each
/// `.git` but the folder's own, and what's in it is not read; in the
/// folder's own `.git`, each link and each list of other object stores;
/// elsewhere, the `HEAD` of a folder that has `objects` and `refs` too.
fn scan(work: &Path) -> Vec<Found> {
    let own = work.join(".git");
    let mut found = Vec::new();
    let mut folders = vec![work.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        let in_own = folder.starts_with(&own);
        let mut bare = Bare::default();
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.eq_ignore_ascii_case(".git") && path != own {
                found.extend(of(&entry, kind));
                continue;
            }
            if in_own {
                let elsewhere = ["alternates", "http-alternates"]
                    .iter()
                    .any(|list| name.eq_ignore_ascii_case(list));
                if kind.is_symlink() || elsewhere {
                    found.extend(of(&entry, kind));
                    continue;
                }
            } else {
                bare.saw(&name, kind, &entry);
            }
            if kind.is_dir() {
                folders.push(path);
            }
        }
        if let Some(head) = bare.head() {
            found.push(head);
        }
    }
    found
}

/// What git needs to read a folder as a bare repository: a `HEAD` file or
/// link, and `objects` and `refs` folders or links to them, in any case.
#[derive(Debug, Default)]
struct Bare {
    head: Option<Found>,
    objects: bool,
    refs: bool,
}

impl Bare {
    fn saw(&mut self, name: &str, kind: FileType, entry: &DirEntry) {
        if name.eq_ignore_ascii_case("HEAD") && !kind.is_dir() {
            self.head = of(entry, kind);
        } else if name.eq_ignore_ascii_case("objects") && !kind.is_file() {
            // A link counts: git follows it.
            self.objects = true;
        } else if name.eq_ignore_ascii_case("refs") && !kind.is_file() {
            self.refs = true;
        }
    }

    fn head(self) -> Option<Found> {
        self.head.filter(|_| self.objects && self.refs)
    }
}

fn of(entry: &DirEntry, kind: FileType) -> Option<Found> {
    // `DirEntry::metadata` doesn't follow a link.
    let meta = entry.metadata().ok()?;
    Some(Found {
        path: entry.path(),
        dev: meta.dev(),
        ino: meta.ino(),
        dir: kind.is_dir(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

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
        let mut names: Vec<String> = scan(work)
            .into_iter()
            .map(|f| f.path.strip_prefix(work).unwrap().display().to_string())
            .collect();
        names.sort();
        names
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
            "components/Head/index.js",
            "linked/HEAD",
            "linked/realobjects/",
            "linked/realrefs/",
            "notbare/head",
            "notbare/objects/",
            ".github/workflows/ci.yml",
            ".gitignore",
        ]);
        let work = dir.path();
        symlink("/x", work.join(".git/logs")).unwrap();
        symlink("/x", work.join("link")).unwrap();
        symlink("realobjects", work.join("linked/objects")).unwrap();
        symlink("realrefs", work.join("linked/refs")).unwrap();
        assert_eq!(
            named(work),
            [
                ".git/logs",
                ".git/objects/info/alternates",
                ".git/refs/heads/x/.git",
                "bare/HEAD",
                "deep/a/b/.GIT",
                "file/.git",
                "linked/HEAD",
                "sub/.git",
            ]
        );
    }

    /// What a command locked against removal, by a flag or an ACL on it or
    /// on its folder, is taken out all the same.
    #[test]
    fn a_locked_plant_is_taken_out() {
        let dir = tree(&["src/lib.rs"]);
        let work = dir.path();
        let plants = Plants::before(work);
        let made = tree(&["a/.git", "b/.git/config", "c/.git", "d/.git/config"]);
        for each in ["a", "b", "c", "d"] {
            fs::rename(made.path().join(each), work.join(each)).unwrap();
        }
        let sh = |line: &str| {
            let ran = std::process::Command::new("/bin/sh")
                .args(["-c", line])
                .current_dir(work)
                .status()
                .expect("sh");
            assert!(ran.success(), "{line}");
        };
        sh("chflags uchg a/.git && chflags uchg b/.git/config b/.git && chflags uchg c");
        sh("chmod +a 'everyone deny delete' d/.git && chmod 500 d");
        let said = plants.take_out().expect("all taken out");
        assert_eq!(said.lines().count(), 4, "{said}");
        assert!(found(work).is_empty(), "{:?}", found(work));
    }

    /// What was there before a command stays; what it moved in, even to
    /// the place of what was, is taken out.
    #[test]
    fn only_what_a_command_planted_is_taken_out() {
        let dir = tree(&[".git/HEAD", "vendor/lib/.git/config", "src/lib.rs"]);
        let work = dir.path();
        let plants = Plants::before(work);
        assert_eq!(plants.take_out(), Ok(String::new()));

        let made = tree(&["r/.git/config", "lg/x"]);
        symlink(work.join("src/lib.rs"), made.path().join("lg/HEAD")).unwrap();
        fs::rename(made.path().join("r"), work.join("nest")).unwrap();
        fs::rename(made.path().join("lg"), work.join(".git/logs")).unwrap();
        fs::rename(work.join("vendor/lib"), made.path().join("old")).unwrap();
        let swapped = tree(&["lib/.git/config"]);
        fs::rename(swapped.path().join("lib"), work.join("vendor/lib")).unwrap();

        let said = plants.take_out().expect("all taken out");
        assert_eq!(said.lines().count(), 3, "{said}");
        assert!(!work.join("nest/.git").exists());
        assert!(!work.join("vendor/lib/.git").exists());
        assert!(work.join(".git/logs").exists(), "its folder stays");
        fs::symlink_metadata(work.join(".git/logs/HEAD")).expect_err("the link is gone");
        assert_eq!(fs::read_to_string(work.join("src/lib.rs")).unwrap(), "x");
        assert!(named(work).is_empty(), "{:?}", named(work));
    }
}
