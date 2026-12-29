//! Telling you, once, that your Claude limit has reset and that the runs it
//! stopped ask whether they may go on (spec §7.2).
//!
//! The limit is yours, not a factory's, so one notification is for the runs
//! of all factories. When you were last told is kept in forged's own folder
//! (`limit_told.toml`): a run of the same reset that asks later, or after a
//! restart, tells you nothing new.

use crate::daemon::Daemon;
use crate::platform::notify::Notice;
use crate::runs;
use forge_store::StoreError;
use forge_store::runs::at_limit;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file, in forged's folder.
const FILE: &str = "limit_told.toml";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitToldToml {
    told_at_ms: i64,
}

/// When you were last told of a reset.
#[derive(Debug)]
pub(super) struct Resets {
    path: PathBuf,
    told_at_ms: Option<i64>,
}

/// A run that asks whether it may go on.
#[derive(Debug)]
struct Asks {
    factory: String,
    bot: String,
    card: Option<i64>,
}

impl Resets {
    /// Read `limit_told.toml` in `dir`. One that doesn't read costs you a
    /// second notification at most (said in the log).
    pub(super) fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let told_at_ms = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<LimitToldToml>(&text)
                .inspect_err(|e| tracing::warn!("limit_told.toml doesn't read: {e}"))
                .ok()
                .map(|file| file.told_at_ms),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                tracing::warn!("limit_told.toml can't be read: {e}");
                None
            }
        };
        Self { path, told_at_ms }
    }

    /// Tell of the runs that ask, in every factory, if one of them is of a
    /// reset you weren't told of. With the switch on none is told of: what
    /// asks then is about to go on.
    pub(super) async fn look(&mut self, daemon: &Daemon) -> Result<(), StoreError> {
        let goes_on = daemon.after_limit.held().await;
        if *goes_on {
            return Ok(());
        }
        let now_ms = daemon.now_ms();
        let (mut asks, mut news) = (Vec::new(), false);
        for host in daemon.hosts() {
            let read = |c: &_| Ok((runs::asking(c)?, at_limit::waiting_for_reset(c)?));
            let (asking, waiting) = host.store.read(read).await?;
            // The runs of one reset come to ask one after another: until
            // each that's due by now does, the next look counts them.
            let due = waiting.iter().any(|(_, over_at_ms)| *over_at_ms <= now_ms);
            let just_asked = asking.iter().any(|(run, _)| run.updated_at_ms > now_ms);
            if due || just_asked {
                return Ok(());
            }
            for (run, told_from_ms) in asking {
                news |= self.told_at_ms.is_none_or(|told| told < told_from_ms);
                asks.push(Asks {
                    factory: host.id.clone(),
                    bot: run.bot,
                    card: run.card,
                });
            }
        }
        if let Some(notice) = notice(&asks).filter(|_| news) {
            match daemon.cfg.notices.show(notice).await {
                Ok(()) => self.told(now_ms).await,
                Err(e) => tracing::warn!(error = %e, "a notification wasn't shown"),
            }
        }
        Ok(())
    }

    /// You were told at `now_ms`. If that can't be kept, it holds until
    /// forged stops.
    async fn told(&mut self, now_ms: i64) {
        self.told_at_ms = Some(now_ms);
        let path = self.path.clone();
        let kept = tokio::task::spawn_blocking(move || write(&path, now_ms)).await;
        if let Err(e) = kept.map_err(std::io::Error::other).flatten() {
            tracing::error!(error = %e, "that you were told of a reset isn't kept");
        }
    }
}

/// Keep `told_at_ms` in `path`, written beside it and renamed over it.
fn write(path: &Path, told_at_ms: i64) -> std::io::Result<()> {
    let text = toml::to_string(&LimitToldToml { told_at_ms }).map_err(std::io::Error::other)?;
    let next = path.with_extension("toml.tmp");
    std::fs::write(&next, text)?;
    std::fs::rename(&next, path)
}

