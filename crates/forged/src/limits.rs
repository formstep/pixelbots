//! How much of your subscriptions' limits is used (ADR 56): what was last
//! read of Claude's and Codex's, for the whole Mac.
//!
//! Whoever asks gets what's kept, at once; asking is what has it read
//! again, in the background and at most every [`EVERY_MS`]. So it's read
//! only while somebody looks. It's kept in memory alone: a restarted forged
//! has read nothing yet.

mod codex;
mod report;
mod session;

use crate::daemon::Daemon;
use crate::runs;
use crate::runs::claude::{self, Surroundings};
pub use report::Limit;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// How long what was read, or that it couldn't be, is good for. A session
/// that reads is over long before, so there's only one at a time.
const EVERY_MS: i64 = 5 * 60 * 1000;

/// The folders in forged's own that what reads them runs in.
const CLAUDES_DIR: &str = "limits";
const CODEXS_DIR: &str = "limits-codex";

/// What was last read.
#[derive(Debug, Default)]
pub struct Limits {
    claude: Mutex<Kept>,
    codex: Mutex<Kept>,
}

#[derive(Debug, Clone, Default)]
pub struct Kept {
    pub read: Option<Read>,
    /// Why the latest try read nothing; none if it did.
    pub unread: Option<String>,
    /// Whether you use Codex on your subscription here, as far as it's
    /// known. Of Claude nobody asks: its part is always there.
    is_used: bool,
    tried_at_ms: Option<i64>,
}

/// The limits, as they were at a time.
#[derive(Debug, Clone)]
pub struct Read {
    pub at_ms: i64,
    pub limits: Vec<Limit>,
}

impl Kept {
    /// Whether it's to be read again now, which then counts as tried.
    fn is_due(&mut self, now: i64) -> bool {
        // A clock set back doesn't keep it from being read.
        let good = |tried: i64| (0..EVERY_MS).contains(&(now - tried));
        let is_due = !self.tried_at_ms.is_some_and(good);
        if is_due {
            self.tried_at_ms = Some(now);
        }
        is_due
    }

    /// Keep what came of a read. What was read before stays when nothing
    /// could be read.
    fn take(&mut self, limits: Result<Vec<Limit>, String>, at_ms: i64) {
        match limits {
            Ok(limits) => {
                self.read = Some(Read { at_ms, limits });
                self.unread = None;
            }
            Err(why) => self.unread = Some(why),
        }
    }

    /// You don't use it here any more: nothing's left of it but when that
    /// was seen.
    fn forget(&mut self) {
        *self = Self {
            tried_at_ms: self.tried_at_ms,
            ..Self::default()
        };
    }
}

impl Limits {
    /// What's kept now of each you use, by its name, which is read again in
    /// the background if that's due.
    pub fn look(daemon: &Arc<Daemon>) -> Vec<(&'static str, Kept)> {
        let now = daemon.now_ms();
        let claude = {
            let mut kept = kept(&daemon.limits.claude);
            if kept.is_due(now) {
                daemon.in_background(read_claudes(Arc::clone(daemon)));
            }
            kept.clone()
        };
        let codex = {
            let mut kept = kept(&daemon.limits.codex);
            if kept.is_due(now) {
                daemon.in_background(read_codexs(Arc::clone(daemon)));
            }
            kept.clone()
        };
        let mut all = vec![("Claude", claude)];
        if codex.is_used {
            all.push(("Codex", codex));
        }
        all
    }
}

fn kept(of: &Mutex<Kept>) -> MutexGuard<'_, Kept> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn read_claudes(daemon: Arc<Daemon>) {
    let limits = ask_claude(&daemon).await.map_err(|why| {
        tracing::warn!(%why, "Claude's limits can't be read");
        why.to_string()
    });
    kept(&daemon.limits.claude).take(limits, daemon.now_ms());
}

async fn ask_claude(daemon: &Daemon) -> Result<Vec<Limit>, session::Unread> {
    let program = claude::find(daemon)
        .await
        .ok_or(session::Unread::NotInstalled)?;
    let surroundings = Surroundings {
        program: &program,
        dir: &daemon.cfg.data_dir.join(CLAUDES_DIR),
        login: &*daemon.login_env().await,
        extra_env: &daemon.cfg.session_env,
    };
    session::read(&surroundings, daemon.cfg.limits_within).await
}

/// Codex has a part only while it's installed and signed in with `ChatGPT`.
async fn read_codexs(daemon: Arc<Daemon>) {
    let Some(program) = runs::codex::find(&daemon).await else {
        kept(&daemon.limits.codex).forget();
        return;
    };
    let dir = daemon.cfg.data_dir.join(CODEXS_DIR);
    let login = daemon.login_env().await;
    let within = daemon.cfg.limits_within;
    let signed_in = || kept(&daemon.limits.codex).is_used = true;
    let limits = codex::read(&program, &dir, &login, within, signed_in).await;
    let mut kept = kept(&daemon.limits.codex);
    let limits = match limits {
        Ok(Some(limits)) => Ok(limits),
        Ok(None) => {
            kept.forget();
            return;
        }
        Err(why) => {
            tracing::warn!(%why, "Codex's limits can't be read");
            Err(why.to_string())
        }
    };
    kept.take(limits, daemon.now_ms());
}

/// Make `dir` an empty folder only you can open.
fn empty(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::DirBuilder::new().mode(0o700).create(dir)
}
