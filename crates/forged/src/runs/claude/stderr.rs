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
    /// The last of what was said.
    tail: JoinHandle<String>,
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
            String::new()
        });
        tail.trim().to_string()
    }
}

/// The last [`MOST_KEPT`] bytes of `stderr`, read until it ends, or until
/// [`REST_WITHIN`] has passed since the session `ended`.
async fn tail(mut stderr: impl AsyncRead + Unpin, ended: oneshot::Receiver<()>) -> String {
    let mut kept = String::new();
    let read = async {
        let mut buf = [0u8; 4096];
        while let Ok(n @ 1..) = stderr.read(&mut buf).await {
            kept.push_str(&String::from_utf8_lossy(&buf[..n]));
            let mut over = kept.len().saturating_sub(MOST_KEPT);
            while !kept.is_char_boundary(over) {
                over += 1;
            }
            kept.drain(..over);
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

    #[tokio::test]
    async fn the_end_of_a_long_one_is_kept() {
        let (mut claude, stderr) = tokio::io::duplex(64);
        let said = Stderr::of(stderr);
        let long = "é".repeat(MOST_KEPT) + "no room";
        claude.write_all(long.as_bytes()).await.expect("written");
        drop(claude);
        let said = said.end().await;
        assert!(said.len() <= MOST_KEPT, "{}", said.len());
        assert!(said.ends_with("éno room"), "{said}");
    }
}
