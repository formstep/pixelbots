//! Secrets (spec §16.2), kept by forged and never shown.
//!
//! Your installed Forge keeps them in the macOS Keychain under the service
//! `forge`. A daemon with a home of its own (`FORGE_HOME`: a development
//! daemon, a test) keeps them in files in that home that only you can read,
//! so it never reads or changes your Keychain; so does forged off macOS.
//!
//! Values never leave forged: not into model context, chat, logs or replies.

use forge_core::redact::{MIN_LITERAL, Redactor};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The Keychain service your installed Forge keeps its secrets under.
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "the Keychain exists only on macOS")
)]
const SERVICE: &str = "forge";

/// The folder in a daemon's home its secret files are kept in.
const FILES_DIR: &str = "secrets";

/// Where a daemon keeps secret values, and every value it has read or
/// stored since it started, which redaction removes from what bots and
/// people see (spec §16.2).
#[derive(Clone)]
pub struct Store {
    place: Place,
    seen: Arc<Mutex<BTreeSet<String>>>,
    /// Held while a value is written or removed: see [`Store::set_if`].
    writing: Arc<Mutex<()>>,
}

/// Where values are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The macOS Keychain, service `forge`: your installed Forge's.
    Keychain,
    /// Files only you can read, in this folder.
    Files(PathBuf),
}

/// Where, never the values seen.
impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

/// Two stores are the same if they keep values in the same place.
impl PartialEq for Store {
    fn eq(&self, other: &Self) -> bool {
        self.place == other.place
    }
}

