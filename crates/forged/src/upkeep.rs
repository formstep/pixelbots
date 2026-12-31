//! What forged looks after on its own while it runs (spec §14.4): a copy a
//! day of each factory's database, the project files removed 30 days ago, the
//! words of the memories gone as long and the phones' requests of a week ago,
//! which go for good, what the memories nobody needed that week lose of their
//! score, what a project you deleted left on disk, and a log that doesn't grow
//! without end.

use crate::daemon::Daemon;
use crate::erasing;
use crate::host::FactoryHost;
use crate::log;
use forge_store::{memories, phone_requests, project_files};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::path::Path;
use std::sync::Arc;

/// How long until it's looked at again. A copy that failed, as on a full
/// disk, is tried again then.
const EVERY_MS: i64 = 60 * 60 * 1000;

/// How big the log gets before it's put aside for a new one.
const LOG_BYTES: u64 = 10 * 1024 * 1024;

/// Look after all of it until forged stops.
pub async fn keep_up(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut looked_at = None;
    while !daemon.is_draining() {
        let deleted = tokio::select! {
            _ = ticks.tick() => false,
            () = daemon.deleted.notified() => true,
        };
        // By the clock: the Mac may have slept.
        let now = daemon.now_ms();
        let day = day(now, &daemon.cfg.here.zone);
        let due = looked_at.is_none_or(|at| now - at >= EVERY_MS);
        if deleted || due {
            // Here, so that no copy is made of what's to be erased.
            for host in daemon.hosts() {
                if let Err(e) = erasing::finish(&daemon, &host, &day).await {
                    tracing::error!(factory = %host.id, error = %e, "a deleted project isn't all gone");
                }
            }
        }
        if !due {
            continue;
        }
        looked_at = Some(now);
        small_log(daemon.cfg.log.as_deref());
        for host in daemon.hosts() {
            copy(&host, day.clone()).await;
            let gone = host.write(now, project_files::purge).await;
            if let Err(e) = gone {
                tracing::error!(factory = %host.id, error = %e, "removed files can't go");
            }
            if let Err(e) = host.write(now, memories::gone::purge).await {
                tracing::error!(factory = %host.id, error = %e, "gone memories can't go");
            }
            if let Err(e) = host.write(now, memories::score::weigh).await {
                tracing::error!(factory = %host.id, error = %e, "memories can't be weighed");
            }
            if let Err(e) = host.write(now, phone_requests::purge).await {
                tracing::error!(factory = %host.id, error = %e, "old phone requests can't go");
            }
        }
    }
}

/// Put the log aside if it's big. A log that can't be is only said, in it.
pub fn small_log(log: Option<&Path>) {
    if let Some(path) = log
        && let Err(e) = log::put_aside(path, &std::io::stderr(), LOG_BYTES)
    {
        tracing::warn!(error = %e, "the log can't be put aside");
    }
}

/// The day it is at `now_ms` where you are, as `2026-12-22`.
fn day(now_ms: i64, zone: &TimeZone) -> String {
    let now = Timestamp::from_millisecond(now_ms).unwrap_or(Timestamp::UNIX_EPOCH);
    now.to_zoned(zone.clone()).date().to_string()
}

async fn copy(host: &FactoryHost, day: String) {
    let store = host.store.clone();
    let copied = tokio::task::spawn_blocking(move || store.copy_of_day(&day)).await;
    match copied {
        Ok(Ok(true)) => tracing::info!(factory = %host.id, "copied the database"),
        Ok(Ok(false)) => {}
        Ok(Err(e)) => {
            tracing::error!(factory = %host.id, error = %e, "the database can't be copied");
        }
        Err(e) => tracing::error!(factory = %host.id, error = %e, "the copy ended early"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_is_yours_not_utcs() {
        // 2026-12-22, 23:30 in UTC.
        let late = 1_797_982_200_000;
        let zone = |name| TimeZone::get(name).expect("a zone");
        assert_eq!(day(late, &TimeZone::UTC), "2026-12-22");
        assert_eq!(day(late, &zone("Europe/Oslo")), "2026-12-23");
        assert_eq!(day(late, &zone("America/New_York")), "2026-12-22");
    }
}
