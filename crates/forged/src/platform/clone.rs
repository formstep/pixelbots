//! A file or folder made again elsewhere on the same disk without copying a
//! byte (APFS's `clonefile`): it costs no space until either is changed.

use super::beneath;
use nix::errno::Errno;
use nix::fcntl::{OFlag, openat};
use nix::sys::stat::Mode;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;

/// Clone what's at `inside`, a path in the folder `from`, to the same path in
/// the folder `to`: a folder with all that's in it, and a link in it as the
/// link it is. Both `from` and `to` are absolute and have no link on the way,
/// and neither has `inside`: each folder is opened from the one above it
/// ([`beneath`]), so nothing outside is reached. `EEXIST` if it's there.
pub fn into(from: &Path, to: &Path, inside: &Path) -> Result<(), Errno> {
    let (Some(above), Some(name)) = (inside.parent(), inside.file_name()) else {
        return Err(Errno::EINVAL);
    };
    let parent = beneath::folder(&from.join(above))?;
    let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
    let found = openat(parent.as_fd(), name, flags, Mode::empty())?;
    cloned(&found, &beneath::made(to, above)?, Path::new(name))
}

#[cfg(target_os = "macos")]
fn cloned(from: &OwnedFd, to: &OwnedFd, name: &Path) -> Result<(), Errno> {
    use rustix::fs::{CloneFlags, fclonefileat};
    fclonefileat(from, to, name, CloneFlags::NOFOLLOW)
        .map_err(|e| Errno::from_raw(e.raw_os_error()))
}

#[cfg(not(target_os = "macos"))]
fn cloned(_from: &OwnedFd, _to: &OwnedFd, _name: &Path) -> Result<(), Errno> {
    Err(Errno::ENOTSUP)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn a_file_and_a_folder_are_cloned_and_nothing_a_link_leads_to() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "outside/secret.txt", "x");
        forge_testkit::write(&base, "from/.env", "KEY=1");
        forge_testkit::write(&base, "from/web/modules/a/b.js", "b");
        std::fs::create_dir(base.join("to")).unwrap();
        let link = |to: &str, at: &str| {
            std::os::unix::fs::symlink(base.join(to), base.join(at)).unwrap();
        };
        link("outside", "from/web/modules/out");
        link("outside", "from/through");
        link("outside/secret.txt", "from/linked");
        let clone = |inside: &str| into(&base.join("from"), &base.join("to"), Path::new(inside));

        clone(".env").expect("a file");
        clone("web/modules").expect("a folder, in one that's made");
        let read = |at: &str| std::fs::read_to_string(base.join(at)).unwrap();
        assert_eq!(read("to/.env"), "KEY=1");
        assert_eq!(read("to/web/modules/a/b.js"), "b");
        let inner = base.join("to/web/modules/out");
        assert!(inner.symlink_metadata().unwrap().is_symlink(), "as a link");

        // Changed there, it's as it was here.
        std::fs::write(base.join("to/.env"), "KEY=2").unwrap();
        assert_eq!(read("from/.env"), "KEY=1");

        assert_eq!(clone(".env"), Err(Errno::EEXIST));
        assert_eq!(clone("linked"), Err(Errno::ELOOP));
        assert_eq!(clone("through/secret.txt"), Err(Errno::ENOTDIR));
        assert_eq!(clone("../outside/secret.txt"), Err(Errno::EINVAL));
        assert_eq!(clone("nowhere"), Err(Errno::ENOENT));
        assert_eq!(std::fs::read_dir(base.join("to")).unwrap().count(), 2);
    }

    /// Where a folder of the copy is a link, nothing is made through it.
    #[test]
    fn nothing_is_made_through_a_link_in_the_copy() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "from/web/.env", "KEY=1");
        std::fs::create_dir_all(base.join("outside")).unwrap();
        std::fs::create_dir(base.join("to")).unwrap();
        std::os::unix::fs::symlink(base.join("outside"), base.join("to/web")).unwrap();
        into(&base.join("from"), &base.join("to"), Path::new("web/.env")).expect_err("a link");
        assert_eq!(std::fs::read_dir(base.join("outside")).unwrap().count(), 0);
    }
}
