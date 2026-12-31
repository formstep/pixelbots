//! Opening a file a bot names: to read it, to write it, to change it in
//! place or to delete it. Each is opened first, and refused by where it
//! really is ([`Workspace::check`]).

use super::{PathError, Workspace, is_ignorable, real_dir};
use crate::platform::{beneath, realpath};
use nix::errno::Errno;
use nix::unistd::{UnlinkatFlags, unlinkat};
use std::fs::File;
use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};

/// A file opened for writing, not yet changed.
#[derive(Debug)]
pub struct Opened {
    pub file: File,
    /// Where the file really is.
    pub real: PathBuf,
    /// Whether opening it created it.
    pub created: bool,
}

impl Workspace {
    /// Open an existing file or folder for reading.
    pub fn open_read(&self, given: &str) -> Result<(File, PathBuf), PathError> {
        let path = self.join(given)?;
        let file = realpath::open_read(&path).map_err(|e| open_error(given, e))?;
        let real = realpath::of(&file).map_err(|e| PathError::Io(given.into(), e))?;
        self.check(&real, given)?;
        Ok((file, real))
    }

    /// Open a file for reading and writing, creating it and its folders if
    /// needed. Nothing is truncated: the caller checks what the file holds
    /// before changing it. A file this call created is removed again if its
    /// real path is refused.
    ///
    /// The folders, the file and its removal are reached from the workspace
    /// a folder at a time, through no link: a process a command left running
    /// may swap one on the way at any moment, and nothing is to be made, or
    /// removed, where it leads.
    pub fn open_write(&self, given: &str) -> Result<Opened, PathError> {
        let path = self.join(given)?;
        // A folder with a `HEAD` is a repository to git, as the sandbox
        // knows (`platform::sandbox`): this tool writes outside it.
        if path.file_name().is_some_and(is_head) {
            return Err(PathError::Head(given.into()));
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(PathError::Invalid(given.into()));
        };
        let failed = |e: Errno| open_error(given, e.into());
        // Said to be a folder, and not made as a file.
        if given.ends_with('/') || given.ends_with("/.") {
            return Err(failed(Errno::EISDIR));
        }
        let parent = self.parent(parent, given)?;
        let inside = parent.strip_prefix(&self.root).unwrap_or(&parent);
        let folder = beneath::made(&self.root, inside).map_err(failed)?;
        let opened = realpath::open_rw_in(folder.as_fd(), name);
        let (file, created) = opened.map_err(|e| open_error(given, e))?;
        let real = realpath::of(&file).map_err(|e| PathError::Io(given.into(), e))?;
        if let Err(refused) = self.check(&real, given) {
            if created {
                // We made it a moment ago; leave nothing behind.
                let _ = unlinkat(folder.as_fd(), name, UnlinkatFlags::NoRemoveDir);
            }
            return Err(refused);
        }
        Ok(Opened {
            file,
            real,
            created,
        })
    }

    /// Open a file that's there to change it in place: checked like a
    /// write, and nothing is made, neither the file nor its folders.
    pub fn open_existing(&self, given: &str) -> Result<(File, PathBuf), PathError> {
        let path = self.join(given)?;
        let file = realpath::open_existing_rw(&path).map_err(|e| open_error(given, e))?;
        let real = realpath::of(&file).map_err(|e| PathError::Io(given.into(), e))?;
        self.check(&real, given)?;
        Ok((file, real))
    }

    /// Open an existing file to delete it: checked like a read, and it must
    /// be a file, not a folder.
    pub fn open_deletable(&self, given: &str) -> Result<(File, PathBuf), PathError> {
        let (file, real) = self.open_read(given)?;
        let meta = file
            .metadata()
            .map_err(|e| PathError::Io(given.into(), e))?;
        if meta.is_dir() {
            return Err(PathError::Folder(given.into()));
        }
        Ok((file, real))
    }

    /// Where the folder `parent` of a file to be written really is, or will
    /// be: checked, and nothing is made.
    fn parent(&self, parent: &Path, given: &str) -> Result<PathBuf, PathError> {
        if !parent.is_dir() {
            return self.resolve(parent, given);
        }
        let real = real_dir(parent).map_err(|e| PathError::Io(given.into(), e))?;
        self.check(&real, given)?;
        Ok(real)
    }
}

fn open_error(given: &str, e: io::Error) -> PathError {
    // O_NOFOLLOW on a symlink fails with ELOOP.
    if e.raw_os_error() == Some(nix::errno::Errno::ELOOP as i32) {
        PathError::Symlink(given.into())
    } else if e.kind() == io::ErrorKind::InvalidInput {
        PathError::NotPlain(given.into())
    } else {
        PathError::Io(given.into(), e)
    }
}

