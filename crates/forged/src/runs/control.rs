//! The handle forged keeps to a run it's driving: how the run is told to
//! stop, and how your answer reaches it.
//!
//! An answer either goes to the run, when the run is holding a call open
//! for it, or starts the run again. Which of the two is decided under one
//! lock, so an answer given just as the run stops taking them is neither
//! lost nor acted on twice.

use forge_core::caller::Caller;
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Why a live run was told to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKind {
    /// You cancelled it, on this Mac or on a phone.
    Cancel(Caller),
    /// forged is shutting down cleanly; the run resumes on the next start.
    Suspend,
}

/// Whether a live run takes your answers itself: while its session makes
/// a call, an ask or a budget holds the call open, and your answer goes to
/// the run instead of starting it again.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Answers {
    /// The run isn't taking a call: an answer starts it again.
    #[default]
    Off,
    /// The run is taking a call and takes the answer to any ask it makes.
    Taken,
    /// An answer was handed over and not yet picked up.
    Given,
}

/// The handle the host keeps for each live run.
#[derive(Debug, Default)]
pub struct RunControl {
    token: CancellationToken,
    kind: Mutex<Option<StopKind>>,
    answers: Mutex<Answers>,
    answered: tokio::sync::Notify,
}

impl RunControl {
    /// From now on, until [`RunControl::close`], your answers go to the
    /// run. Set before an ask can exist, so no answer misses the run.
    pub(super) fn take_answers(&self) {
        *self.answers() = Answers::Taken;
    }

    /// Answers start the run again from now on; true if one was handed
    /// over and not picked up, which the run must then act on itself.
    pub(super) fn close(&self) -> bool {
        std::mem::take(&mut *self.answers()) == Answers::Given
    }

    /// Hand your answer to the run if it takes answers itself; false if it
    /// doesn't, so a new task must take the run on.
    pub fn deliver(&self) -> bool {
        let mut answers = self.answers();
        if *answers == Answers::Taken {
            *answers = Answers::Given;
            self.answered.notify_one();
            return true;
        }
        false
    }

    /// Wait for an answer and pick it up; the run still takes the next.
    pub(super) async fn answer(&self) {
        loop {
            let given = self.answered.notified();
            {
                let mut answers = self.answers();
                if *answers == Answers::Given {
                    *answers = Answers::Taken;
                    return;
                }
            }
            given.await;
        }
    }

    fn answers(&self) -> std::sync::MutexGuard<'_, Answers> {
        self.answers.lock().expect("run control lock poisoned")
    }

    /// Ask the run to stop; the first reason given wins. False means the
    /// caller must keep its newer cancellation in the store itself: the
    /// driver is already suspending and won't carry that cancellation.
    pub fn stop(&self, kind: StopKind) -> bool {
        let kept = *self
            .kind
            .lock()
            .expect("run control lock poisoned")
            .get_or_insert(kind);
        self.token.cancel();
        kept == kind
    }

    pub(super) fn stop_kind(&self) -> StopKind {
        self.kind
            .lock()
            .expect("run control lock poisoned")
            .unwrap_or(StopKind::Cancel(Caller::Mac))
    }

    pub(super) fn is_stopped(&self) -> bool {
        self.token.is_cancelled()
    }

    pub(super) async fn cancelled(&self) {
        self.token.cancelled().await;
    }

    /// Cancelled when the run is told to stop: for what the run starts and
    /// must stop with it, a command or a call to a server.
    pub(super) fn stopping(&self) -> &CancellationToken {
        &self.token
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    /// Whether `waiting` is done when looked at once, without waiting.
    fn done(waiting: impl Future<Output = ()>) -> bool {
        pin!(waiting).poll(&mut Context::from_waker(Waker::noop())) == Poll::Ready(())
    }

    /// A run that isn't holding a call open doesn't take your answer: the
    /// answer starts it again. While it holds one, the answer is its.
    #[test]
    fn an_answer_goes_to_the_run_only_while_it_takes_answers() {
        let control = RunControl::default();
        assert!(!control.deliver(), "nothing takes it yet");

        control.take_answers();
        assert!(control.deliver(), "the run takes it");
        assert!(!control.deliver(), "one is handed over already");
    }

    /// An answer handed over before the run waits for one is there when
    /// it does, and the run takes the next one too.
    #[test]
    fn an_answer_given_before_the_run_waits_is_picked_up() {
        let control = RunControl::default();
        control.take_answers();
        assert!(control.deliver());

        assert!(done(control.answer()), "it's picked up at once");
        assert!(!done(control.answer()), "and only once");
        assert!(control.deliver(), "the run takes the next");
    }

    /// A run waiting for your answer goes on when it's given.
    #[tokio::test]
    async fn a_run_waiting_for_an_answer_goes_on_when_its_given() {
        let control = std::sync::Arc::new(RunControl::default());
        control.take_answers();
        let waiting = tokio::spawn({
            let control = std::sync::Arc::clone(&control);
            async move { control.answer().await }
        });
        tokio::task::yield_now().await;
        assert!(!waiting.is_finished(), "nothing was given yet");

        assert!(control.deliver());
        tokio::time::timeout(std::time::Duration::from_secs(10), waiting)
            .await
            .expect("the answer wakes it")
            .expect("it goes on");
    }

    /// An answer handed over as the run stops taking them is the run's to
    /// act on, said once; the next answer starts the run again.
    #[test]
    fn an_answer_not_picked_up_is_told_when_the_run_stops_taking_them() {
        let control = RunControl::default();
        control.take_answers();
        assert!(!control.close(), "none was given");

        control.take_answers();
        assert!(control.deliver());
        assert!(control.close(), "one was given and not picked up");
        assert!(!control.close(), "said once");
        assert!(!control.deliver(), "the next starts the run again");
    }

    /// The first reason to stop stays: a cancel that comes while forged
    /// shuts down doesn't turn a run that goes on later into a cancelled
    /// one, nor the other way round.
    #[test]
    fn the_first_reason_to_stop_a_run_is_kept() {
        let cancel = |by| StopKind::Cancel(by);
        let control = RunControl::default();
        assert!(!control.is_stopped());
        assert!(!done(control.cancelled()));

        assert!(control.stop(StopKind::Suspend));
        assert!(
            !control.stop(cancel(Caller::Mac)),
            "the caller must keep the cancel itself"
        );
        assert!(control.is_stopped());
        assert!(done(control.cancelled()));
        assert_eq!(control.stop_kind(), StopKind::Suspend);

        let cancelled = RunControl::default();
        cancelled.stop(cancel(Caller::Phone(1)));
        cancelled.stop(StopKind::Suspend);
        cancelled.stop(cancel(Caller::Mac));
        assert_eq!(cancelled.stop_kind(), cancel(Caller::Phone(1)));
    }
}
