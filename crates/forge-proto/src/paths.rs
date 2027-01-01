//! Where forged keeps its files (spec §14.4).
//!
//! On macOS: `~/Library/Application Support/forge/`. Elsewhere (CI, Linux
//! development): `$XDG_DATA_HOME/forge` or `~/.local/share/forge`.
//! `FORGE_HOME` overrides both, which tests and a second dev daemon use.

use std::ffi::OsString;
use std::path::PathBuf;

pub const SOCKET_FILE: &str = "forged.sock";

/// Locked by the forged that serves the data folder for as long as it runs.
pub const LOCK_FILE: &str = "forged.lock";

/// The folder in the data folder with the copies you opened from an older
/// `forge`, which had screens.
///
/// Nothing is put there now, but it may still be there, and a bot's
/// sandboxed commands reach nothing in it (spec §8.6).
pub const OPENED_FOLDER: &str = "opened";

pub fn data_dir() -> PathBuf {
    Said::read().data_dir()
}

pub fn socket_path() -> PathBuf {
    data_dir().join(SOCKET_FILE)
}

pub fn log_dir() -> PathBuf {
    Said::read().log_dir()
}

/// What the environment says about where Forge keeps things. A variable
/// set to nothing says nothing: `FORGE_HOME=` is no folder, and read as
/// one it would be whichever folder the program was started in.
struct Said {
    forge_home: Option<OsString>,
    xdg_data_home: Option<OsString>,
    home: Option<OsString>,
}

impl Said {
    fn read() -> Self {
        Self {
            forge_home: std::env::var_os("FORGE_HOME"),
            xdg_data_home: std::env::var_os("XDG_DATA_HOME"),
            home: std::env::var_os("HOME"),
        }
    }

    fn forge_home(&self) -> Option<PathBuf> {
        let dir = self.forge_home.as_ref().filter(|v| !v.is_empty());
        dir.map(PathBuf::from)
    }

    fn home(&self) -> PathBuf {
        self.home
            .as_ref()
            .map_or_else(|| PathBuf::from("."), PathBuf::from)
    }

    fn data_dir(&self) -> PathBuf {
        if let Some(dir) = self.forge_home() {
            return dir;
        }
        let xdg = self.xdg_data_home.as_ref().filter(|v| !v.is_empty());
        if cfg!(target_os = "macos") {
            self.home().join("Library/Application Support/forge")
        } else if let Some(xdg) = xdg {
            PathBuf::from(xdg).join("forge")
        } else {
            self.home().join(".local/share/forge")
        }
    }

    fn log_dir(&self) -> PathBuf {
        if self.forge_home().is_none() && cfg!(target_os = "macos") {
            self.home().join("Library/Logs/forge")
        } else {
            self.data_dir().join("logs")
        }
    }
}

/// What forged writes to stderr, which whoever starts it sends there.
pub fn log_file() -> PathBuf {
    log_dir().join("forged.log")
}

#[cfg(test)]
mod tests {
    use super::Said;
    use std::path::Path;

    fn said(forge_home: Option<&str>) -> Said {
        Said {
            forge_home: forge_home.map(Into::into),
            xdg_data_home: None,
            home: Some("/Users/you".into()),
        }
    }

    #[test]
    fn forge_home_holds_the_data_and_the_logs() {
        let said = said(Some("/tmp/forge-dev-home"));
        assert_eq!(said.data_dir(), Path::new("/tmp/forge-dev-home"));
        assert_eq!(said.log_dir(), Path::new("/tmp/forge-dev-home/logs"));
    }

    /// Set to nothing, it names no folder: the data and the logs are where
    /// they are without it, both of them, and neither in the folder the
    /// program was started in.
    #[test]
    fn a_forge_home_set_to_nothing_is_one_not_set() {
        let (empty, unset) = (said(Some("")), said(None));
        assert_eq!(empty.data_dir(), unset.data_dir());
        assert_eq!(empty.log_dir(), unset.log_dir());
        assert!(unset.data_dir().is_absolute() && unset.log_dir().is_absolute());
        assert!(unset.data_dir().starts_with("/Users/you"));
    }
}
