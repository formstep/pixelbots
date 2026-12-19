//! forged's log, with no secret in it (spec §16.2).
//!
//! Much of it quotes others: what an MCP server answered, what a program
//! wrote to stderr, what the MCP SDK makes of either. Any of them may hold a
//! value forged gave them, so each line is redacted as it's written, whoever
//! logs it.

use crate::SecretStore;
use std::io::{self, Write};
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
