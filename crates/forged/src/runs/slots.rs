//! A run's place among those running at once (spec §14.1): one of forged's,
//! across every factory, and one of its factory's
//! (`budgets.max_concurrent_runs`). A run that waits for you holds neither.
//!
//! The factory's number follows its config: a reload that changes it holds
//! for the runs that take a place from then on, and those running keep
//! theirs until they give it back.

use super::RunControl;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// The places a factory's runs take to run at once.
#[derive(Debug)]
pub struct FactorySlots {
    free: Arc<Semaphore>,
    limit: Mutex<Limit>,
}

#[derive(Debug)]
struct Limit {
    /// The runs that may run at once.
    runs: usize,
    /// Places running runs hold that the limit no longer has: each goes,
    /// instead of becoming free, as its run gives it back.
    owed: usize,
}

impl FactorySlots {
    pub fn new(runs: usize) -> Self {
        Self {
            free: Arc::new(Semaphore::new(runs)),
            limit: Mutex::new(Limit { runs, owed: 0 }),
        }
    }

    /// Let `runs` run at once from now on.
    pub fn set_limit(&self, runs: usize) {
        let mut limit = self.limit();
        if runs >= limit.runs {
            let more = runs - limit.runs;
            let kept = more.min(limit.owed);
            limit.owed -= kept;
            self.free.add_permits(more - kept);
        } else {
            let fewer = limit.runs - runs;
            limit.owed += fewer - self.free.forget_permits(fewer);
        }
        limit.runs = runs;
    }

    /// Wait for a place.
    async fn take(self: &Arc<Self>) -> Option<FactorySlot> {
        let permit = Arc::clone(&self.free).acquire_owned().await.ok()?;
        Some(FactorySlot {
            permit: Some(permit),
            of: Arc::clone(self),
        })
    }

    fn limit(&self) -> MutexGuard<'_, Limit> {
        self.limit.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A factory's place, held by a run.
#[derive(Debug)]
struct FactorySlot {
    permit: Option<OwnedSemaphorePermit>,
    of: Arc<FactorySlots>,
}

impl Drop for FactorySlot {
    /// Give the place back, or let it go if the limit no longer has it:
    /// decided and done under the limit's lock, so a limit lowered at the
    /// same moment counts this place as free or as held, never as neither.
    fn drop(&mut self) {
        let mut limit = self.of.limit();
        let Some(permit) = self.permit.take() else {
            return;
        };
        if limit.owed > 0 {
            limit.owed -= 1;
            permit.forget();
        } else {
            drop(permit);
        }
    }
}

/// A run's places: forged's and its factory's.
#[derive(Debug)]
pub struct Slots {
    _forged: OwnedSemaphorePermit,
    _factory: FactorySlot,
}

/// Wait for a place in forged and one in the factory, unless the run is
/// stopped first.
pub async fn acquire(daemon: &Daemon, host: &FactoryHost, control: &RunControl) -> Option<Slots> {
    let both = async {
        let forged = Arc::clone(&daemon.run_slots).acquire_owned().await.ok()?;
        let factory = host.slots.take().await?;
        Some(Slots {
            _forged: forged,
            _factory: factory,
        })
    };
    tokio::select! {
        () = control.cancelled() => None,
        slots = both => slots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    /// Whether a place is free now, and it if so.
    fn take_now(slots: &Arc<FactorySlots>) -> Option<FactorySlot> {
        let mut taking = pin!(slots.take());
        match taking
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(slot) => slot,
            Poll::Pending => None,
        }
    }

    /// How many more runs could take a place now.
    fn free(slots: &Arc<FactorySlots>) -> usize {
        let mut taken = Vec::new();
        while let Some(slot) = take_now(slots) {
            taken.push(slot);
        }
        taken.len()
    }

    #[test]
    fn as_many_runs_as_the_limit_says_run_at_once() {
        let slots = Arc::new(FactorySlots::new(2));
        let (first, second) = (take_now(&slots), take_now(&slots));
        assert!(first.is_some() && second.is_some());
        assert!(take_now(&slots).is_none(), "a third waits");
        drop(first);
        assert!(take_now(&slots).is_some(), "until one ends");
    }

    #[test]
    fn a_raised_limit_lets_more_runs_in_at_once() {
        let slots = Arc::new(FactorySlots::new(1));
        let _running = take_now(&slots).expect("a place");
        slots.set_limit(3);
        assert_eq!(free(&slots), 2);
    }

    /// The runs that are running go on: the limit is met as they end.
    #[test]
    fn a_lowered_limit_holds_once_the_runs_above_it_end() {
        let slots = Arc::new(FactorySlots::new(4));
        let mut running: Vec<_> = (0..3).map(|_| take_now(&slots).expect("a place")).collect();
        slots.set_limit(1);
        assert_eq!(free(&slots), 0, "the free place is gone at once");
        running.pop();
        assert_eq!(free(&slots), 0, "two still run, one more than may");
        running.pop();
        assert_eq!(free(&slots), 0, "one runs, as many as may");
        running.pop();
        assert_eq!(free(&slots), 1, "and its place is free again");
    }

    /// Lowered and raised again while the runs above it still run: no
    /// place is lost, and none is counted twice.
    #[test]
    fn a_limit_changed_back_before_runs_end_is_the_limit_again() {
        let slots = Arc::new(FactorySlots::new(3));
        let running: Vec<_> = (0..3).map(|_| take_now(&slots).expect("a place")).collect();
        slots.set_limit(1);
        slots.set_limit(3);
        assert_eq!(free(&slots), 0, "three run, as many as may");
        drop(running);
        assert_eq!(free(&slots), 3);
        slots.set_limit(2);
        slots.set_limit(5);
        assert_eq!(free(&slots), 5);
    }
}