/// `HEAD` in any case, ignoring what [`is_git`] ignores.
fn is_head(name: &std::ffi::OsStr) -> bool {
    let name: String = name
        .to_string_lossy()
        .chars()
        .filter(|c| !is_ignorable(*c))
        .collect();
    name.eq_ignore_ascii_case("HEAD")
}

#[cfg(test)]
mod tests {
    use super::super::tests::fixture;
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_and_writes_inside_the_workspace() {
        let f = fixture();
        let (_, real) = f.ws.open_read("src/lib.rs").unwrap();
        assert_eq!(real, f.root.join("src/lib.rs"));
        let mut opened = f.ws.open_write("src/new/deep.rs").unwrap();
        assert!(opened.created);
        opened.file.write_all(b"x").unwrap();
        assert_eq!(opened.real, f.root.join("src/new/deep.rs"));
        assert_eq!(f.ws.relative(&opened.real), "src/new/deep.rs");
        assert!(!f.ws.open_write("src/lib.rs").unwrap().created);
    }

    #[test]
    fn refuses_a_pipe_without_waiting_on_it() {
        let f = fixture();
        nix::unistd::mkfifo(&f.root.join("out.pipe"), nix::sys::stat::Mode::S_IRWXU).unwrap();
        assert!(matches!(
            f.ws.open_read("out.pipe"),
            Err(PathError::NotPlain(_))
        ));
        assert!(matches!(
            f.ws.open_write("out.pipe"),
            Err(PathError::NotPlain(_))
        ));
    }

    /// A file named `HEAD` beside a `config`, `objects` and `refs` is a
    /// repository git obeys: no file of that name is written, in any case.
    #[test]
    fn refuses_to_write_a_head() {
        let f = fixture();
        std::fs::create_dir_all(f.root.join("web")).unwrap();
        std::fs::write(f.root.join("web/head"), "x").unwrap();
        for rel in ["x/HEAD", "x/head", "Head", "web/head", "x/HE\u{200B}AD"] {
            assert!(
                matches!(f.ws.open_write(rel), Err(PathError::Head(_))),
                "{rel}"
            );
        }
        assert!(!f.root.join("x").exists());
        f.ws.open_read("web/head").expect("read, it may be");
        f.ws.open_write("x/HEADER.md").expect("not a HEAD");
        f.ws.open_write("src/Head/index.js")
            .expect("a folder named Head");
    }

