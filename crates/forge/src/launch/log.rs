//! Why forged didn't come up, from its log: it says so on its way out, to
//! nobody who's looking.

use forge::text::clean;
use forge_proto::paths;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// How many lines of its last words are shown.
const LINES: usize = 12;

/// forged's log from here on.
pub struct Since {
    log: PathBuf,
    from: u64,
}

impl Since {
    /// From now on.
    pub fn now() -> Self {
        Self::end_of(paths::log_dir().join("forged.log"))
    }

    fn end_of(log: PathBuf) -> Self {
        let from = std::fs::metadata(&log).map_or(0, |file| file.len());
        Self { log, from }
    }

    pub fn path(&self) -> &Path {
        &self.log
    }

    /// The error forged ended with, if it did: its last `Error:` and what
    /// follows it, a line each.
    pub fn error(&self) -> Option<String> {
        let mut file = std::fs::File::open(&self.log).ok()?;
        // Shorter than it was, it was put aside for a new one.
        let from = if file.metadata().ok()?.len() < self.from {
            0
        } else {
            self.from
        };
        file.seek(SeekFrom::Start(from)).ok()?;
        let mut said = Vec::new();
        file.read_to_end(&mut said).ok()?;
        let said = clean(&String::from_utf8_lossy(&said));
        let lines: Vec<&str> = said.lines().collect();
        let at = lines.iter().rposition(|l| l.starts_with("Error: "))?;
        let error: Vec<&str> = lines[at..]
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .take(LINES)
            .collect();
        Some(error.join("\n  "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_last_error_since_then_is_told_and_no_older_one() {
        let dir = tempfile::tempdir().expect("a folder");
        let log = dir.path().join("forged.log");
        assert_eq!(Since::end_of(log.clone()).error(), None, "no log");
        std::fs::write(&log, "Error: from yesterday\n").expect("written");
        let since = Since::end_of(log.clone());
        assert_eq!(since.error(), None);
        let said = "INFO forged is starting\nError: an attempt before\nINFO again\n\
            Error: can't open factory acme\n\nCaused by:\n    the database is \u{1b}[31mnewer\n";
        std::fs::write(&log, format!("Error: from yesterday\n{said}")).expect("written");
        let told = since.error().expect("an error");
        assert_eq!(
            told,
            "Error: can't open factory acme\n  Caused by:\n  the database is newer"
        );
        // Put aside for a new log meanwhile.
        std::fs::write(&log, "Error: new\n").expect("written");
        assert_eq!(since.error().as_deref(), Some("Error: new"));
    }
}
