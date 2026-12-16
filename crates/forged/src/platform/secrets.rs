//! Secrets (spec §16.2), kept by forged and never shown.
//!
//! Your installed Forge keeps them in the macOS Keychain under the service
//! `forge`. A daemon with a home of its own (`FORGE_HOME`: a development
//! daemon, a test) keeps them in files in that home that only you can read,
//! so it never reads or changes your Keychain; so does forged off macOS.
//!
//! Values never leave forged: not into model context, chat, logs or replies.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Every secret value forged has read or stored since it started. Secrets
/// belong to the process, not to one factory, so this is too; redaction
/// reads it (spec §16.2).
static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The set, even if a thread panicked holding it: an insert either happened
/// or didn't, so it's whole, and redaction must never see it empty.
fn seen_set() -> std::sync::MutexGuard<'static, BTreeSet<String>> {
    SEEN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Redact `value` from now on, like the secrets forged keeps: for values
/// kept inside another (an MCP server's connection).
pub fn remember(value: &str) {
    seen_set().insert(value.trim().to_string());
}

/// The secret values forged has read or stored, for redaction.
pub fn seen() -> Vec<String> {
    seen_set().iter().cloned().collect()
}

/// The Keychain service your installed Forge keeps its secrets under.
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "the Keychain exists only on macOS")
)]
const SERVICE: &str = "forge";

/// The folder in a daemon's home its secret files are kept in.
const FILES_DIR: &str = "secrets";

/// Where a daemon keeps secret values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Store {
    /// The macOS Keychain, service `forge`: your installed Forge's.
    Keychain,
    /// Files only you can read, in this folder.
    Files(PathBuf),
}

/// A secret that couldn't be read, stored or removed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("secret names use letters, digits, '-', '_', '.' and '/' between parts")]
    BadName,
    #[error("the value is empty")]
    Empty,
    #[error("the Keychain refused: {0}")]
    Keychain(String),
    #[error("the secret's file: {0}")]
    File(#[from] std::io::Error),
}

impl Store {
    /// Your installed Forge's store, its home `home`: the Keychain on
    /// macOS, files elsewhere.
    pub fn installed(home: &Path) -> Self {
        if cfg!(target_os = "macos") {
            Self::Keychain
        } else {
            Self::files(home)
        }
    }

    /// The store of a daemon with a home of its own: files in `home`.
    pub fn files(home: &Path) -> Self {
        Self::Files(home.join(FILES_DIR))
    }

    /// `keychain` or `file`, as `secret.*` replies say where it's kept.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Keychain => "keychain",
            Self::Files(_) => "file",
        }
    }

    /// The value kept under `account`, if one is.
    pub fn get(&self, account: &str) -> Result<Option<String>, StoreError> {
        check(account)?;
        let found = match self {
            Self::Keychain => keychain::get(account)?,
            Self::Files(dir) => files::get(dir, account)?,
        };
        if let Some(value) = &found {
            remember(value);
        }
        Ok(found)
    }

    /// Keep `value` under `account`, trimmed, replacing what was there.
    pub fn set(&self, account: &str, value: &str) -> Result<(), StoreError> {
        check(account)?;
        let value = value.trim();
        if value.is_empty() {
            return Err(StoreError::Empty);
        }
        remember(value);
        match self {
            Self::Keychain => keychain::set(account, value),
            Self::Files(dir) => files::set(dir, account, value),
        }
    }

    /// Remove what's kept under `account`; nothing there is fine.
    pub fn delete(&self, account: &str) -> Result<(), StoreError> {
        check(account)?;
        match self {
            Self::Keychain => keychain::delete(account),
            Self::Files(dir) => files::delete(dir, account),
        }
    }
}

