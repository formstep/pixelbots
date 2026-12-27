//! Your Claude usage limit, reached in the middle of a run: the run waits
//! until it resets, and then goes on or asks you, as you switched
//! ([`after_limit`]).

use crate::after_limit;
use crate::host::post_limit;
use crate::runs::agent::Agent;
use forge_store::messages::LimitTold;
use forge_store::runs::{Run, at_limit};
use forge_store::{Connection, StoreError, messages};
use std::collections::HashMap;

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

/// When the limit resets by Claude Code's own word, from the two times
/// [`Agent::wait_for_limit`] keeps: a reset that was said is before the end
/// of the wait. If none was, both are when Forge tries again, which says
/// nothing of the limit.
fn said_reset(resets_at_ms: i64, over_at_ms: i64) -> Option<i64> {
    (resets_at_ms < over_at_ms).then_some(resets_at_ms)
}

/// When your limit resets for each run that waits for it, by the run's id;
/// none for one where Claude Code didn't say.
pub fn said_resets(conn: &Connection) -> Result<HashMap<String, i64>, StoreError> {
    let mut resets = HashMap::new();
    for (run, over_at_ms) in at_limit::waiting_for_reset(conn)? {
        let told = messages::limit_told(conn, &run)?;
        if let Some(at_ms) = told.and_then(|told| said_reset(told.resets_at_ms, over_at_ms)) {
            resets.insert(run, at_ms);
        }
    }
    Ok(resets)
}

/// The runs that ask whether they may go on, each with the time from which
/// on a word that your limit has reset is about its limit too.
pub fn asking(conn: &Connection) -> Result<Vec<(Run, i64)>, StoreError> {
    let asks = at_limit::that_ask(conn)?.into_iter();
    let since = asks.map(|run| {
        let told = messages::limit_told(conn, &run.id)?;
        let from_ms = told.map_or(run.updated_at_ms, told_from);
        Ok((run, from_ms))
    });
    since.collect()
}

/// From its reset on, such a word is about the limit `told` is of. If Claude
/// Code didn't say when that is, from when it was reached: runs that try
/// again an hour after each stopped are stopped by the same one.
fn told_from(told: LimitTold) -> i64 {
    if told.resets_at_ms == told.at_ms + UNSAID_MS {
        told.at_ms
    } else {
        told.resets_at_ms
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
    use crate::runs::agent::tests::driven;
    use forge_core::run::RunStatus;
    use forge_store::runs;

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

    /// Both kinds as a run writes them and as they're read again, one after
    /// the other on the same run: what's kept tells them apart only by how
    /// the two times stand to each other, so another minute or hour has to
    /// pass here.
    #[tokio::test]
    async fn a_reset_is_known_only_if_claude_code_said_it() {
        let (_home, agent) = driven().await;
        let in_ten_minutes = agent.daemon.now_ms() / 1000 + 600;
        for (resets_at, waits_ms) in [
            (Some(in_ten_minutes), 660_000),
            (None, 3_600_000),
            (Some(in_ten_minutes), 660_000),
        ] {
            let before = agent.daemon.now_ms();
            let limit = Limit { resets_at };
            agent.wait_for_limit(limit).await.expect("it waits");

            let read = |c: &Connection| Ok((said_resets(c)?, at_limit::waiting_for_reset(c)?));
            let (known, waiting) = agent.host.store.read(read).await.expect("read");
            let said = resets_at.map(|at| ("r".to_string(), at * 1000));
            assert_eq!(known, said.into_iter().collect(), "{resets_at:?}");
            let [(_, over_at_ms)] = waiting[..] else {
                panic!("one run waits: {waiting:?}");
            };
            // The said reset is in whole seconds, and the clock goes on.
            let waited = over_at_ms - before;
            let about = waits_ms - 1000..=waits_ms + 30_000;
            assert!(about.contains(&waited), "{resets_at:?}: {waited}");

            let goes_on = |tx: &mut forge_store::Tx<'_>| {
                runs::set_status(tx, "r", RunStatus::Running, None, None).map(drop)
            };
            agent.host.write(1, goes_on).await.expect("it runs");
            let known = agent.host.store.read(said_resets).await.expect("read");
            assert!(known.is_empty(), "it waits no more: {known:?}");
        }
    }
}
