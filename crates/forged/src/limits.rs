//! How much of your Claude subscription's limits is used (ADR 56): what
//! was last read of it, for the whole Mac.
//!
//! Whoever asks gets what's kept, at once; asking is what has it read
//! again, in the background and at most every [`EVERY`]. So it's read only
//! while somebody looks. It's kept in memory alone: a restarted forged has
//! read nothing yet.

mod report;
mod session;

use crate::daemon::Daemon;
use crate::runs::claude::find_claude;
pub use report::Limit;
pub use session::Unread;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// How long what was read, or that it couldn't be, is good for. A session
/// that reads is over long before, so there's only one at a time.
const EVERY_MS: i64 = 5 * 60 * 1000;

/// The folder in forged's own that a session which reads runs in.
const DIR: &str = "limits";

/// What was last read.
#[derive(Debug, Default)]
pub struct Limits(Mutex<Kept>);

#[derive(Debug, Clone, Default)]
pub struct Kept {
    pub read: Option<Read>,
    /// Why the latest try read nothing; none if it did.
    pub unread: Option<Unread>,
    tried_at_ms: Option<i64>,
}

/// The limits, as they were at a time.
#[derive(Debug, Clone)]
pub struct Read {
    pub at_ms: i64,
    pub limits: Vec<Limit>,
}

impl Limits {
    /// What's kept now, which is read again in the background if that's
    /// due.
    pub fn look(daemon: &Arc<Daemon>) -> Kept {
        let now = daemon.now_ms();
        let mut kept = daemon.limits.kept();
        // A clock set back doesn't keep it from being read.
        let good = |tried: i64| (0..EVERY_MS).contains(&(now - tried));
        if !kept.tried_at_ms.is_some_and(good) {
            kept.tried_at_ms = Some(now);
            daemon.in_background(read(Arc::clone(daemon)));
        }
        kept.clone()
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Read the limits now, and keep what came of it. What was read before
/// stays when nothing could be read.
async fn read(daemon: Arc<Daemon>) {
    let limits = ask(&daemon).await;
    let at_ms = daemon.now_ms();
    if let Err(why) = &limits {
        tracing::warn!(%why, "the subscription's limits can't be read");
    }
    let mut kept = daemon.limits.kept();
    match limits {
        Ok(limits) => {
            kept.read = Some(Read { at_ms, limits });
            kept.unread = None;
        }
        Err(why) => kept.unread = Some(why),
    }
}

async fn ask(daemon: &Daemon) -> Result<Vec<Limit>, Unread> {
    let login = daemon.login_env().await;
    let program = daemon.cfg.claude.clone().or_else(|| find_claude(&login));
    session::read(&session::Asking {
        program: &program.ok_or(Unread::NotInstalled)?,
        dir: &daemon.cfg.data_dir.join(DIR),
        login: &login,
        extra_env: &daemon.cfg.session_env,
        within: daemon.cfg.limits_within,
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a Mac without Claude Code, whose `PATH` has no `claude`.
    #[tokio::test]
    async fn a_mac_without_claude_code_says_so() {
        let (_home, daemon) = crate::testing::forged().await;
        let first = Limits::look(&daemon);
        assert!(first.read.is_none() && first.unread.is_none());
        read(Arc::clone(&daemon)).await;
        assert_eq!(Limits::look(&daemon).unread, Some(Unread::NotInstalled));
    }
}
