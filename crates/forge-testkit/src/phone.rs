//! Fixtures the iPhone app's Swift tests read (docs/spec-ios.md §8.9).
//!
//! The app ports some of Forge's functions. A Rust test beside each one
//! writes what it gives here, and a Swift test gives the same to the port,
//! so the two can't drift unseen.

use serde_json::Value;
use std::fs;
use std::path::Path;

/// Fails unless the fixture `file` holds `now`. With
/// `FORGE_WRITE_FIXTURES=1` it writes the file anew instead.
pub fn fixture(file: &Path, now: &Value) {
    if std::env::var_os("FORGE_WRITE_FIXTURES").is_some_and(|set| set == "1") {
        let mut text = serde_json::to_string_pretty(now).expect("JSON");
        text.push('\n');
        fs::create_dir_all(file.parent().expect("a folder")).expect("create dirs");
        fs::write(file, text).expect("write fixture");
        return;
    }
    let text = fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let kept: Value = serde_json::from_str(&text).expect("the fixture is JSON");
    assert_eq!(
        &kept,
        now,
        "{} is behind; write it with FORGE_WRITE_FIXTURES=1 and port the change to apps/ios",
        file.display()
    );
}