impl Eq for Store {}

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
            Self::at(Place::Keychain)
        } else {
            Self::files(home)
        }
    }

    /// The store of a daemon with a home of its own: files in `home`.
    pub fn files(home: &Path) -> Self {
        Self::at(Place::Files(home.join(FILES_DIR)))
    }

    fn at(place: Place) -> Self {
        Self {
            place,
            seen: Arc::default(),
            writing: Arc::default(),
        }
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    /// `keychain` or `file`, as `secret.*` replies say where it's kept.
    pub fn as_str(&self) -> &'static str {
        match self.place {
            Place::Keychain => "keychain",
            Place::Files(_) => "file",
        }
    }

    /// The set, even if a thread panicked holding it: an insert either
    /// happened or didn't, so it's whole, and redaction must never see it
    /// empty.
    fn seen_set(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Redact `value` from now on, like the secrets this store keeps: for
    /// values kept inside another (an MCP server's connection). Each line
    /// of a value of several (a key file's) is redacted on its own too, as
    /// long as it's long enough to tell from other text.
    pub fn remember(&self, value: &str) {
        let value = value.trim();
        let mut seen = self.seen_set();
        if value.contains('\n') {
            let lines = value.lines().map(str::trim);
            seen.extend(
                lines
                    .filter(|l| l.chars().count() >= MIN_LITERAL)
                    .map(str::to_string),
            );
        }
        seen.insert(value.to_string());
    }

    /// The secret values this store has read or stored, for redaction.
    pub fn seen(&self) -> Vec<String> {
        self.seen_set().iter().cloned().collect()
    }

    /// What takes out the values this store has read or stored, as they are
    /// or as they're quoted in a log, and anything shaped like a key.
    pub fn redactor(&self) -> Redactor {
        let mut values = self.seen();
        let quoted: Vec<String> = values
            .iter()
            .map(|value| format!("{value:?}"))
            .map(|quoted| quoted[1..quoted.len() - 1].to_string())
            .collect();
        values.extend(quoted);
        Redactor::new(values)
    }

    /// `text` without what [`Self::redactor`] takes out.
    pub fn redacted(&self, text: &str) -> String {
        self.redactor().redact(text).into_owned()
    }

    /// The value kept under `account`, if one is.
    pub fn get(&self, account: &str) -> Result<Option<String>, StoreError> {
        check(account)?;
        let found = match &self.place {
            Place::Keychain => keychain::get(account)?,
            Place::Files(dir) => files::get(dir, account)?,
        };
        if let Some(value) = &found {
            self.remember(value);
        }
        Ok(found)
    }

    /// Keep `value` under `account`, trimmed, replacing what was there.
    pub fn set(&self, account: &str, value: &str) -> Result<(), StoreError> {
        self.set_if(account, value, || Ok(true)).map(|_| ())
    }

    /// Replace what's kept under `account` with `value`, trimmed, if it's
    /// still what `was` there, and say whether it was: anything kept or
    /// deleted since stays as it is.
    pub fn replace(&self, account: &str, was: &str, value: &str) -> Result<bool, StoreError> {
        self.set_if(account, value, || {
            Ok(self.get(account)?.as_deref() == Some(was))
        })
    }

    /// Keep `value` under `account`, trimmed, if it's still `wanted`, and
    /// say whether it was. Nothing is written or deleted between the
    /// question and the write, so what's deleted meanwhile isn't put back.
    pub fn set_if(
        &self,
        account: &str,
        value: &str,
        wanted: impl FnOnce() -> Result<bool, StoreError>,
    ) -> Result<bool, StoreError> {
        check(account)?;
        let value = value.trim();
        if value.is_empty() {
            return Err(StoreError::Empty);
        }
        self.remember(value);
        let _writing = self.writing();
        if !wanted()? {
            return Ok(false);
        }
        self.put(account, value).map(|()| true)
    }

    fn writing(&self) -> MutexGuard<'_, ()> {
        self.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, account: &str, value: &str) -> Result<(), StoreError> {
        match &self.place {
            Place::Keychain => keychain::set(account, value),
            Place::Files(dir) => files::set(dir, account, value),
        }
    }

    /// Remove what's kept under `account`; nothing there is fine.
    pub fn delete(&self, account: &str) -> Result<(), StoreError> {
        check(account)?;
        let _writing = self.writing();
        self.remove(account)
    }

    /// Remove what's kept under `account` if it's still what `was` there:
    /// anything kept since stays.
    pub fn delete_if(&self, account: &str, was: &str) -> Result<(), StoreError> {
        let _writing = self.writing();
        if self.get(account)?.as_deref() == Some(was) {
            self.remove(account)?;
        }
        Ok(())
    }

    fn remove(&self, account: &str) -> Result<(), StoreError> {
        match &self.place {
            Place::Keychain => keychain::delete(account),
            Place::Files(dir) => files::delete(dir, account),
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
        let files = Place::Files(home.join("secrets"));
        assert_eq!(Store::files(home).place(), &files);
        assert_eq!(
            crate::DaemonConfig::in_dir(home.to_path_buf())
                .secrets
                .place(),
            &files,
            "a test's daemon"
        );
        let installed = Store::installed(home);
        if cfg!(target_os = "macos") {
            assert_eq!(installed.place(), &Place::Keychain);
        } else {
            assert_eq!(installed.place(), &files);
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
        assert!(store.seen().contains(&"sk_test_1".to_string()));
        assert!(
            Store::files(home.path()).seen().is_empty(),
            "each store has its own"
        );
        assert!(!format!("{store:?}").contains("sk_test_1"), "never printed");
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
    fn a_value_is_replaced_or_removed_only_while_its_the_one_read() {
        let home = tempfile::tempdir().expect("a home");
        let store = Store::files(home.path());
        // Beside one that is: its folder is there.
        store.set("acme/mcp/other", "other-value").expect("set");
        assert!(
            !store
                .replace("acme/mcp/docs", "first-value", "second-value")
                .expect("replace")
        );
        assert_eq!(store.get("acme/mcp/docs").expect("get"), None, "none made");
        store.set("acme/mcp/docs", "newer-value").expect("set");
        assert!(
            !store
                .replace("acme/mcp/docs", "first-value", "second-value")
                .expect("replace")
        );
        store
            .delete_if("acme/mcp/docs", "first-value")
            .expect("delete");
        assert_eq!(
            store.get("acme/mcp/docs").expect("get").as_deref(),
            Some("newer-value"),
            "kept since it was read"
        );
        store.set("acme/mcp/docs", "first-value").expect("set");
        assert!(
            store
                .replace("acme/mcp/docs", "first-value", " second-value\n")
                .expect("replace")
        );
        assert_eq!(
            store.get("acme/mcp/docs").expect("get").as_deref(),
            Some("second-value")
        );
        assert!(matches!(
            store.replace("acme/mcp/docs", "second-value", "  "),
            Err(StoreError::Empty)
        ));
        store
            .replace("../out", "was-there", "a-value-here")
            .expect_err("a bad name");
        store
            .delete_if("../out", "was-there")
            .expect_err("a bad name");
        store
            .delete_if("acme/mcp/docs", "second-value")
            .expect("delete");
        assert_eq!(store.get("acme/mcp/docs").expect("get"), None);
    }

    /// A refresh of a sign-in as `/disconnect` forgets it: whichever comes
    /// first, nothing is kept after both.
    #[test]
    fn a_value_replaced_as_its_deleted_isnt_put_back() {
        let home = tempfile::tempdir().expect("a home");
        let store = Store::files(home.path());
        for round in 0..500 {
            store.set("acme/mcp/docs", "first-value").expect("set");
            let both = std::sync::Barrier::new(2);
            std::thread::scope(|s| {
                s.spawn(|| {
                    both.wait();
                    store
                        .replace("acme/mcp/docs", "first-value", "second-value")
                        .expect("replace")
                });
                both.wait();
                store.delete("acme/mcp/docs").expect("delete");
            });
            let kept = store.get("acme/mcp/docs").expect("get");
            assert_eq!(kept, None, "put back in round {round}");
        }
    }

    #[test]
    fn redaction_still_sees_every_secret_after_a_panic_holding_the_set() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::files(home.path());
        store.remember("seen-before-the-panic");
        let holder = store.clone();
        let panicked = std::thread::spawn(move || {
            let _held = holder.seen_set();
            panic!("a panic while holding the set");
        })
        .join();
        assert!(panicked.is_err());
        store.remember("seen-after-the-panic");
        let seen = store.seen();
        assert!(seen.contains(&"seen-before-the-panic".to_string()));
        assert!(seen.contains(&"seen-after-the-panic".to_string()));
    }

    #[test]
    fn each_long_line_of_a_value_of_several_is_redacted_on_its_own() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::files(home.path());
        store.remember("-----BEGIN KEY-----\n  c2VjcmV0LWtleS1ib2R5\nshort\n-----END KEY-----\n");
        let seen = store.seen();
        for line in [
            "-----BEGIN KEY-----",
            "c2VjcmV0LWtleS1ib2R5",
            "-----END KEY-----",
        ] {
            assert!(seen.contains(&line.to_string()), "{line}");
        }
        assert!(!seen.contains(&"short".to_string()), "too short to tell");
    }
}
