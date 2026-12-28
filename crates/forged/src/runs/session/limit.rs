//! Your Claude usage limit, reached in the middle of a run: the run waits
//! until it resets, and then goes on or asks you, as you switched
//! ([`after_limit`]).

use crate::after_limit;
use crate::host::post_limit;
use crate::runs::agent::Agent;
use forge_store::messages::{LimitReset, LimitTold};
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
    fn reset(self, now_ms: i64) -> LimitReset {
        match self.resets_at {
            Some(at) => LimitReset::Said(at.saturating_mul(1000)),
            None => LimitReset::RetryAt(self.over_at_ms(now_ms)),
        }
    }
}

/// When your limit resets for each run that waits for it, by the run's id;
/// none for one where Claude Code didn't say.
pub fn said_resets(conn: &Connection) -> Result<HashMap<String, i64>, StoreError> {
    let mut resets = HashMap::new();
    for (run, over_at_ms) in at_limit::waiting_for_reset(conn)? {
        let Some(told) = messages::limit_told(conn, &run)? else {
            continue;
        };
        let said = match told.reset {
            LimitReset::Said(at) => Some(at),
            // Older notices have no provenance. While a run still waits,
            // its deadline distinguishes a said reset from a retry time.
            LimitReset::Unrecorded(at) if at < over_at_ms => Some(at),
            _ => None,
        };
        if let Some(at) = said {
            resets.insert(run, at);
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
    match told.reset {
        LimitReset::RetryAt(_) => told.at_ms,
        // Once it asks, an old run has lost its deadline. Don't guess from
        // its time: an extra notification is better than missing a reset.
        LimitReset::Said(at) | LimitReset::Unrecorded(at) => at,
    }
}

impl Agent {
    /// The subscription's limit is reached: the run waits until it resets,
    /// also if forged stops first.
    pub(super) async fn wait_for_limit(&self, limit: Limit) -> Result<(), StoreError> {
        let run = self.run.clone();
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let now_ms = self.daemon.now_ms();
        let (over_at_ms, reset) = (limit.over_at_ms(now_ms), limit.reset(now_ms));
        self.host
            .write(now_ms, move |tx| {
                at_limit::waits_for_reset(tx, &run.id, over_at_ms)?;
                post_limit(tx, &notice_id, &run, reset)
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
        assert_eq!(said.reset(NOW_MS).at_ms(), NOW_MS + 600_000);
        let unsaid = Limit { resets_at: None };
        assert_eq!(unsaid.over_at_ms(NOW_MS), NOW_MS + 3_600_000);
        assert_eq!(unsaid.reset(NOW_MS).at_ms(), NOW_MS + 3_600_000);
    }

    /// A reset Claude Code says is already past, or absurdly far off,
    /// neither goes back in time nor overflows.
    #[test]
    fn an_odd_reset_time_is_still_a_time_to_go_on_at() {
        let past = Limit {
            resets_at: Some(NOW_MS / 1000 - 600),
        };
        assert_eq!(past.over_at_ms(NOW_MS), NOW_MS + 60_000);
        assert_eq!(past.reset(NOW_MS).at_ms(), NOW_MS - 600_000);
        for odd in [i64::MAX, i64::MIN] {
            let limit = Limit {
                resets_at: Some(odd),
            };
            assert!(limit.over_at_ms(NOW_MS) > NOW_MS, "{odd}");
            assert_eq!(limit.reset(NOW_MS).at_ms(), odd, "said as it was");
        }
    }

    /// Before provenance was recorded, the deadline was enough to tell a
    /// said reset from a retry, but only while the run still waited for it.
    #[tokio::test]
    async fn an_old_notices_reset_is_known_while_its_deadline_is_kept() {
        let (_home, agent) = driven().await;
        let reset = agent.daemon.now_ms() / 1000 + 3600;
        for resets_at in [Some(reset), None] {
            agent
                .wait_for_limit(Limit { resets_at })
                .await
                .expect("waits");
            agent
                .host
                .write(1, |tx| {
                    tx.conn()
                        .execute("UPDATE messages SET limit_reset_said = NULL", [])?;
                    Ok(())
                })
                .await
                .expect("an older notice");
            let known = agent.host.store.read(said_resets).await.expect("read");
            let said = resets_at.map(|at| ("r".to_string(), at * 1000));
            assert_eq!(known, said.into_iter().collect());
            agent
                .host
                .write(1, |tx| {
                    runs::set_status(tx, "r", RunStatus::Running, None, None).map(drop)
                })
                .await
                .expect("runs again");
        }
    }

    /// Both kinds as a run writes them and as they're read again, one after
    /// the other on the same run, including a reset exactly an hour away.
    #[tokio::test]
    async fn a_reset_is_known_only_if_claude_code_said_it() {
        let (_home, agent) = driven().await;
        let in_ten_minutes = agent.daemon.now_ms() / 1000 + 600;
        let in_an_hour = agent.daemon.now_ms() / 1000 + 3600;
        for (resets_at, waits_ms) in [
            (Some(in_ten_minutes), 660_000),
            (None, 3_600_000),
            (Some(in_an_hour), 3_660_000),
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