    #[test]
    fn refuses_paths_outside_and_parent_components() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside/secret.txt");
        assert!(matches!(
            f.ws.open_read(&outside.to_string_lossy()),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.open_read("../outside/secret.txt"),
            Err(PathError::Invalid(_))
        ));
        assert!(matches!(
            f.ws.open_write("/etc/passwd"),
            Err(PathError::Outside(_))
        ));
        f.ws.open_read("").unwrap_err();
    }

    #[test]
    fn refuses_symlinks_that_leave_the_workspace() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        std::os::unix::fs::symlink(&outside, f.root.join("escape")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), f.root.join("s.txt")).unwrap();
        assert!(matches!(
            f.ws.open_read("escape/secret.txt"),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.open_write("escape/new.txt"),
            Err(PathError::Outside(_))
        ));
        assert!(!outside.join("new.txt").exists(), "nothing is left behind");
        assert!(matches!(
            f.ws.open_read("s.txt"),
            Err(PathError::Symlink(_))
        ));
        assert!(matches!(
            f.ws.open_write("s.txt"),
            Err(PathError::Symlink(_))
        ));
        assert_eq!(
            std::fs::read_to_string(outside.join("secret.txt")).unwrap(),
            "s"
        );
    }

    /// A process a command left running swaps a folder for a link to one
    /// outside, over and over, while files are written there: nothing is
    /// made outside, and a file that's there isn't removed, taken for one
    /// that was just made.
    #[test]
    fn a_folder_swapped_for_a_link_leads_no_write_outside() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        let dir = f.root.join("dir");
        let there = || {
            let names = std::fs::read_dir(&outside).unwrap();
            let names = names.map(|entry| entry.unwrap().file_name());
            names.collect::<Vec<_>>()
        };
        let stop = AtomicBool::new(false);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                // Each fails where a write got there first.
                for n in 0.. {
                    let _ = std::fs::create_dir(&dir);
                    let _ = std::fs::rename(&dir, f.root.join(format!("was{n}")));
                    let _ = std::os::unix::fs::symlink(&outside, &dir);
                    let _ = std::fs::remove_file(&dir);
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                }
            });
            for n in 0..2000 {
                for name in ["secret.txt", &format!("new{n}"), &format!("in{n}/new")] {
                    let _ = f.ws.open_write(&format!("dir/{name}"));
                }
                if there() != ["secret.txt"] {
                    break;
                }
            }
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(there(), ["secret.txt"]);
    }

    /// A path that says it's a folder makes no file of that name.
    #[test]
    fn a_path_of_a_folder_makes_no_file() {
        let f = fixture();
        for given in ["new/", "new/.", "src/", "src/."] {
            let refused = f.ws.open_write(given).unwrap_err();
            assert!(matches!(refused, PathError::Io(..)), "{given}: {refused}");
        }
        assert!(!f.root.join("new").exists());
    }

    /// What a file just made really is tells whether it's refused: it's
    /// taken away again. Here the factory's folder is gone, and the file
    /// has its name.
    #[test]
    fn a_new_file_that_turns_out_refused_is_removed() {
        let f = fixture();
        std::fs::remove_dir_all(f.root.join("factory")).unwrap();
        let refused = f.ws.open_write("factory").unwrap_err();
        assert!(matches!(refused, PathError::Factory(_)), "{refused}");
        assert!(!f.root.join("factory").exists());
    }

    /// A folder on the way that may be gone through, but not listed, is no
    /// reason to refuse a write; nor is the workspace's own.
    #[test]
    fn a_file_is_written_below_a_folder_that_cant_be_listed() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture();
        let shut = f.root.join("shut");
        std::fs::create_dir_all(shut.join("in")).unwrap();
        let mode = |mode| {
            for at in [&shut, &f.root] {
                std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
            }
        };
        mode(0o300);
        let opened = ["shut/in/b.txt", "shut/in/new/c.txt"].map(|given| {
            let opened = f.ws.open_write(given);
            opened
                .map(|opened| opened.created)
                .map_err(|e| e.to_string())
        });
        mode(0o700);
        assert_eq!(opened, [Ok(true), Ok(true)], "made");
    }

    #[test]
    fn opening_for_writing_changes_nothing() {
        let f = fixture();
        std::fs::write(f.root.join("src/keep.txt"), "old").unwrap();
        let opened = f.ws.open_write("src/keep.txt").unwrap();
        drop(opened);
        assert_eq!(
            std::fs::read_to_string(f.root.join("src/keep.txt")).unwrap(),
            "old"
        );
    }

    #[test]
    fn deleting_is_refused_where_writing_is() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        std::os::unix::fs::symlink(&outside, f.root.join("escape")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), f.root.join("s.txt")).unwrap();
        assert!(matches!(
            f.ws.open_deletable(".git/config"),
            Err(PathError::Git(_))
        ));
        assert!(matches!(
            f.ws.open_deletable(".GIT/config"),
            Err(PathError::Git(_))
        ));
        assert!(matches!(
            f.ws.open_deletable("factory/forge.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(matches!(
            f.ws.open_deletable("escape/secret.txt"),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.open_deletable("s.txt"),
            Err(PathError::Symlink(_))
        ));
        assert!(matches!(
            f.ws.open_deletable(&outside.join("secret.txt").to_string_lossy()),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.open_deletable("src"),
            Err(PathError::Folder(_))
        ));
        assert_eq!(
            f.ws.open_deletable("src/lib.rs").unwrap().1,
            f.root.join("src/lib.rs")
        );
    }

    /// A file changed in place is refused where a write is, and opening
    /// one that isn't there makes nothing.
    #[test]
    fn changing_in_place_is_refused_where_writing_is() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        std::os::unix::fs::symlink(&outside, f.root.join("escape")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), f.root.join("s.txt")).unwrap();
        let refused = |given: &str| f.ws.open_existing(given).unwrap_err();
        assert!(matches!(refused(".git/config"), PathError::Git(_)));
        assert!(matches!(refused(".GIT/config"), PathError::Git(_)));
        assert!(matches!(
            refused("factory/forge.toml"),
            PathError::Factory(_)
        ));
        assert!(matches!(
            refused("escape/secret.txt"),
            PathError::Outside(_)
        ));
        assert!(matches!(refused("s.txt"), PathError::Symlink(_)));
        assert!(matches!(
            refused(&outside.join("secret.txt").to_string_lossy()),
            PathError::Outside(_)
        ));
        // Given plainly, even where it would lead inside.
        assert!(matches!(refused(""), PathError::Invalid(_)));
        assert!(matches!(
            refused("src/../src/lib.rs"),
            PathError::Invalid(_)
        ));
        assert!(matches!(refused("src"), PathError::Io(..)));
        assert!(matches!(refused("src/new.rs"), PathError::Io(..)));
        assert!(matches!(refused("src/new/x.rs"), PathError::Io(..)));
        assert!(!f.root.join("src/new.rs").exists(), "nothing is made");
        assert!(!f.root.join("src/new").exists(), "nothing is made");
        assert_eq!(
            f.ws.open_existing("src/lib.rs").unwrap().1,
            f.root.join("src/lib.rs")
        );
    }
}
