//! Reading a file of a folder Forge owns, such as the factory folder
//! (spec §8.6: paths are checked on disk). Only a plain file is read, never
//! through a link at its end and never where a link on the way leads out of
//! the folder, and never more than a limit: a pipe would wait forever, and
//! a link could show a bot, or a write, a file elsewhere. What's in such a
//! folder is changed by [`folder`].

pub mod folder;

use crate::platform::realpath;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Why a file wasn't read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("there's no such file")]
    NotFound,
    /// A link, a folder, a pipe or a device, or a file reached through a
    /// link that leads out of the folder.
    #[error("it isn't a plain file in the folder")]
    NotPlain,
    #[error("it's larger than {} KB", .0 / 1024)]
    TooBig(u64),
    #[error("{0}")]
    Io(#[from] io::Error),
}

/// The text of the file `rel` in `root`, if it's a plain file really
/// inside `root` and no larger than `max` bytes.
pub fn read(root: &Path, rel: &str, max: u64) -> Result<String, ReadError> {
    text(open(root, rel)?, max)
}

/// [`read`], for a file that [`open_unlinked`] opens.
pub fn read_unlinked(root: &Path, rel: &str, max: u64) -> Result<String, ReadError> {
    text(open_unlinked(root, rel)?, max)
}

fn text(file: File, max: u64) -> Result<String, ReadError> {
    if file.metadata()?.len() > max {
        return Err(ReadError::TooBig(max));
    }
    let mut text = String::new();
    file.take(max).read_to_string(&mut text)?;
    Ok(text)
}

/// The file `rel` in `root`, open to read, if it's a plain file really
/// inside `root`: checked on the open file, so nothing swapped in after the
/// check is read.
pub fn open(root: &Path, rel: &str) -> Result<File, ReadError> {
    let file = held(root, &root.join(rel))?;
    if !file.metadata()?.is_file() {
        return Err(ReadError::NotPlain);
    }
    Ok(file)
}

/// [`open`], for a file whose name says what it is: no part of `rel` is a
/// link, not even to a folder inside `root`, which would show a file under
/// another's name. A name in other letters than the disk has it (`A.md` for
/// `a.md`) is refused too.
pub fn open_unlinked(root: &Path, rel: &str) -> Result<File, ReadError> {
    let file = open(root, rel)?;
    if realpath::of(&file)? != real(root)?.join(rel) {
        return Err(ReadError::NotPlain);
    }
    Ok(file)
}

/// The file or folder at `path`, open to read, if where it really is, asked
/// of the open one, is inside `root`.
fn held(root: &Path, path: &Path) -> Result<File, ReadError> {
    let file = match realpath::open_read(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ReadError::NotFound),
        // A link (`O_NOFOLLOW` fails with ELOOP), a pipe or a device.
        Err(e)
            if e.raw_os_error() == Some(nix::errno::Errno::ELOOP as i32)
                || e.kind() == io::ErrorKind::InvalidInput =>
        {
            return Err(ReadError::NotPlain);
        }
        Err(e) => return Err(e.into()),
    };
    if !realpath::of(&file)?.starts_with(real(root)?) {
        return Err(ReadError::NotPlain);
    }
    Ok(file)
}

/// The real path of a folder.
fn real(folder: &Path) -> io::Result<PathBuf> {
    realpath::of(&realpath::open_read(folder)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn only_a_plain_file_inside_the_folder_and_under_the_limit_is_read() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("skills")).unwrap();
        std::fs::write(root.path().join("skills/a.md"), "plain").unwrap();
        std::fs::write(outside.path().join("b.md"), "outside").unwrap();
        symlink(
            outside.path().join("b.md"),
            root.path().join("skills/link.md"),
        )
        .unwrap();
        symlink(
            root.path().join("skills/a.md"),
            root.path().join("skills/near.md"),
        )
        .unwrap();
        symlink(outside.path(), root.path().join("away")).unwrap();
        nix::unistd::mkfifo(&root.path().join("pipe"), nix::sys::stat::Mode::S_IRWXU).unwrap();

        assert_eq!(read(root.path(), "skills/a.md", 64).unwrap(), "plain");
        for (rel, why) in [
            ("skills/link.md", "it isn't a plain file in the folder"),
            ("skills/near.md", "it isn't a plain file in the folder"),
            ("away/b.md", "it isn't a plain file in the folder"),
            ("skills", "it isn't a plain file in the folder"),
            ("pipe", "it isn't a plain file in the folder"),
            ("skills/none.md", "there's no such file"),
        ] {
            let refused = read(root.path(), rel, 64).unwrap_err();
            assert_eq!(refused.to_string(), why, "{rel}");
        }
        assert!(matches!(
            read(root.path(), "skills/a.md", 3),
            Err(ReadError::TooBig(3))
        ));
    }

    #[test]
    fn an_unlinked_file_has_no_link_on_the_way_either() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        forge_testkit::write(root, "skills/deep/a.md", "plain");
        symlink("skills", root.join("near")).unwrap();
        symlink("deep", root.join("skills/also")).unwrap();

        let unlinked = |rel| read_unlinked(root, rel, 64);
        for rel in ["skills/deep/a.md", "skills/./deep/a.md"] {
            assert_eq!(unlinked(rel).unwrap(), "plain", "{rel}");
        }
        for rel in [
            "near/deep/a.md",
            "skills/also/a.md",
            "skills/../near/deep/a.md",
        ] {
            assert_eq!(read(root, rel, 64).unwrap(), "plain", "{rel}");
            let refused = unlinked(rel);
            assert!(matches!(refused, Err(ReadError::NotPlain)), "{rel}");
        }
        // Whether or not the disk tells the two apart.
        unlinked("skills/deep/A.md").unwrap_err();
        assert!(matches!(
            unlinked("skills/deep/none.md"),
            Err(ReadError::NotFound)
        ));
        assert!(matches!(
            read_unlinked(root, "skills/deep/a.md", 3),
            Err(ReadError::TooBig(3))
        ));
    }
}
