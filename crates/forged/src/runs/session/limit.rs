//! Your Claude usage limit, reached in the middle of a run: the run waits
//! until it resets, and then goes on or asks you, as you switched
//! ([`after_limit`]).

use crate::after_limit;
use crate::host::post_limit;
use crate::runs::agent::Agent;
use forge_store::StoreError;
use forge_store::runs::at_limit;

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
    /// When the wait of a run that reached it at `now_ms` is over.
    fn over_at_ms(self, now_ms: i64) -> i64 {
        match self.resets_at {
            Some(at) => at
                .saturating_mul(1000)
                .max(now_ms)
                .saturating_add(PAST_RESET_MS),
            None => now_ms + UNSAID_MS,
        }
    }

    /// When it resets, as you're told; if that wasn't said, when Forge tries
    /// again.
    fn resets_at_ms(self, now_ms: i64) -> i64 {
        match self.resets_at {
            Some(at) => at.saturating_mul(1000),
            None => self.over_at_ms(now_ms),
        }
    }
}

impl Agent {
    /// The subscription's limit is reached: the run waits until it resets,
    /// also if forged stops first.
    pub(super) async fn wait_for_limit(&self, limit: Limit) -> Result<(), StoreError> {
        let run = self.run.clone();
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let now_ms = self.daemon.now_ms();
        let (over_at_ms, resets_at_ms) = (limit.over_at_ms(now_ms), limit.resets_at_ms(now_ms));
        self.host
            .write(now_ms, move |tx| {
                at_limit::waits_for_reset(tx, &run.id, over_at_ms)?;
                post_limit(tx, &notice_id, &run, resets_at_ms)
            })
            .await?;
        after_limit::wake(&self.daemon, &self.host, self.run.id.clone(), over_at_ms);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW_MS: i64 = 1_800_000_000_000;

    #[test]
    fn a_wait_is_over_a_minute_past_the_reset_or_in_an_hour_if_none_was_said() {
        let said = Limit {
            resets_at: Some(NOW_MS / 1000 + 600),
        };
        assert_eq!(said.over_at_ms(NOW_MS), NOW_MS + 660_000);
        assert_eq!(said.resets_at_ms(NOW_MS), NOW_MS + 600_000);
        let unsaid = Limit { resets_at: None };
        assert_eq!(unsaid.over_at_ms(NOW_MS), NOW_MS + 3_600_000);
        assert_eq!(unsaid.resets_at_ms(NOW_MS), NOW_MS + 3_600_000);
    }

    /// A reset Claude Code says is already past, or absurdly far off,
    /// neither goes back in time nor overflows.
    #[test]
    fn an_odd_reset_time_is_still_a_time_to_go_on_at() {
        let past = Limit {
            resets_at: Some(NOW_MS / 1000 - 600),
        };
        assert_eq!(past.over_at_ms(NOW_MS), NOW_MS + 60_000);
        assert_eq!(past.resets_at_ms(NOW_MS), NOW_MS - 600_000);
        for odd in [i64::MAX, i64::MIN] {
            let limit = Limit {
                resets_at: Some(odd),
            };
            assert!(limit.over_at_ms(NOW_MS) > NOW_MS, "{odd}");
            assert_eq!(limit.resets_at_ms(NOW_MS), odd, "said as it was");
        }
    }
}
