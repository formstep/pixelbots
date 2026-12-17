//! What a local server writes to stderr: its last lines, which say why it
//! failed, shown without secrets.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::io::{AsyncRead, AsyncReadExt};

/// How many of its last lines are shown, and how much of each.
const LINES: usize = 20;
const LINE: usize = 500;
/// How much of what it wrote last is kept, in bytes: far more than is
/// shown, so a secret cut where that begins isn't in it.
const KEPT: usize = 64 * 1024;

/// What takes the secrets out of a text.
///
/// A server may write back what it was given, and only a whole secret is
/// told from other text: what's kept of it goes through this first, and is
/// cut to what's shown after.
#[derive(Clone)]
pub struct Clear(Arc<dyn Fn(&str) -> String + Send + Sync>);

impl Clear {
    pub fn new(clear: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        Self(Arc::new(clear))
    }
}

impl Default for Clear {
    /// Takes nothing out.
    fn default() -> Self {
        Self::new(str::to_string)
    }
}

impl std::fmt::Debug for Clear {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clear").finish_non_exhaustive()
    }
}

/// What a server wrote to stderr last.
#[derive(Clone, Default)]
pub struct Stderr {
    kept: Arc<Mutex<Kept>>,
    clear: Clear,
}

#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    /// Whether more came before.
    cut: bool,
}

impl std::fmt::Debug for Stderr {
    /// Without what it wrote, which may hold secrets.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stderr").finish_non_exhaustive()
    }
}

impl Stderr {
    pub fn new(clear: Clear) -> Self {
        Self {
            kept: Arc::default(),
            clear,
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Its last lines, oldest first, without secrets. One that began before
    /// what's kept is left out: a secret may have been cut with it.
    pub fn lines(&self) -> Vec<String> {
        let whole = {
            let kept = self.kept();
            let cut = kept.bytes.iter().position(|byte| *byte == b'\n');
            let from = match cut {
                _ if !kept.cut => 0,
                Some(end) => end + 1,
                None => kept.bytes.len(),
            };
            String::from_utf8_lossy(&kept.bytes[from..]).into_owned()
        };
        let clear = (self.clear.0)(&whole);
        let lines: Vec<&str> = clear.lines().collect();
        lines[lines.len().saturating_sub(LINES)..]
            .iter()
            .map(|line| line.trim_end().chars().take(LINE).collect())
            .collect()
    }

    /// Keep the end of what `from` gives, until it ends. It's read on
    /// whatever comes: a server whose pipe is full or closed would stop.
    pub async fn read(self, mut from: impl AsyncRead + Unpin) {
        let mut read = vec![0; 8 * 1024];
        while let Ok(n @ 1..) = from.read(&mut read).await {
            let mut kept = self.kept();
            kept.bytes.extend_from_slice(&read[..n]);
            let over = kept.bytes.len().saturating_sub(KEPT);
            kept.bytes.drain(..over);
            kept.cut |= over > 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "tok_of_the_server";

    async fn shown(written: &str) -> Vec<String> {
        let stderr = Stderr::new(Clear::new(|text| text.replace(KEY, "[redacted]")));
        stderr.clone().read(written.as_bytes()).await;
        stderr.lines()
    }

    /// Wherever what's shown or what's kept is cut, no part of a secret is
    /// left of it.
    #[tokio::test]
    async fn a_cut_shows_no_part_of_a_secret() {
        for within in 0..KEY.len() {
            let long = format!("{}{KEY}{}", "x".repeat(LINE - within), "y".repeat(40));
            let shown_of = shown(&long).await;
            assert!(!shown_of[0].contains("tok_"), "{within}: {shown_of:?}");

            let after = "z".repeat(KEPT - within - "\nlast".len());
            let shown_of = shown(&format!("{KEY}{after}\nlast")).await;
            assert_eq!(shown_of, ["last"], "{within}");
        }
    }

    /// A key of more lines than are shown.
    #[tokio::test]
    async fn a_secret_of_many_lines_is_cleared_whole() {
        let key = vec!["bGluZSBvZiBhIGtleQ"; LINES + 8].join("\n");
        let clear = {
            let (key, marks) = (key.clone(), vec!["[redacted]"; LINES + 8].join("\n"));
            Clear::new(move |text| text.replace(&key, &marks))
        };
        let stderr = Stderr::new(clear);
        stderr.clone().read(format!("{key}\nlast").as_bytes()).await;
        let lines = stderr.lines();
        assert_eq!((lines.len(), lines[LINES - 1].as_str()), (LINES, "last"));
        assert!(lines[..LINES - 1].iter().all(|line| line == "[redacted]"));
    }

    #[tokio::test]
    async fn the_last_lines_are_shown_whatever_bytes_they_are() {
        let stderr = Stderr::default();
        stderr.clone().read(&b"caf\xE9\r\nmore"[..]).await;
        assert_eq!(stderr.lines(), ["caf\u{FFFD}", "more"]);
        assert!(shown("").await.is_empty());
    }

    /// A server that never ends its line is read on, and little is kept.
    #[tokio::test]
    async fn an_endless_line_is_let_go_as_it_comes() {
        let stderr = Stderr::default();
        let endless = tokio::io::repeat(b'x').take(16 << 20);
        stderr.clone().read(endless).await;
        assert_eq!(stderr.kept().bytes.len(), KEPT);
        assert!(stderr.lines().is_empty());
    }
}
