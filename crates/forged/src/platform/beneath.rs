//! Files reached one opened folder at a time, none of them a link: what a
//! process a run left running can't lead elsewhere by swapping a folder
//! on the way for a link to another.

use nix::dir::{Dir, Type};
use nix::errno::Errno;
use nix::fcntl::{OFlag, open, openat};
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

/// Remove `name` in `parent`, and what's in it if it's a folder, each
/// folder opened from the one above it; a link is removed, not followed.
pub fn remove(parent: BorrowedFd<'_>, name: &OsStr) -> Result<(), Errno> {
    match unlinkat(parent, name, UnlinkatFlags::NoRemoveDir) {
        // A folder: macOS says `EPERM`.
        Err(Errno::EPERM | Errno::EISDIR) => {}
        done => return done,
    }
    let folder = inner(parent, name)?;
    for (inside, _) in names(folder.as_fd())? {
        remove(folder.as_fd(), &inside)?;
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
}
