//! Reading a factory file the loader trusts no further than its size: a
//! plain file (a folder, a FIFO or a device could block the load or never
//! end), at most so many bytes, as text.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Why a factory file wasn't read.
#[derive(Debug, thiserror::Error)]
pub enum Unread {
    #[error("isn't a plain file")]
    NotAFile,
    #[error("is larger than {} KB", .0 / 1024)]
    TooBig(u64),
    #[error("isn't UTF-8 text")]
    NotText,
    #[error("can't be read: {0}")]
    Io(#[from] std::io::Error),
}

/// The text of the plain file at `path`, if it holds at most `max` bytes.
/// Whatever it grows to while being read, no more than `max + 1` bytes are
/// ever read.
pub fn read_text(path: &Path, max: u64) -> Result<String, Unread> {
    let bytes = read_bytes(path, max)?;
    String::from_utf8(bytes).map_err(|_not_utf8| Unread::NotText)
}

/// The bytes of the plain file at `path`, if it holds at most `max`.
pub fn read_bytes(path: &Path, max: u64) -> Result<Vec<u8>, Unread> {
    // Checked before opening: opening a FIFO waits for a writer. Whatever
    // is there by the time it's opened, `take` bounds what's read; only a
    // FIFO swapped in between the check and the open could still hold the
    // open, by someone who can already change the factory folder.
    if !std::fs::metadata(path)?.is_file() {
        return Err(Unread::NotAFile);
    }
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    let read = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if read > max {
        return Err(Unread::TooBig(max));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_plain_file_is_read_up_to_its_limit_and_refused_past_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("SKILL.md");
        std::fs::write(&path, "x".repeat(10)).unwrap();
        assert_eq!(read_text(&path, 10).unwrap(), "x".repeat(10));
        assert!(matches!(read_text(&path, 9), Err(Unread::TooBig(9))));
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(matches!(read_text(&path, 10), Err(Unread::NotText)));
        assert!(matches!(
            read_text(&dir.path().join("gone"), 10),
            Err(Unread::Io(_))
        ));
    }

    #[test]
    fn a_folder_or_a_fifo_is_refused_without_waiting_on_it() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(read_text(dir.path(), 10), Err(Unread::NotAFile)));
        let fifo = dir.path().join("SKILL.md");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        assert!(made.success());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(matches!(read_text(&fifo, 10), Err(Unread::NotAFile)));
        });
        let refused = rx.recv_timeout(Duration::from_secs(5));
        assert_eq!(refused, Ok(true), "a FIFO is refused at once");
    }
}
