//! Your Claude usage limit, reached in the middle of a run: the run waits
//! until it resets, and goes on by itself then.

use crate::daemon::Daemon;
use crate::host::post_notice;
use crate::runs::agent::Agent;
use forge_core::run::{RunStatus, WaitReason};
use forge_store::{StoreError, runs};
use std::sync::Arc;

/// How long the run waits when Claude Code didn't say when the limit
/// resets.
const UNSAID_MS: i64 = 3600 * 1000;
/// How long past the reset the run waits when Claude Code said when.
const PAST_RESET_MS: i64 = 60 * 1000;

/// The subscription's limit, reached.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limit {
    /// When it resets (seconds since the epoch), if Claude Code said.
    pub(super) resets_at: Option<i64>,
}

impl Limit {
    /// When a run that reached it at `now_ms` goes on.
    fn over_at_ms(self, now_ms: i64) -> i64 {
        match self.resets_at {
            Some(at) => at
                .saturating_mul(1000)
                .max(now_ms)
                .saturating_add(PAST_RESET_MS),
            None => now_ms + UNSAID_MS,
        }
    }

    /// When it resets, as it's said where the run writes at `now_ms`.
    fn when(self, now_ms: i64) -> String {
        match self.resets_at {
            Some(at) => {
                let minutes = at.saturating_sub(now_ms / 1000).max(0) / 60 + 1;
                format!("when it resets, in about {minutes} minutes")
            }
            None => "when it resets".to_string(),
        }
    }
}

impl Agent {
    /// The subscription's limit is reached: the run waits until it resets,
    /// then goes on by itself. If forged stops first, the run is
    /// interrupted, for you to resume.
    pub(super) async fn wait_for_limit(&self, limit: Limit) -> Result<(), StoreError> {
        let (run_id, channel, number) = (
            self.run.id.clone(),
            self.run.channel.clone(),
            self.run.number,
        );
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let now_ms = self.daemon.now_ms();
        let when = limit.when(now_ms);
        self.host
            .write(now_ms, move |tx| {
                let why = Some(WaitReason::Provider);
                runs::set_status(tx, &run_id, RunStatus::Waiting, why, None)?;
                let text = format!(
                    "Run #{number} reached your Claude usage limit; it goes on by itself {when}."
                );
                post_notice(tx, &notice_id, &channel, &text, Some(&run_id))
            })
            .await?;
        let (daemon, host, run) = (
            Arc::clone(&self.daemon),
            Arc::clone(&self.host),
            self.run.clone(),
        );
        let over_at_ms = limit.over_at_ms(now_ms);
        self.daemon.in_background(async move {
            until(&daemon, over_at_ms).await;
            let id = run.id.clone();
            let still = host.store.read(move |c| runs::get(c, &id)).await;
            if let Ok(Some(r)) = still
                && r.status == RunStatus::Waiting
                && r.wait_reason == Some(WaitReason::Provider)
            {
                crate::runs::spawn(daemon, host, r);
            }
        });
        Ok(())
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

    const NOW_MS: i64 = 1_800_000_000_000;

    #[test]
    fn a_run_goes_on_a_minute_past_the_reset_or_in_an_hour_if_none_was_said() {
        let said = Limit {
            resets_at: Some(NOW_MS / 1000 + 600),
        };
        assert_eq!(said.over_at_ms(NOW_MS), NOW_MS + 660_000);
        assert_eq!(said.when(NOW_MS), "when it resets, in about 11 minutes");
        let unsaid = Limit { resets_at: None };
        assert_eq!(unsaid.over_at_ms(NOW_MS), NOW_MS + 3_600_000);
        assert_eq!(unsaid.when(NOW_MS), "when it resets");
    }

    /// A reset Claude Code says is already past, or absurdly far off,
    /// neither goes back in time nor overflows.
    #[test]
    fn an_odd_reset_time_is_still_a_time_to_go_on_at() {
        let past = Limit {
            resets_at: Some(NOW_MS / 1000 - 600),
        };
        assert_eq!(past.over_at_ms(NOW_MS), NOW_MS + 60_000);
        assert_eq!(past.when(NOW_MS), "when it resets, in about 1 minutes");
        for odd in [i64::MAX, i64::MIN] {
            let limit = Limit {
                resets_at: Some(odd),
            };
            assert!(limit.over_at_ms(NOW_MS) > NOW_MS, "{odd}");
            assert!(limit.when(NOW_MS).starts_with("when it resets, in about "));
        }
    }
}
