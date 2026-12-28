//! Whether work that stopped at your Claude limit goes on by itself once it
//! resets, or asks you first (spec §7.2): your switch, in forged's own
//! folder (`after_limit.toml`), never in a factory, whose files bots may
//! change.
//!
//! The switch is held while a run's reset is kept in the store, while its
//! notification is selected and dispatched, and while it's switched: so a
//! run that comes to ask you as you switch it on is let go on too, none
//! goes on after you switched it off, and none notifies with it on.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::runs;
use forge_store::runs::at_limit::{self, AfterReset};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

/// The file, in forged's folder.
const FILE: &str = "after_limit.toml";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AfterLimitToml {
    go_on: bool,
}

/// The switch, as `after_limit.toml` holds it.
#[derive(Debug)]
pub struct AfterLimit {
    path: PathBuf,
    goes_on: Mutex<bool>,
}

impl AfterLimit {
    /// Read `after_limit.toml` in `dir`. Work goes on by itself until you
    /// switch that off; a file that doesn't read may say you did, so it asks
    /// you then (said in the log).
    pub fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let read = std::fs::read_to_string(&path);
        let goes_on = match read.map(|text| toml::from_str::<AfterLimitToml>(&text)) {
            Ok(Ok(file)) => file.go_on,
            Ok(Err(e)) => {
                tracing::warn!(file = %path.display(), "after_limit.toml doesn't read: {e}");
                false
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => {
                tracing::warn!(file = %path.display(), "after_limit.toml can't be read: {e}");
                false
            }
        };
        Self {
            path,
            goes_on: Mutex::new(goes_on),
        }
    }

    pub async fn goes_on(&self) -> bool {
        *self.goes_on.lock().await
    }

    /// Hold the switch while choosing and dispatching a reset notification,
    /// so switching on cannot overtake a selection made with it off.
    pub(crate) async fn held(&self) -> tokio::sync::MutexGuard<'_, bool> {
        self.goes_on.lock().await
    }
}

/// Switch it, for work that stopped before too: switched on, what asks you
/// whether it may go on does.
pub async fn switch(daemon: &Arc<Daemon>, on: bool) -> std::io::Result<()> {
    let mut goes_on = daemon.after_limit.goes_on.lock().await;
    let path = daemon.after_limit.path.clone();
    tokio::task::spawn_blocking(move || write(&path, on))
        .await
        .map_err(std::io::Error::other)??;
    *goes_on = on;
    if on {
        for host in daemon.hosts() {
            let_all_go_on(daemon, &host).await;
        }
    }
    Ok(())
}

/// Keep the switch in `path`, written beside it and renamed over it.
fn write(path: &Path, go_on: bool) -> std::io::Result<()> {
    let text = toml::to_string(&AfterLimitToml { go_on }).map_err(std::io::Error::other)?;
    let next = path.with_extension("toml.tmp");
    std::fs::write(&next, text)?;
    std::fs::rename(&next, path)
}

/// Take up `host`'s runs that stopped at your limit before forged did: each
/// still waits for its reset, which may be past by now. One that asks you
/// goes on if the switch is on: forged stopped as you switched it.
pub async fn after_start(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>) {
    let waiting = host.store.read(at_limit::waiting_for_reset).await;
    match waiting {
        Ok(waiting) => {
            for (run_id, over_at_ms) in waiting {
                wake(daemon, host, run_id, over_at_ms);
            }
        }
        Err(e) => {
            tracing::error!(factory = %host.id, error = %e, "runs at your limit can't be read");
        }
    }
    let goes_on = daemon.after_limit.goes_on.lock().await;
    if *goes_on {
        let_all_go_on(daemon, host).await;
    }
}

/// Every run of `host` that asks whether it may go on does.
async fn let_all_go_on(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>) {
    let queued = host.write(daemon.now_ms(), at_limit::resume_all_that_ask);
    match queued.await {
        Ok(queued) => {
            for run in queued {
                runs::spawn(Arc::clone(daemon), Arc::clone(host), run);
            }
        }
        Err(e) => {
            tracing::error!(factory = %host.id, error = %e, "runs that may go on still ask");
        }
    }
}

/// Have run `run_id`, which waits for your limit until `over_at_ms`, go on
/// or ask you then, as the switch says by that time.
pub fn wake(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, run_id: String, over_at_ms: i64) {
    let (waits, host) = (Arc::clone(daemon), Arc::clone(host));
    daemon.in_background(async move {
        until(&waits, over_at_ms).await;
        has_reset(&waits, &host, run_id, over_at_ms).await;
    });
}

async fn has_reset(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, run_id: String, over_at_ms: i64) {
    let goes_on = daemon.after_limit.goes_on.lock().await;
    let then = if *goes_on {
        AfterReset::GoesOn
    } else {
        AfterReset::AsksYou
    };
    let kept = host.write(daemon.now_ms(), move |tx| {
        at_limit::has_reset(tx, &run_id, over_at_ms, then)
    });
    match (kept.await, then) {
        (Ok(Some(run)), AfterReset::GoesOn) => {
            runs::spawn(Arc::clone(daemon), Arc::clone(host), run);
        }
        // It waits for your word, or for nothing anymore.
        (Ok(_), _) => {}
        (Err(e), _) => {
            tracing::error!(factory = %host.id, error = %e, "your limit's reset isn't kept");
        }
    }
}

/// Wait until forged's clock says `at_ms`, looking at it again and again:
/// a timer set for then stops while the Mac sleeps, and the clock doesn't.
async fn until(daemon: &Daemon, at_ms: i64) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while daemon.now_ms() < at_ms {
        ticks.tick().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn work_goes_on_until_you_switch_that_off_and_it_stays_off() {
        let (home, daemon) = crate::testing::forged().await;
        assert!(daemon.after_limit.goes_on().await, "as it starts");
        for on in [false, true] {
            switch(&daemon, on).await.expect("kept");
            assert_eq!(daemon.after_limit.goes_on().await, on);
            let again = AfterLimit::open(home.path());
            assert_eq!(again.goes_on().await, on, "after a restart");
        }
    }

    /// It may have said off, and asking you costs nothing but a key.
    #[tokio::test]
    async fn a_switch_that_doesnt_read_asks_you() {
        let dir = tempfile::tempdir().unwrap();
        for broken in ["go_on = \"no\"", "[[[", "", "go_on = true\nbot = \"qa\""] {
            std::fs::write(dir.path().join(FILE), broken).unwrap();
            assert!(!AfterLimit::open(dir.path()).goes_on().await, "{broken}");
        }
    }

    /// What can't be kept would be back after a restart.
    #[tokio::test]
    async fn a_switch_that_cant_be_kept_stays_as_it_was() {
        let (home, daemon) = crate::testing::forged().await;
        std::fs::create_dir(home.path().join("after_limit.toml.tmp")).unwrap();
        switch(&daemon, false).await.expect_err("it isn't written");
        assert!(daemon.after_limit.goes_on().await);
    }
}
