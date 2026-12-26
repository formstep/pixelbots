//! What a run's session says on stderr, kept to say why it failed.
//!
//! Not whether it failed: that's in how `claude` ended.

use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// The most of it that's kept, in bytes.
const MOST_KEPT: usize = 4000;

/// How long the rest of it is waited for once the session ended. It ends
/// with the session, unless something that started left its group.
const REST_WITHIN: Duration = Duration::from_secs(2);

/// A session's stderr, read as it's written.
#[derive(Debug)]
pub(super) struct Stderr {
    /// Dropped when the session has ended.
    under_way: oneshot::Sender<()>,
    /// The last of what was said, in bytes: a read can end within a
    /// character.
    tail: JoinHandle<Vec<u8>>,
}

impl Stderr {
    pub(super) fn of(stderr: impl AsyncRead + Unpin + Send + 'static) -> Self {
        let (under_way, ended) = oneshot::channel();
        let tail = tokio::spawn(tail(stderr, ended));
        Self { under_way, tail }
    }

    /// The last of what was said, now that the session has ended.
    pub(super) async fn end(self) -> String {
        drop(self.under_way);
        let tail = self.tail.await.unwrap_or_else(|error| {
            tracing::error!(%error, "reading claude's stderr failed");
            Vec::new()
        });
        // The rest of a character that was cut at the start: at most three
        // bytes, each `10xxxxxx`.
        let first = tail.iter().take(3);
        let cut = first.take_while(|&&byte| byte >> 6 == 0b10).count();
        String::from_utf8_lossy(&tail[cut..]).trim().to_string()
    }
}

/// The last [`MOST_KEPT`] bytes of `stderr`, read until it ends, or until
/// [`REST_WITHIN`] has passed since the session `ended`.
async fn tail(mut stderr: impl AsyncRead + Unpin, ended: oneshot::Receiver<()>) -> Vec<u8> {
    let mut kept = Vec::new();
    let read = async {
        let mut buf = [0u8; 4096];
        while let Ok(n @ 1..) = stderr.read(&mut buf).await {
            kept.extend_from_slice(&buf[..n]);
            kept.drain(..kept.len().saturating_sub(MOST_KEPT));
        }
    };
    let late = async {
        // Nothing is sent: it's told by the sender's drop.
        let _ = ended.await;
        tokio::time::sleep(REST_WITHIN).await;
    };
    tokio::select! {
        // One that's always being written to would keep `late` from its turn.
        biased;
        () = late => {}
        () = read => {}
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    /// What `claude` said may be read only after it ended.
    #[tokio::test(start_paused = true)]
    async fn what_was_said_last_is_waited_for() {
        let (mut claude, stderr) = tokio::io::duplex(64);
        let said = Stderr::of(stderr);
        let late = async {
            tokio::time::sleep(REST_WITHIN / 2).await;
            claude.write_all(b"no room\n").await.expect("written");
            drop(claude);
        };
        let (said, ()) = tokio::join!(said.end(), late);
        assert_eq!(said, "no room");
    }

    /// What a session started can leave its group and hold its stderr open:
    /// that isn't waited for, and what was said before isn't lost.
    #[tokio::test(start_paused = true)]
    async fn one_that_never_ends_is_told_as_far_as_it_was_read() {
        let (mut claude, stderr) = tokio::io::duplex(64);
        let said = Stderr::of(stderr);
        claude.write_all(b"no room\n").await.expect("written");
        let ended = tokio::time::timeout(REST_WITHIN * 2, said.end()).await;
        assert_eq!(ended.expect("not waited for"), "no room");
    }

    /// The pipe holds one byte, so each half is read before the next is
    /// written.
    #[tokio::test]
    async fn a_character_read_in_two_halves_is_whole() {
        let (mut claude, stderr) = tokio::io::duplex(1);
        let said = Stderr::of(stderr);
        claude.write_all("é".as_bytes()).await.expect("written");
        drop(claude);
        assert_eq!(said.end().await, "é");
    }

    #[tokio::test]
    async fn the_end_of_a_long_one_is_kept() {
        let (mut claude, stderr) = tokio::io::duplex(64);
        let said = Stderr::of(stderr);
        let long = "é".repeat(MOST_KEPT) + "no room";
        claude.write_all(long.as_bytes()).await.expect("written");
        drop(claude);
        let said = said.end().await;
        assert!(said.len() <= MOST_KEPT, "{}", said.len());
        // The cut is in the middle of an `é`: its other half is dropped.
        assert!(said.starts_with('é'), "{said}");
        assert!(said.ends_with("éno room"), "{said}");
    }
}
