//! Test helpers shared by Forge's crates (spec §18).
//!
//! The factory, Git and text fixtures work on their own. The default
//! `servers` feature adds the fake GitHub, relay, Mac and phone.

#[cfg(feature = "servers")]
pub mod certificate;
#[cfg(feature = "servers")]
pub mod fake_mac;
#[cfg(feature = "servers")]
pub mod fake_phone;
pub mod git;
#[cfg(feature = "servers")]
pub mod github;
pub mod guide;
#[cfg(feature = "servers")]
pub mod held_relay;
pub mod overview;
pub mod phone;
pub mod random;
#[cfg(feature = "servers")]
pub mod relay;

use std::fs;
use std::path::Path;

pub const FORGE_TOML: &str = r#"[factory]
id = "test-factory"
name = "Test factory"
schema_version = 3

[defaults]
model = "fake"

[chat]
default_bot = "lead"
"#;

/// The bots in [`write_factory`]: id, name, instructions.
pub const BOTS: &[(&str, &str, &str)] = &[
    ("lead", "Lead", "Turn requests into clear cards."),
    ("developer", "Developer", "Write and fix code."),
];

/// Each form of the last line an app adds to what you write under a page
/// (spec §6.2), which forged knows as not yours. The iPhone app writes
/// `from factory`; the others are in what was written before.
pub const PAGE_LINES: [&str; 9] = [
    "from projects",
    "from projects · #61",
    "from projects · file 7",
    "from knowledge",
    "from factory",
    "from factory · runs",
    "from factory · run #152",
    "from factory · log",
    "from settings",
];

/// Write a small valid factory, two bots, into `dir`.
pub fn write_factory(dir: &Path) {
    write(dir, "forge.toml", FORGE_TOML);
    for (id, name, prompt) in BOTS {
        write(
            dir,
            &format!("bots/{id}/bot.toml"),
            &format!("[bot]\nid = \"{id}\"\nname = \"{name}\"\n"),
        );
        write(dir, &format!("bots/{id}/system.md"), prompt);
    }
}

/// A temporary directory holding [`write_factory`]'s factory.
pub fn temp_factory() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    write_factory(dir.path());
    dir
}

pub fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, text).expect("write fixture");
}
