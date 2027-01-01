//! Exclusive moves relative to an opened parent. Never replace a destination,
//! including an empty directory created after the caller's last check.

use std::io;
use std::os::fd::AsFd;
use std::path::Path;

pub fn exclusive(parent: impl AsFd, old: &Path, new: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use rustix::fs::{RenameFlags, renameat_with};
        renameat_with(&parent, old, &parent, new, RenameFlags::NOREPLACE)?;
        nix::unistd::fsync(&parent)?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        use nix::fcntl::{RenameFlags, renameat2};
        renameat2(&parent, old, &parent, new, RenameFlags::RENAME_NOREPLACE)?;
        nix::unistd::fsync(&parent)?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (parent, old, new);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "exclusive rename is unsupported",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_intervening_pin_file_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let parent = std::fs::File::open(dir.path()).unwrap();
        std::fs::write(dir.path().join("old"), "original pin").unwrap();
        assert!(!dir.path().join("new").exists());
        std::fs::write(dir.path().join("new"), "intervening pin").unwrap();
        assert_eq!(
            exclusive(&parent, Path::new("old"), Path::new("new"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("new")).unwrap(),
            "intervening pin"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("old")).unwrap(),
            "original pin"
        );
    }

    #[test]
    fn intervening_empty_directory_file_and_link_are_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let parent = std::fs::File::open(dir.path()).unwrap();
        std::fs::create_dir(dir.path().join("old")).unwrap();
        assert!(!dir.path().join("new").exists());
        std::fs::create_dir(dir.path().join("new")).unwrap();
        let moved = || exclusive(&parent, Path::new("old"), Path::new("new"));
        assert_eq!(moved().unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(dir.path().join("old").is_dir());
        std::fs::remove_dir(dir.path().join("new")).unwrap();
        std::fs::write(dir.path().join("new"), "another identity").unwrap();
        assert!(moved().is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("new")).unwrap(),
            "another identity"
        );
        std::fs::remove_file(dir.path().join("new")).unwrap();
        std::os::unix::fs::symlink("old", dir.path().join("new")).unwrap();
        assert!(moved().is_err());
        assert!(
            dir.path()
                .join("new")
                .symlink_metadata()
                .unwrap()
                .is_symlink()
        );
        std::fs::remove_file(dir.path().join("new")).unwrap();
        moved().unwrap();
        assert!(!dir.path().join("old").exists());
        assert!(dir.path().join("new").is_dir());
    }
}