/// An account is parts joined by `/`, each of letters, digits, `-`, `_`
/// and `.` and none of them `.` or `..`, so a file store's path stays in
/// its folder.
fn check(account: &str) -> Result<(), StoreError> {
    let part = |p: &str| {
        !p.is_empty()
            && p != "."
            && p != ".."
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if account.len() <= 200 && account.split('/').all(part) {
        Ok(())
    } else {
        Err(StoreError::BadName)
    }
}

#[cfg(target_os = "macos")]
mod keychain {
    use super::{SERVICE, StoreError};
    use security_framework::passwords;

    /// `errSecItemNotFound`.
    const NOT_FOUND: i32 = -25300;

    pub fn get(account: &str) -> Result<Option<String>, StoreError> {
        match passwords::get_generic_password(SERVICE, account) {
            Ok(bytes) => Ok(String::from_utf8(bytes).ok()),
            Err(e) if e.code() == NOT_FOUND => Ok(None),
            Err(e) => Err(StoreError::Keychain(e.to_string())),
        }
    }

    pub fn set(account: &str, value: &str) -> Result<(), StoreError> {
        passwords::set_generic_password(SERVICE, account, value.as_bytes())
            .map_err(|e| StoreError::Keychain(e.to_string()))
    }

    pub fn delete(account: &str) -> Result<(), StoreError> {
        match passwords::delete_generic_password(SERVICE, account) {
            Err(e) if e.code() != NOT_FOUND => Err(StoreError::Keychain(e.to_string())),
            _ => Ok(()),
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod keychain {
    use super::StoreError;

    fn none() -> StoreError {
        StoreError::Keychain("there is no Keychain here".into())
    }

    pub fn get(_account: &str) -> Result<Option<String>, StoreError> {
        Err(none())
    }

    pub fn set(_account: &str, _value: &str) -> Result<(), StoreError> {
        Err(none())
    }

    pub fn delete(_account: &str) -> Result<(), StoreError> {
        Err(none())
    }
}

mod files {
    use super::StoreError;
    use std::io::{ErrorKind, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::Path;

    pub fn get(dir: &Path, account: &str) -> Result<Option<String>, StoreError> {
        match std::fs::read_to_string(dir.join(account)) {
            Ok(v) => Ok(Some(v.trim().to_string())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn set(dir: &Path, account: &str, value: &str) -> Result<(), StoreError> {
        let path = dir.join(account);
        crate::platform::lock::create_private_dir(dir)?;
        if let Some(folder) = path.parent() {
            crate::platform::lock::create_private_dir(folder)?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(value.as_bytes())?;
        Ok(())
    }

    pub fn delete(dir: &Path, account: &str) -> Result<(), StoreError> {
        match std::fs::remove_file(dir.join(account)) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_daemon_with_a_home_of_its_own_never_uses_the_keychain() {
        let home = Path::new("/tmp/forge-dev-home");
        let files = Store::Files(home.join("secrets"));
        assert_eq!(Store::files(home), files);
        assert_eq!(
            crate::DaemonConfig::in_dir(home.to_path_buf()).secrets,
            files,
            "a test's daemon"
        );
        let installed = Store::installed(home);
        if cfg!(target_os = "macos") {
            assert_eq!(installed, Store::Keychain);
        } else {
            assert_eq!(installed, files);
        }
    }

    #[test]
    fn a_file_store_keeps_each_value_private_and_inside_its_folder() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let store = Store::files(home.path());
        assert_eq!(store.get("acme/STRIPE_TEST_KEY").unwrap(), None);
        store.set("acme/STRIPE_TEST_KEY", " sk_test_1\n").unwrap();
        assert_eq!(
            store.get("acme/STRIPE_TEST_KEY").unwrap().as_deref(),
            Some("sk_test_1")
        );
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            mode(&home.path().join("secrets/acme/STRIPE_TEST_KEY")),
            0o600
        );
        assert_eq!(mode(&home.path().join("secrets/acme")), 0o700);
        assert!(seen().contains(&"sk_test_1".to_string()));
        store.delete("acme/STRIPE_TEST_KEY").unwrap();
        store.delete("acme/STRIPE_TEST_KEY").unwrap();
        assert_eq!(store.get("acme/STRIPE_TEST_KEY").unwrap(), None);
        for bad in [
            "",
            "../x",
            "acme/../x",
            "acme//x",
            "/x",
            "a/./x",
            "a b",
            "ä",
        ] {
            assert!(
                matches!(store.set(bad, "v"), Err(StoreError::BadName)),
                "{bad:?}"
            );
            assert!(
                matches!(store.get(bad), Err(StoreError::BadName)),
                "{bad:?}"
            );
        }
        assert!(matches!(store.set("acme/X", "  "), Err(StoreError::Empty)));
        assert!(!home.path().join("x").exists());
    }

    #[test]
    fn redaction_still_sees_every_secret_after_a_panic_holding_the_set() {
        remember("seen-before-the-panic");
        let panicked = std::thread::spawn(|| {
            let _held = seen_set();
            panic!("a panic while holding the set");
        })
        .join();
        assert!(panicked.is_err());
        remember("seen-after-the-panic");
        let seen = seen();
        assert!(seen.contains(&"seen-before-the-panic".to_string()));
        assert!(seen.contains(&"seen-after-the-panic".to_string()));
    }
}
