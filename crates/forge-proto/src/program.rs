//! The file a program was started from, as it was then: how a client tells
//! whether the forged it talks to is the one it would start.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// A program's file, by where it is and what changes when it's replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramFile {
    /// Its whole path, links followed.
    pub path: String,
    pub bytes: u64,
    /// When it was last written, in milliseconds since 1970.
    pub modified_ms: u64,
}

impl ProgramFile {
    /// The one at `path` as it is now.
    pub fn at(path: &Path) -> std::io::Result<Self> {
        let path = path.canonicalize()?;
        let file = std::fs::metadata(&path)?;
        let modified = file.modified()?.duration_since(UNIX_EPOCH);
        Ok(Self {
            path: path.display().to_string(),
            bytes: file.len(),
            modified_ms: modified.map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            }),
        })
    }
}
