//! Where forged keeps its files (spec §14.4).
//!
//! On macOS: `~/Library/Application Support/forge/`. Elsewhere (CI, Linux
//! development): `$XDG_DATA_HOME/forge` or `~/.local/share/forge`.
//! `FORGE_HOME` overrides both, which tests and a second dev daemon use.

use std::path::PathBuf;

pub const SOCKET_FILE: &str = "forged.sock";

/// Locked by the forged that serves the data folder for as long as it runs.
pub const LOCK_FILE: &str = "forged.lock";

pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FORGE_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = home();
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/forge")
    } else if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(xdg).join("forge")
    } else {
        home.join(".local/share/forge")
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

pub fn socket_path() -> PathBuf {
    data_dir().join(SOCKET_FILE)
}

pub fn log_dir() -> PathBuf {
    if std::env::var_os("FORGE_HOME").is_none() && cfg!(target_os = "macos") {
        let home = home();
        home.join("Library/Logs/forge")
    } else {
        data_dir().join("logs")
    }
}

/// What forged writes to stderr, which whoever starts it sends there.
pub fn log_file() -> PathBuf {
    log_dir().join("forged.log")
}
