//! Opening files without following a final symlink, and asking the kernel
//! where an open file really is (spec §8.6: paths are checked on disk).
//!
//! Checking a path string before opening it can be raced or fooled (case,
//! symlinks, Unicode the file system ignores). Asking after opening can't:
//! the answer is the file the descriptor refers to.

use nix::errno::Errno;
use nix::fcntl::{OFlag, openat};
use nix::sys::stat::Mode;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::BorrowedFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The real, absolute path of an open file or directory.
#[cfg(target_os = "macos")]
pub fn of(file: &File) -> io::Result<PathBuf> {
    let mut path = PathBuf::new();
    nix::fcntl::fcntl(file, nix::fcntl::FcntlArg::F_GETPATH(&mut path)).map_err(io::Error::from)?;
    Ok(path)
}

/// The real, absolute path of an open file or directory.
#[cfg(not(target_os = "macos"))]
pub fn of(file: &File) -> io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// Never through a final symlink, and never waiting: opening a pipe for
/// reading would wait for a writer forever, out of reach of a run's stop.
fn flags() -> i32 {
    (OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK).bits()
}

/// A file or folder opened without waiting is usable only if it is one:
/// a pipe, socket or device is refused (`ErrorKind::InvalidInput`). The
/// file then blocks as usual.
fn plain(file: File) -> io::Result<File> {
    use nix::fcntl::{FcntlArg, fcntl};
    let kind = file.metadata()?.file_type();
    if !(kind.is_file() || kind.is_dir()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a file or folder",
        ));
    }
    let flags = OFlag::from_bits_truncate(fcntl(&file, FcntlArg::F_GETFL)?);
    fcntl(&file, FcntlArg::F_SETFL(flags - OFlag::O_NONBLOCK))?;
    Ok(file)
}

/// Open an existing file or directory for reading. A symlink as the last
/// component is refused (the error kind is `FilesystemLoop` or similar);
/// symlinks earlier in the path are resolved and show in [`of`].
pub fn open_read(path: &Path) -> io::Result<File> {
    plain(
        OpenOptions::new()
            .read(true)
            .custom_flags(flags())
            .open(path)?,
    )
}

/// Open the file `name` in the folder `parent` for reading and writing, and
/// whether this made it (mode 0644 before umask). Nothing is truncated: the
/// caller checks where the file really is, and what it holds, before
/// changing it. A symlink is refused.
pub fn open_rw_in(parent: BorrowedFd<'_>, name: &OsStr) -> io::Result<(File, bool)> {
    let flags = OFlag::from_bits_retain(flags()) | OFlag::O_RDWR | OFlag::O_CLOEXEC;
    let new = flags | OFlag::O_CREAT | OFlag::O_EXCL;
    let (file, made) = match openat(parent, name, new, Mode::from_bits_truncate(0o644)) {
        Err(Errno::EEXIST) => (openat(parent, name, flags, Mode::empty())?, false),
        opened => (opened?, true),
    };
    Ok((plain(file.into())?, made))
}

/// Open a file that's there for reading and writing, never making one.
/// Otherwise as [`open_rw_in`].
pub fn open_existing_rw(path: &Path) -> io::Result<File> {
    plain(
        OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(flags())
            .open(path)?,
    )
}

/// Make every write to `file` go to its end (`O_APPEND`), as `>>` does.
pub fn set_append(file: &File) -> io::Result<()> {
    use nix::fcntl::{FcntlArg, fcntl};
    let flags = OFlag::from_bits_truncate(fcntl(file, FcntlArg::F_GETFL)?);
    fcntl(file, FcntlArg::F_SETFL(flags | OFlag::O_APPEND))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsFd;

    /// The file at `path` opened to write it.
    fn open_rw(path: &Path) -> io::Result<(File, bool)> {
        let folder = File::open(path.parent().unwrap())?;
        open_rw_in(folder.as_fd(), path.file_name().unwrap())
    }

    #[test]
    fn reports_where_a_file_really_is() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap();
        std::fs::create_dir(real.join("sub")).unwrap();
        std::fs::write(real.join("sub/a.txt"), "x").unwrap();
        std::os::unix::fs::symlink(real.join("sub"), real.join("link")).unwrap();

        let file = open_read(&real.join("link/a.txt")).unwrap();
        assert_eq!(of(&file).unwrap(), real.join("sub/a.txt"));
        let dir_handle = open_read(&real.join("sub")).unwrap();
        assert_eq!(of(&dir_handle).unwrap(), real.join("sub"));
    }

    #[test]
    fn refuses_a_symlink_as_the_last_component() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap();
        std::fs::write(real.join("target.txt"), "x").unwrap();
        std::os::unix::fs::symlink(real.join("target.txt"), real.join("alias.txt")).unwrap();
        open_read(&real.join("alias.txt")).unwrap_err();
        open_rw(&real.join("alias.txt")).unwrap_err();
        assert_eq!(
            std::fs::read_to_string(real.join("target.txt")).unwrap(),
            "x"
        );
    }

    #[test]
    fn a_pipe_is_refused_without_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let pipe = dir.path().join("out.pipe");
        nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).unwrap();
        for opened in [open_read(&pipe), open_rw(&pipe).map(|(file, _)| file)] {
            assert_eq!(
                opened.unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "refused, not waited on"
            );
        }
    }

    #[test]
    fn opening_for_writing_keeps_the_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        assert!(open_rw(&path).unwrap().1, "made");
        std::fs::write(&path, "keep").unwrap();
        assert!(!open_rw(&path).unwrap().1, "there already");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep");
    }
}
