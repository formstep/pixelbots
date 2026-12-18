//! Files reached one opened folder at a time, none of them a link: what a
//! process a run left running can't lead elsewhere by swapping a folder
//! on the way for a link to another.

use nix::dir::{Dir, Type};
use nix::errno::Errno;
use nix::fcntl::{OFlag, open, openat, renameat};
use nix::sys::stat::Mode;
use nix::unistd::{UnlinkatFlags, unlinkat};
use std::ffi::{OsStr, OsString};
use std::io::Read as _;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path};

const FOLDER: OFlag = OFlag::O_RDONLY
    .union(OFlag::O_DIRECTORY)
    .union(OFlag::O_NOFOLLOW)
    .union(OFlag::O_CLOEXEC);

/// The folder at `path`, an absolute one with no `.` or `..`, opened from
/// `/` a folder at a time; a link on the way is `ELOOP` or `ENOTDIR`.
pub fn folder(path: &Path) -> Result<OwnedFd, Errno> {
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return Err(Errno::EINVAL);
    }
    let mut at = open("/", FOLDER, Mode::empty())?;
    for part in parts {
        let Component::Normal(part) = part else {
            return Err(Errno::EINVAL);
        };
        at = openat(at.as_fd(), part, FOLDER, Mode::empty())?;
    }
    Ok(at)
}

/// The folder `name` in `parent`, not a link.
pub fn inner(parent: BorrowedFd<'_>, name: &OsStr) -> Result<OwnedFd, Errno> {
    openat(parent, name, FOLDER, Mode::empty())
}

/// What the file `name` in `parent` holds, not through a link.
pub fn read(parent: BorrowedFd<'_>, name: &OsStr) -> Result<Vec<u8>, Errno> {
    let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    let file = openat(parent, name, flags, Mode::empty())?;
    let mut text = Vec::new();
    std::fs::File::from(file)
        .read_to_end(&mut text)
        .map_err(|why| why.raw_os_error().map_or(Errno::EIO, Errno::from_raw))?;
    Ok(text)
}

/// The names in the folder `at`, but `.` and `..`, each with its kind.
pub fn names(at: BorrowedFd<'_>) -> Result<Vec<(OsString, Option<Type>)>, Errno> {
    let mut dir = Dir::from_fd(at.try_clone_to_owned().map_err(|_dup| Errno::EMFILE)?)?;
    let mut names = Vec::new();
    for entry in dir.iter() {
        let entry = entry?;
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if name != "." && name != ".." {
            names.push((name.to_owned(), entry.file_type()));
        }
    }
    Ok(names)
}

/// How many folders deep [`remove`] holds open at once; a folder deeper
/// is moved up to the top one first, so no tree a bot makes runs Forge out
/// of files it may open, or of stack.
const DEEPEST: usize = 64;

/// How many times [`remove`] empties the top folder, moving nothing up,
/// before it gives up: a process a run left running may keep adding to it.
const PASSES: usize = 8;

/// How long [`remove`] goes on at most, a process adding deep folders
/// as fast as it moves them up.
const LONGEST: std::time::Duration = std::time::Duration::from_secs(60);

/// One removal at a time, so those of runs ending together hold no more
/// than [`DEEPEST`] folders open between them.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Remove what's at `path`, an absolute one with no `.` or `..`, reached
/// as [`folder`] reaches it.
pub fn remove_at(path: &Path) -> Result<(), Errno> {
    let (Some(above), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(Errno::EINVAL);
    };
    remove(folder(above)?.as_fd(), name)
}

/// Remove `name` in `parent`, and what's in it if it's a folder, each
/// folder opened from the one above it; a link is removed, not followed.
pub fn remove(parent: BorrowedFd<'_>, name: &OsStr) -> Result<(), Errno> {
    match unlinkat(parent, name, UnlinkatFlags::NoRemoveDir) {
        // A folder: macOS says `EPERM`.
        Err(Errno::EPERM | Errno::EISDIR) => {}
        done => return done,
    }
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let top = inner(parent, name)?;
    let started = std::time::Instant::now();
    let (mut moved, mut idle) = (0, 0);
    // A pass that moved a deep folder up made way; one that didn't, and
    // left something, may be racing a process that adds.
    while idle < PASSES && started.elapsed() < LONGEST {
        let names = names(top.as_fd())?;
        if names.is_empty() {
            return unlinkat(parent, name, UnlinkatFlags::RemoveDir);
        }
        let before = moved;
        for (inside, _) in names {
            emptied(top.as_fd(), top.as_fd(), &inside, 1, &mut moved)?;
        }
        if moved == before {
            idle += 1;
        }
    }
    Err(Errno::ENOTEMPTY)
}