/// One notification for all of `asks`, which are in the order of their
/// factories, if there are any.
fn notice(asks: &[Asks]) -> Option<Notice> {
    let who = match asks {
        [] => return None,
        [one] => match one.card {
            Some(card) => format!("#{card}"),
            None => one.bot.clone(),
        },
        many => format!("{} runs", many.len()),
    };
    let mut factories: Vec<&str> = asks.iter().map(|asks| asks.factory.as_str()).collect();
    factories.dedup();
    Some(Notice {
        title: "Claude's limit has reset".into(),
        subtitle: factories.join(", "),
        body: format!("May {who} go on? Open Forge to answer."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::after_limit;
    use crate::daemon::DaemonConfig;
    use crate::host::{FactoryHost, post_limit};
    use crate::platform::notify::Notices;
    use crate::routines::Here;
    use crate::testing::{FACTORY, config, new_run};
    use forge_core::Clock;
    use forge_core::run::RunStatus;
    use forge_store::messages::LimitReset;
    use forge_store::runs::at_limit::AfterReset;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};
    use tokio::sync::mpsc::UnboundedReceiver;

    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    /// When the limit of these tests resets.
    const RESET: i64 = 1_800_000_000_000;

    #[derive(Debug)]
    struct At(AtomicI64);

    impl Clock for At {
        fn now_ms(&self) -> i64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    /// forged with the switch off and two factories, `test-factory` and
    /// `zeta`, whose notifications come to `shown`.
    struct Mac {
        home: tempfile::TempDir,
        clock: Arc<At>,
        daemon: Arc<Daemon>,
        shown: UnboundedReceiver<Notice>,
        resets: Resets,
    }

    impl Mac {
        async fn new() -> Self {
            let home = tempfile::tempdir().expect("a home");
            let clock = Arc::new(At(AtomicI64::new(RESET - HOUR)));
            let (to, shown) = tokio::sync::mpsc::unbounded_channel();
            let daemon = Daemon::start(DaemonConfig {
                notices: Notices::Told(to),
                here: Here {
                    clock: Arc::clone(&clock) as Arc<dyn Clock>,
                    ..Here::default()
                },
                ..config(home.path())
            });
            let daemon = daemon.await.expect("forged starts");
            after_limit::switch(&daemon, false).await.expect("off");
            for id in [FACTORY, "zeta"] {
                let factory = home.path().join(id);
                forge_testkit::write_factory(&factory);
                let toml = forge_testkit::FORGE_TOML.replace(FACTORY, id);
                forge_testkit::write(&factory, "forge.toml", &toml);
                daemon.register(id, &factory).await.expect("registered");
            }
            let resets = Resets::open(home.path());
            Self {
                home,
                clock,
                daemon,
                shown,
                resets,
            }
        }

        fn host(&self, factory: &str) -> Arc<FactoryHost> {
            self.daemon.host(factory).expect("registered")
        }

        fn is_at(&self, ms: i64) {
            self.clock.0.store(ms, Ordering::SeqCst);
        }

        /// Run `run` reached the limit at `at_ms`, with a said reset.
        async fn stops(&self, run: (&str, &'static str), at_ms: i64, resets_at_ms: i64) {
            self.stops_with(run, at_ms, LimitReset::Said(resets_at_ms))
                .await;
        }

        /// Keep a run's notice, with its reset or retry time.
        async fn stops_with(
            &self,
            (factory, id): (&str, &'static str),
            at_ms: i64,
            reset: LimitReset,
        ) {
            let host = self.host(factory);
            let resets_at_ms = reset.at_ms();
            let stopped = host.write(at_ms, move |tx| {
                forge_store::snapshots::put(tx, "snap", "{}")?;
                let run = forge_store::runs::insert(tx, new_run(id, "developer", "all"))?;
                forge_store::runs::set_status(tx, id, RunStatus::Running, None, None)?;
                at_limit::waits_for_reset(tx, id, resets_at_ms + MINUTE)?;
                post_limit(tx, &format!("{id} stopped"), &run, reset)
            });
            stopped.await.expect("it waits");
        }

        /// The wait of `id` for `resets_at_ms` is over, and it asks.
        async fn asks(&self, (factory, id): (&str, &'static str), resets_at_ms: i64) {
            let over_at_ms = resets_at_ms + MINUTE;
            let host = self.host(factory);
            let asked = host.write(self.daemon.now_ms(), move |tx| {
                at_limit::has_reset(tx, id, over_at_ms, AfterReset::AsksYou)
            });
            asked.await.expect("written").expect("it waited");
        }

        /// What a look has you told.
        async fn told(&mut self) -> Option<Notice> {
            self.resets.look(&self.daemon).await.expect("looked");
            let notice = self.shown.try_recv().ok();
            assert!(self.shown.try_recv().is_err(), "one at most");
            notice
        }
    }

    fn says(subtitle: &str, body: &str) -> Notice {
        Notice {
            title: "Claude's limit has reset".into(),
            subtitle: subtitle.into(),
            body: body.into(),
        }
    }

    #[test]
    fn a_notice_names_a_card_or_a_bot_or_counts_and_each_factory_once() {
        let asks = |factory: &str, card| Asks {
            factory: factory.into(),
            bot: "developer".into(),
            card,
        };
        let (on_a_card, without) = (|| asks("acme", Some(83)), || asks("acme", None));
        for (runs, told) in [
            (vec![], None),
            (
                vec![on_a_card()],
                Some(says("acme", "May #83 go on? Open Forge to answer.")),
            ),
            (
                vec![without()],
                Some(says("acme", "May developer go on? Open Forge to answer.")),
            ),
            (
                vec![on_a_card(), without(), asks("shop", None)],
                Some(says(
                    "acme, shop",
                    "May 3 runs go on? Open Forge to answer.",
                )),
            ),
        ] {
            assert_eq!(notice(&runs), told);
        }
    }

    #[tokio::test]
    async fn the_runs_of_one_reset_are_one_notification_in_all_factories() {
        let mut mac = Mac::new().await;
        let (a, b, late) = ((FACTORY, "a"), ("zeta", "b"), ("zeta", "late"));
        for run in [a, b] {
            mac.stops(run, RESET - HOUR, RESET).await;
        }
        assert_eq!(mac.told().await, None, "it hasn't reset");

        mac.is_at(RESET + MINUTE);
        mac.asks(b, RESET).await;
        assert_eq!(mac.told().await, None, "another is about to ask");
        mac.asks(a, RESET).await;
        let both = says(
            "test-factory, zeta",
            "May 2 runs go on? Open Forge to answer.",
        );
        assert_eq!(mac.told().await, Some(both));
        assert_eq!(mac.told().await, None, "once");

        mac.is_at(RESET + 2 * MINUTE);
        mac.stops(late, RESET + MINUTE, RESET).await;
        mac.asks(late, RESET).await;
        assert_eq!(mac.told().await, None, "of the same reset");
        mac.resets = Resets::open(mac.home.path());
        assert_eq!(mac.told().await, None, "after a restart");

        let (next, after) = ((FACTORY, "next"), RESET + 5 * HOUR);
        mac.stops(next, RESET + HOUR, after).await;
        mac.is_at(after + MINUTE);
        mac.asks(next, after).await;
        assert!(mac.told().await.is_some(), "of the next one");
    }

    /// Hold the writer after display, then stop the background task as a
    /// clean restart does. The new notifier must not read an older receipt.
    #[test]
    fn a_clean_restart_waits_for_the_displayed_resets_receipt() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .expect("a runtime with one writer thread");
        runtime.block_on(async {
            let mut mac = Mac::new().await;
            for run in [(FACTORY, "a"), ("zeta", "b")] {
                mac.stops(run, RESET - HOUR, RESET).await;
                mac.is_at(RESET + MINUTE);
                mac.asks(run, RESET).await;
            }
            let (entered, blocked) = tokio::sync::oneshot::channel();
            let (release, until) = std::sync::mpsc::channel();
            let writer = tokio::task::spawn_blocking(move || {
                entered.send(()).expect("the test waits for the writer");
                // Dropping release also frees the thread if an assertion fails.
                let _ = until.recv();
            });
            blocked.await.expect("the only writer thread is held");

            let telling = crate::notifier::start(Arc::clone(&mac.daemon));
            assert_eq!(
                mac.shown.recv().await,
                Some(says(
                    "test-factory, zeta",
                    "May 2 runs go on? Open Forge to answer."
                ))
            );
            mac.daemon.drain(std::time::Duration::ZERO).await;
            let mut stopping = std::pin::pin!(telling.stop());
            std::future::poll_fn(|cx| {
                use std::future::Future;
                assert!(
                    stopping.as_mut().poll(cx).is_pending(),
                    "shutdown waits for the receipt"
                );
                std::task::Poll::Ready(())
            })
            .await;
            assert_eq!(
                Resets::open(mac.home.path()).told_at_ms,
                None,
                "the displayed receipt is still queued"
            );
            release.send(()).expect("let the receipt be written");
            writer.await.expect("the writer is free");
            stopping.await;
            assert_eq!(
                Resets::open(mac.home.path()).told_at_ms,
                Some(RESET + MINUTE),
                "kept before shutdown finishes"
            );
            mac.resets = Resets::open(mac.home.path());
            assert_eq!(mac.told().await, None, "you were told before");

            let after = RESET + 5 * HOUR;
            mac.stops((FACTORY, "next"), RESET + HOUR, after).await;
            mac.is_at(after + MINUTE);
            mac.asks((FACTORY, "next"), after).await;
            assert!(mac.told().await.is_some(), "a genuine later reset");
        });
    }

    #[tokio::test]
    async fn a_said_reset_exactly_an_hour_away_isnt_an_estimate() {
        let mut mac = Mac::new().await;
        let earlier = (FACTORY, "earlier");
        let later = ("zeta", "later");
        mac.stops(later, RESET - HOUR, RESET).await;
        mac.stops(earlier, RESET - HOUR, RESET - 30 * MINUTE).await;
        mac.is_at(RESET - 29 * MINUTE);
        mac.asks(earlier, RESET - 30 * MINUTE).await;
        assert!(mac.told().await.is_some(), "the earlier reset");

        mac.is_at(RESET + MINUTE);
        mac.asks(later, RESET).await;
        assert!(
            mac.told().await.is_some(),
            "the explicitly said later reset"
        );
    }

    #[tokio::test]
    async fn an_old_reset_exactly_an_hour_away_isnt_guessed_to_be_an_estimate() {
        let mut mac = Mac::new().await;
        let earlier = (FACTORY, "earlier");
        let later = ("zeta", "later");
        mac.stops_with(later, RESET - HOUR, LimitReset::Unrecorded(RESET))
            .await;
        mac.stops(earlier, RESET - HOUR, RESET - 30 * MINUTE).await;
        mac.is_at(RESET - 29 * MINUTE);
        mac.asks(earlier, RESET - 30 * MINUTE).await;
        assert!(mac.told().await.is_some(), "the earlier reset");

        mac.is_at(RESET + MINUTE);
        mac.asks(later, RESET).await;
        assert!(
            mac.told().await.is_some(),
            "don't suppress an old run's reset"
        );
    }

    /// One factory was read before the clock reached the end of the wait,
    /// and another after it: the first's run isn't counted yet.
    #[tokio::test]
    async fn a_run_that_came_to_ask_during_the_look_is_left_to_the_next() {
        let mut mac = Mac::new().await;
        let run = (FACTORY, "a");
        mac.stops(run, RESET - HOUR, RESET).await;
        mac.is_at(RESET + MINUTE);
        mac.asks(run, RESET).await;
        mac.is_at(RESET + MINUTE - 1);
        assert_eq!(mac.told().await, None);
        mac.is_at(RESET + MINUTE);
        assert!(mac.told().await.is_some());
    }

    /// Each tries again an hour after it stopped, so they ask at different
    /// times for one limit; one that stopped after you were told met
    /// another.
    #[tokio::test]
    async fn runs_whose_reset_wasnt_said_are_one_notification_too() {
        let mut mac = Mac::new().await;
        let stopped = [
            ("first", RESET, true),
            ("second", RESET + 20 * MINUTE, false),
            ("again", RESET + 2 * HOUR, true),
        ];
        for (id, at_ms, told) in stopped {
            let run = (FACTORY, id);
            mac.stops_with(run, at_ms, LimitReset::RetryAt(at_ms + HOUR))
                .await;
            mac.is_at(at_ms + HOUR + MINUTE);
            mac.asks(run, at_ms + HOUR).await;
            assert_eq!(mac.told().await.is_some(), told, "{id}");
        }
    }

    /// forged stopped as you switched it on, say, and the runs that ask are
    /// about to go on.
    #[tokio::test]
    async fn with_the_switch_on_youre_told_nothing() {
        let mut mac = Mac::new().await;
        let run = (FACTORY, "a");
        mac.stops(run, RESET - HOUR, RESET).await;
        mac.is_at(RESET + MINUTE);
        after_limit::switch(&mac.daemon, true).await.expect("on");
        mac.asks(run, RESET).await;
        assert_eq!(mac.told().await, None);
    }

    /// Stop the second factory's read after the first factory was selected.
    /// Switching on must wait for selection AND dispatch, not overtake them.
    #[tokio::test]
    async fn switching_on_waits_for_the_notification_to_be_dispatched() {
        use std::future::{Future, poll_fn};
        use std::task::Poll;

        let mut mac = Mac::new().await;
        let run = (FACTORY, "a");
        mac.stops(run, RESET - HOUR, RESET).await;
        mac.is_at(RESET + MINUTE);
        mac.asks(run, RESET).await;
        let daemon = Arc::clone(&mac.daemon);
        let first = mac.host(FACTORY);
        let second = mac.host("zeta");
        let (entered, blocked) = tokio::sync::oneshot::channel();
        let (release, until) = std::sync::mpsc::channel();
        let mut read = std::pin::pin!(second.store.read(move |_| {
            entered.send(()).expect("the test waits for the read");
            until
                .recv()
                .map_err(|e| StoreError::Corrupt(e.to_string()))?;
            Ok(())
        }));
        poll_fn(|cx| {
            assert!(read.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        blocked.await.expect("the second factory's store is held");

        let mut look = std::pin::pin!(mac.resets.look(&daemon));
        poll_fn(|cx| {
            assert!(look.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        first.store.read(|_| Ok(())).await.expect("first read done");
        poll_fn(|cx| {
            assert!(look.as_mut().poll(cx).is_pending());
            let mut switch = std::pin::pin!(daemon.after_limit.goes_on());
            assert!(
                switch.as_mut().poll(cx).is_pending(),
                "selection holds the switch"
            );
            Poll::Ready(())
        })
        .await;

        let mut on = std::pin::pin!(after_limit::switch(&daemon, true));
        poll_fn(|cx| {
            assert!(on.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        release.send(()).expect("release the second factory");
        read.await.expect("the store is free");
        tokio::select! {
            biased;
            result = &mut on => panic!("switch overtook dispatch: {result:?}"),
            result = &mut look => result.expect("dispatched before switching"),
        }
        assert!(
            mac.shown.try_recv().is_ok(),
            "the notification was dispatched"
        );
        // Keep this test about the switch, without starting a bot afterwards.
        first
            .write(RESET + MINUTE, |tx| {
                forge_store::runs::set_status(tx, "a", RunStatus::Cancelled, None, None).map(drop)
            })
            .await
            .expect("stopped");
        on.await.expect("now switched on");
    }

    #[tokio::test]
    async fn a_run_you_stopped_isnt_told_of() {
        let mut mac = Mac::new().await;
        let run = (FACTORY, "a");
        mac.stops(run, RESET - HOUR, RESET).await;
        mac.is_at(RESET + MINUTE);
        mac.asks(run, RESET).await;
        let cancel = |tx: &mut forge_store::Tx<'_>| {
            forge_store::runs::set_status(tx, "a", RunStatus::Cancelled, None, None).map(drop)
        };
        let cancelled = mac.host(FACTORY).write(RESET + MINUTE, cancel).await;
        cancelled.expect("cancelled");
        assert_eq!(mac.told().await, None);
    }

    #[tokio::test]
    async fn a_failed_display_isnt_recorded_and_can_be_shown_later() {
        let mut mac = Mac::new().await;
        let run = (FACTORY, "a");
        mac.stops(run, RESET - HOUR, RESET).await;
        mac.is_at(RESET + MINUTE);
        mac.asks(run, RESET).await;
        mac.shown.close();
        assert_eq!(mac.told().await, None, "the sink refused it");
        assert_eq!(mac.resets.told_at_ms, None, "not delivered");
        assert_eq!(Resets::open(mac.home.path()).told_at_ms, None);
        assert!(!mac.home.path().join(FILE).exists(), "no premature receipt");

        let (to, shown) = tokio::sync::mpsc::unbounded_channel();
        Arc::get_mut(&mut mac.daemon)
            .expect("only the test owns forged")
            .cfg
            .notices = Notices::Told(to);
        mac.shown = shown;
        assert!(mac.told().await.is_some(), "shown when the sink recovers");
        mac.resets = Resets::open(mac.home.path());
        assert_eq!(mac.told().await, None, "now delivered");
    }

    /// A write or rename failure cannot undo display. Suppress duplicates
    /// in memory, but prefer another notice on restart to losing one.
    #[tokio::test]
    async fn a_failed_receipt_holds_until_restart_and_doesnt_hide_the_next_reset() {
        for blocked in [FILE, "limit_told.toml.tmp"] {
            let mut mac = Mac::new().await;
            let run = (FACTORY, "a");
            mac.stops(run, RESET - HOUR, RESET).await;
            mac.is_at(RESET + MINUTE);
            mac.asks(run, RESET).await;
            let path = mac.home.path().join(blocked);
            std::fs::create_dir(&path).expect("block writing or renaming the receipt");
            assert!(mac.told().await.is_some(), "display despite {blocked}");
            assert_eq!(mac.told().await, None, "once while forged is running");
            assert_eq!(Resets::open(mac.home.path()).told_at_ms, None);

            std::fs::remove_dir(path).expect("the receipt can be written again");
            mac.resets = Resets::open(mac.home.path());
            assert!(mac.told().await.is_some(), "restart without a receipt");
            mac.resets = Resets::open(mac.home.path());
            assert_eq!(mac.told().await, None, "now kept");

            let after = RESET + 5 * HOUR;
            mac.stops(("zeta", "next"), RESET + HOUR, after).await;
            mac.is_at(after + MINUTE);
            mac.asks(("zeta", "next"), after).await;
            assert!(mac.told().await.is_some(), "a genuine later reset");
        }
    }

    /// Telling you twice is better than not at all.
    #[test]
    fn a_file_that_doesnt_read_tells_you_again() {
        let dir = tempfile::tempdir().expect("a folder");
        for broken in ["", "told_at_ms = \"noon\"", "[[["] {
            std::fs::write(dir.path().join(FILE), broken).expect("written");
            assert_eq!(Resets::open(dir.path()).told_at_ms, None, "{broken}");
        }
    }
}
