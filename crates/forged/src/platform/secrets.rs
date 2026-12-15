//! Secrets (spec §16.2). On macOS they live in the Keychain under the
//! service `forge`. Elsewhere (Linux development, CI) they're files in
//! `<data>/secrets/` readable only by you. An environment variable such as
//! `XAI_API_KEY` is used when nothing is stored, which helps when running
//! forged by hand; launchd doesn't see your shell's variables.
//!
//! Values never leave forged: not into model context, chat, logs or replies.

use std::collections::BTreeSet;
use std::path::Path;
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

fn remember(value: &str) {
    seen_set().insert(value.trim().to_string());
}

/// The secret values forged has read or stored, for redaction.
pub fn seen() -> Vec<String> {
    seen_set().iter().cloned().collect()
}

#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "the Keychain store exists only on macOS")
)]
pub const SERVICE: &str = "forge";

/// Secrets Forge knows about, for `forge secret list`.
pub const KNOWN: &[&str] = &["xai"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "the Keychain store exists only on macOS")
    )]
    Keychain,
    #[cfg_attr(
        target_os = "macos",
        expect(dead_code, reason = "the file store exists only off macOS")
    )]
    File,
    Env,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keychain => "keychain",
            Self::File => "file",
            Self::Env => "env",
        }
    }
}

/// The environment variable checked for a secret, e.g. `XAI_API_KEY`.
pub fn env_var(name: &str) -> String {
    format!("{}_API_KEY", name.to_ascii_uppercase().replace('-', "_"))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn get(data_dir: &Path, name: &str) -> Option<(String, Source)> {
    if !valid_name(name) {
        return None;
    }
    let found = store_get(data_dir, name).or_else(|| {
        std::env::var(env_var(name))
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| (v, Source::Env))
    });
    if let Some((value, _)) = &found {
        remember(value);
    }
    found
}

pub fn set(data_dir: &Path, name: &str, value: &str) -> anyhow::Result<Source> {
    anyhow::ensure!(
        valid_name(name),
        "secret names use lowercase letters, digits and '-'"
    );
    anyhow::ensure!(!value.trim().is_empty(), "the value is empty");
    remember(value);
    store_set(data_dir, name, value.trim())
}

pub fn delete(data_dir: &Path, name: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        valid_name(name),
        "secret names use lowercase letters, digits and '-'"
    );
    store_delete(data_dir, name)
}

#[cfg(target_os = "macos")]
fn store_get(_data_dir: &Path, name: &str) -> Option<(String, Source)> {
    let bytes = security_framework::passwords::get_generic_password(SERVICE, name).ok()?;
    String::from_utf8(bytes).ok().map(|v| (v, Source::Keychain))
}

#[cfg(target_os = "macos")]
fn store_set(_data_dir: &Path, name: &str, value: &str) -> anyhow::Result<Source> {
    security_framework::passwords::set_generic_password(SERVICE, name, value.as_bytes())
        .map_err(|e| anyhow::anyhow!("the Keychain refused: {e}"))?;
    Ok(Source::Keychain)
}

#[cfg(target_os = "macos")]
fn store_delete(_data_dir: &Path, name: &str) -> anyhow::Result<()> {
    security_framework::passwords::delete_generic_password(SERVICE, name)
        .map_err(|e| anyhow::anyhow!("the Keychain refused: {e}"))
}

#[cfg(not(target_os = "macos"))]
fn store_get(data_dir: &Path, name: &str) -> Option<(String, Source)> {
    let v = std::fs::read_to_string(data_dir.join("secrets").join(name)).ok()?;
    Some((v.trim().to_string(), Source::File))
}

#[cfg(not(target_os = "macos"))]
fn store_set(data_dir: &Path, name: &str, value: &str) -> anyhow::Result<Source> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let dir = data_dir.join("secrets");
    super::lock::create_private_dir(&dir)?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(dir.join(name))?;
    f.write_all(value.as_bytes())?;
    Ok(Source::File)
}

#[cfg(not(target_os = "macos"))]
fn store_delete(data_dir: &Path, name: &str) -> anyhow::Result<()> {
    match std::fs::remove_file(data_dir.join("secrets").join(name)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn file_store_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        assert!(store_get(dir.path(), "xai").is_none());
        set(dir.path(), "xai", " key-123\n").unwrap();
        assert_eq!(
            get(dir.path(), "xai"),
            Some(("key-123".into(), Source::File))
        );
        delete(dir.path(), "xai").unwrap();
        assert!(store_get(dir.path(), "xai").is_none());
        set(dir.path(), "../x", "v").unwrap_err();
    }
}

#[cfg(test)]
mod seen_tests {
    use super::*;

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
