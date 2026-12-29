//! The receipt of a displayed reset notice, not an attempted delivery.
//!
//! Keep it only after display succeeds. A failed write still deduplicates
//! in memory; after a restart another notice is better than losing one.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file, in forged's folder.
const FILE: &str = "limit_told.toml";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitToldToml {
    told_at_ms: i64,
}

#[derive(Debug)]
pub(super) struct Receipt {
    path: PathBuf,
    at_ms: Option<i64>,
    #[cfg(test)]
    hold: Option<Hold>,
}

impl Receipt {
    /// One that doesn't read costs a second notification at most.
    pub(super) fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let at_ms = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<LimitToldToml>(&text)
                .inspect_err(|e| tracing::warn!(error = %e, "limit_told.toml doesn't read"))
                .ok()
                .map(|file| file.told_at_ms),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                tracing::warn!(error = %e, "limit_told.toml can't be read");
                None
            }
        };
        Self {
            path,
            at_ms,
            #[cfg(test)]
            hold: None,
        }
    }

    pub(super) fn at_ms(&self) -> Option<i64> {
        self.at_ms
    }

    /// If persistence fails, the receipt holds until forged stops.
    pub(super) async fn told(&mut self, now_ms: i64) {
        self.at_ms = Some(now_ms);
        #[cfg(test)]
        if let Some(hold) = self.hold.take() {
            hold.wait().await;
        }
        let path = self.path.clone();
        let kept = tokio::task::spawn_blocking(move || write(&path, now_ms)).await;
        if let Err(e) = kept.map_err(std::io::Error::other).flatten() {
            tracing::error!(error = %e, "that you were told of a reset isn't kept");
        }
    }

    /// Block persistence with a cancellation-observable async barrier. An
    /// aborted waiter drops the probe receiver even if a detached blocking
    /// write could otherwise complete later and hide that cancellation.
    #[cfg(test)]
    pub(super) fn hold(&mut self) -> Barrier {
        let (entered, waiting) = tokio::sync::oneshot::channel();
        let (release, until) = tokio::sync::oneshot::channel();
        let (probe, probes) = tokio::sync::mpsc::unbounded_channel();
        self.hold = Some(Hold {
            entered,
            until,
            probes,
        });
        Barrier {
            waiting,
            release,
            probe,
        }
    }
}

/// Written beside the receipt and renamed over it.
fn write(path: &Path, told_at_ms: i64) -> std::io::Result<()> {
    let text = toml::to_string(&LimitToldToml { told_at_ms }).map_err(std::io::Error::other)?;
    let next = path.with_extension("toml.tmp");
    std::fs::write(&next, text)?;
    std::fs::rename(&next, path)
}

#[cfg(test)]
#[derive(Debug)]
struct Hold {
    entered: tokio::sync::oneshot::Sender<()>,
    until: tokio::sync::oneshot::Receiver<()>,
    probes: tokio::sync::mpsc::UnboundedReceiver<tokio::sync::oneshot::Sender<()>>,
}

#[cfg(test)]
impl Hold {
    async fn wait(mut self) {
        self.entered
            .send(())
            .expect("the test waits for the receipt");
        loop {
            tokio::select! {
                _ = &mut self.until => break,
                Some(reply) = self.probes.recv() => {
                    reply.send(()).expect("the test waits for the probe");
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) struct Barrier {
    pub waiting: tokio::sync::oneshot::Receiver<()>,
    pub release: tokio::sync::oneshot::Sender<()>,
    pub probe: tokio::sync::mpsc::UnboundedSender<tokio::sync::oneshot::Sender<()>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_doesnt_read_tells_you_again() {
        let dir = tempfile::tempdir().expect("a folder");
        for broken in ["", "told_at_ms = \"noon\"", "[[["] {
            std::fs::write(dir.path().join(FILE), broken).expect("written");
            assert_eq!(Receipt::open(dir.path()).at_ms(), None, "{broken}");
        }
    }
}