/// Remove `name` in `parent`, `depth` folders below `top`; a folder at
/// [`DEEPEST`] is moved into `top`, to be removed from there.
fn emptied(
    top: BorrowedFd<'_>,
    parent: BorrowedFd<'_>,
    name: &OsStr,
    depth: usize,
    moved: &mut u64,
) -> Result<(), Errno> {
    match unlinkat(parent, name, UnlinkatFlags::NoRemoveDir) {
        Err(Errno::EPERM | Errno::EISDIR) => {}
        done => return done,
    }
    if depth >= DEEPEST {
        // A name nothing has; a bot may have taken some.
        for _ in 0..PASSES {
            *moved += 1;
            let up = OsString::from(format!(".forge-deep-{moved}"));
            match renameat(parent, name, top, up.as_os_str()) {
                Err(Errno::EEXIST | Errno::ENOTEMPTY) => {}
                done => return done,
            }
        }
        return Err(Errno::EEXIST);
    }
    let folder = inner(parent, name)?;
    for (inside, _) in names(folder.as_fd())? {
        emptied(top, folder.as_fd(), &inside, depth + 1, moved)?;
    }
    unlinkat(parent, name, UnlinkatFlags::RemoveDir)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing outside is reached through a link on the way, or inside.
    #[test]
    fn a_link_isnt_followed() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "outside/kept.txt", "x");
        forge_testkit::write(&base, "gone/a/b.txt", "x");
        std::os::unix::fs::symlink(base.join("outside"), base.join("gone/a/link")).unwrap();
        std::os::unix::fs::symlink(base.join("outside"), base.join("through")).unwrap();
        assert_eq!(folder(&base.join("through")).unwrap_err(), Errno::ENOTDIR);
        assert_eq!(
            folder(&base.join("gone/../outside")).unwrap_err(),
            Errno::EINVAL
        );
        let top = folder(&base).expect("opened");
        remove(top.as_fd(), OsStr::new("gone")).expect("removed");
        assert!(!base.join("gone").exists());
        assert!(base.join("outside/kept.txt").exists());
        remove(top.as_fd(), OsStr::new("through")).expect("removed");
        assert!(base.join("outside/kept.txt").exists());
        assert_eq!(
            read(top.as_fd(), OsStr::new("through")).unwrap_err(),
            Errno::ENOENT
        );
    }

    /// A path with a link above what it names removes nothing.
    #[test]
    fn nothing_is_removed_through_a_link_above() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "victim/run/kept", "x");
        std::os::unix::fs::symlink(base.join("victim"), base.join("a")).unwrap();
        assert_eq!(remove_at(&base.join("a/run")), Err(Errno::ENOTDIR));
        assert!(base.join("victim/run/kept").exists());
        remove_at(&base.join("victim/run")).expect("removed");
        assert!(!base.join("victim/run").exists());
    }

    /// A folder something keeps adding to isn't emptied forever: Forge
    /// gives up after a few passes.
    #[test]
    fn a_folder_kept_full_is_given_up() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "gone/a", "x");
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let writers: Vec<_> = (0..4)
            .map(|w| {
                let (stop, adding) = (std::sync::Arc::clone(&stop), base.join("gone"));
                std::thread::spawn(move || {
                    for n in 0u64.. {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let _ = std::fs::write(adding.join(format!("{w}-{n}")), "x");
                    }
                })
            })
            .collect();
        let (told, heard) = std::sync::mpsc::channel();
        let at = base.clone();
        std::thread::spawn(move || {
            let top = folder(&at).expect("opened");
            let _ = told.send(remove(top.as_fd(), OsStr::new("gone")));
        });
        let ended = heard.recv_timeout(std::time::Duration::from_secs(10));
        stop.store(true, Ordering::Relaxed);
        for writer in writers {
            writer.join().expect("stopped");
        }
        let _done_or_given_up = ended.expect("it gave up in time");
    }

    /// A tree deeper than Forge opens at once is removed all the same.
    #[test]
    fn a_deep_tree_is_removed() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        // Each folder made in the one above, a path too long to name.
        let mut at = folder(&base).expect("opened");
        let mut name = OsStr::new("gone");
        for _ in 0..(DEEPEST * PASSES * 2 + 3) {
            nix::sys::stat::mkdirat(at.as_fd(), name, Mode::S_IRWXU).expect("made");
            at = inner(at.as_fd(), name).expect("opened");
            name = OsStr::new("d");
        }
        let top = folder(&base).expect("opened");
        remove(top.as_fd(), OsStr::new("gone")).expect("removed");
        assert!(!base.join("gone").exists());
    }
}
