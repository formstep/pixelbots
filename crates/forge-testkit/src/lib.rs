//! Test helpers shared by Forge's crates (spec §18).
//!
//! Today: factory fixtures, a fake GitHub ([`github`]), git as a test
//! runs it ([`git`]), the user guide's examples ([`guide`]), numbers for
//! tests that try many texts ([`random`]), what the factory page and the
//! lead's overview say alike ([`overview`]), Forge Relay in Rust
//! ([`relay`]) and one that reads only when it's asked to ([`held_relay`]),
//! a Mac's end and a phone for it ([`fake_mac`], [`fake_phone`]), a certificate nobody trusts ([`certificate`]) and the
//! fixtures the iPhone app reads ([`phone`]). Next: git fixtures and a
//! Sentry fake.
//! (The fake `claude` runs are forged's: `forge-fake-claude`.)

pub mod certificate;
pub mod fake_mac;
pub mod fake_phone;
pub mod git;
pub mod github;
pub mod guide;
pub mod held_relay;
pub mod overview;
pub mod phone;
pub mod random;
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

/// Each form of the last line the TUI adds to what you write under a page
/// (spec §17.3). The TUI writes them and forged knows them, each tested
/// against this list, since neither can see the other's code.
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
