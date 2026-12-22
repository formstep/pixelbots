//! forged's log, with no secret in it (spec §16.2).
//!
//! Much of it quotes others: what an MCP server answered, what a program
//! wrote to stderr, what the MCP SDK makes of either. Any of them may hold a
//! value forged gave them, so each line is redacted as it's written, whoever
//! logs it.
//!
//! It goes to stderr, which whoever starts forged sends to a file: launchd,
//! or `forge` without it. forged itself keeps that file small.

use crate::SecretStore;
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use tracing::Subscriber;
use tracing_subscriber::EnvFilter;

/// Writes the log to what `to` opens, without the values in `secrets`: what
/// `FORGE_LOG` says, or else `info` and up.
pub fn subscriber<W: Write + 'static>(
    to: impl Fn() -> W + Send + Sync + 'static,
    secrets: SecretStore,
) -> impl Subscriber + Send + Sync {
    let filter = EnvFilter::try_from_env("FORGE_LOG").unwrap_or_else(|_| "info".into());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(move || Redacted {
            to: to(),
            secrets: secrets.clone(),
        })
        .with_ansi(false)
        .finish()
}

struct Redacted<W> {
    to: W,
    secrets: SecretStore,
}

/// `tracing_subscriber` writes each event whole, so no value is cut in two.
impl<W: Write> Write for Redacted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = self.secrets.redacted(&String::from_utf8_lossy(buf));
        self.to.write_all(text.as_bytes())?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

/// How many logs put aside are kept: `forged.log.1`, the newest, and on.
const KEPT: u8 = 3;

/// Once the log at `path` has `most` bytes, copy it to `path.1` and empty
/// it. Whether it did.
///
/// Only if `to`, forged's stderr, is that file: run by hand, forged logs to
/// your terminal, and the file is another forged's.
pub fn put_aside(path: &Path, to: &io::Stderr, most: u64) -> io::Result<bool> {
    // Nothing else is logged between the copy and the emptying.
    let to = to.lock();
    put_aside_of(path, to.as_fd(), most)
}

fn put_aside_of(path: &Path, to: std::os::fd::BorrowedFd<'_>, most: u64) -> io::Result<bool> {
    let log = match std::fs::metadata(path) {
        Ok(log) => log,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let writes_to = File::from(to.try_clone_to_owned()?).metadata()?;
    // Written to at its end, wherever that is, or what comes next would
    // land where the old end was.
    let appends = OFlag::from_bits_retain(fcntl(to, FcntlArg::F_GETFL)?).contains(OFlag::O_APPEND);
    let ours = (log.dev(), log.ino()) == (writes_to.dev(), writes_to.ino());
    if log.len() < most || !ours || !appends {
        return Ok(false);
    }
    let aside = |n: u8| -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".{n}"));
        name.into()
    };
    for n in (1..KEPT).rev() {
        match std::fs::rename(aside(n), aside(n + 1)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    std::fs::copy(path, aside(1))?;
    // Emptied, not replaced: launchd has this file open for forged.
    File::options().write(true).open(path)?.set_len(0)?;
    Ok(true)
}

/// A log kept in memory, for tests.
#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub(crate) struct InMemory(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

#[cfg(test)]
impl InMemory {
    pub(crate) fn text(&self) -> String {
        String::from_utf8(self.0.lock().expect("the log").clone()).expect("text")
    }
}

#[cfg(test)]
impl Write for InMemory {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("the log").extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log_at(path: &Path) -> File {
        let mut to = File::options();
        to.create(true).append(true).open(path).expect("a log")
    }

    #[test]
    fn a_big_log_is_put_aside_and_forged_goes_on_in_the_same_file() {
        let dir = tempfile::tempdir().expect("a folder");
        let path = dir.path().join("forged.log");
        let mut to = log_at(&path);
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).ok();
        for n in 1..=5 {
            to.write_all(format!("{n}\n").as_bytes()).expect("logged");
            assert!(
                !put_aside_of(&path, to.as_fd(), 3).expect("looked"),
                "small"
            );
            to.write_all(b"more\n").expect("logged");
            assert!(put_aside_of(&path, to.as_fd(), 3).expect("put aside"));
        }
        to.write_all(b"now\n").expect("logged");
        assert_eq!(read("forged.log").as_deref(), Some("now\n"));
        assert_eq!(read("forged.log.1").as_deref(), Some("5\nmore\n"));
        assert_eq!(read("forged.log.3").as_deref(), Some("3\nmore\n"));
        assert_eq!(read("forged.log.4"), None);
    }

    /// A forged you run by hand in a terminal, one whose log is another
    /// file, and one that writes where it left off.
    #[test]
    fn a_log_forged_doesnt_append_to_is_left_alone() {
        let dir = tempfile::tempdir().expect("a folder");
        let path = dir.path().join("forged.log");
        let terminal = log_at(&dir.path().join("elsewhere"));
        assert!(!put_aside_of(&path, terminal.as_fd(), 3).expect("no log"));
        std::fs::write(&path, "another forged's").expect("written");
        assert!(!put_aside_of(&path, terminal.as_fd(), 3).expect("looked"));
        let mut to = File::options();
        let by_place = to.write(true).open(&path).expect("opened");
        assert!(!put_aside_of(&path, by_place.as_fd(), 3).expect("looked"));
        let kept = std::fs::read_to_string(&path).expect("read");
        assert_eq!(kept, "another forged's");
    }

    #[test]
    fn a_secret_isnt_in_the_log_even_quoted() {
        let home = tempfile::tempdir().expect("a home");
        let secrets = SecretStore::files(home.path());
        secrets.remember("tok_kept_for_docs");
        let odd = "pass\"word\\of forge";
        secrets.remember(odd);
        let log = InMemory::default();
        let to = log.clone();
        let subscriber = subscriber(move || to.clone(), secrets);
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("it said: Bearer tok_kept_for_docs");
            tracing::info!("it sent {odd} as it is");
            tracing::warn!(error = ?format!("no {odd}."), said = odd, "refused");
        });
        let text = log.text();
        // The kept value has a bearer token's shape too, which goes whole.
        assert!(text.contains("it said: [redacted]\n"), "{text}");
        assert!(text.contains("it sent [redacted] as it is\n"), "{text}");
        assert!(text.contains("error=\"no [redacted].\""), "{text}");
        assert!(text.contains("said=\"[redacted]\""), "{text}");
    }
}
