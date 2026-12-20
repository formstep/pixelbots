//! Keeps forged's connections and pipes from the programs it starts (ADR 34).
//!
//! A program inherits every descriptor that isn't marked close-on-exec, and
//! macOS can't make a socket or a pipe that is marked from the start: it's
//! made, then marked. A program started in between keeps a copy for as long
//! as it lives. So one lock: while a descriptor is made nothing starts, and
//! while a program starts (with the pipes to it, which are made then) no
//! descriptor is made.
//!
//! It's here because it only works as the one lock of the process, and both
//! crates that start programs, `forge-mcp` and `forged`, can reach it here.
//! `forged/tests/descriptors.rs` fails if either does one of the two outside it.
//! What a library makes itself, such as the HTTP client's connections, isn't
//! under it.

use std::sync::{Mutex, PoisonError};
use std::task::{Context, Poll};

static MAKING: Mutex<()> = Mutex::new(());

/// Do `step`, one call that makes a descriptor or starts a program, while
/// nobody else does either.
///
/// It must not wait for anything, a program's end included, nor come back
/// here: both would hold up all of forged.
pub fn unshared<T>(step: impl FnOnce() -> T) -> T {
    let _alone = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
    step()
}

/// Wait for what `poll` gives, each try of it [`unshared`]: for a listener's
/// `poll_accept`. Only the tries hold the lock, not the wait between them.
pub async fn polled<T>(mut poll: impl FnMut(&mut Context<'_>) -> Poll<T>) -> T {
    std::future::poll_fn(|cx| unshared(|| poll(cx))).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    #[test]
    fn one_step_at_a_time() {
        let (inside, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| {
                    for _ in 0..50 {
                        unshared(|| {
                            most.fetch_max(inside.fetch_add(1, SeqCst) + 1, SeqCst);
                            std::thread::yield_now();
                            inside.fetch_sub(1, SeqCst);
                        });
                    }
                });
            }
        });
        assert_eq!(most.load(SeqCst), 1);
    }

    #[test]
    fn a_step_that_panicked_doesnt_stop_the_next() {
        let broke = std::thread::spawn(|| unshared(|| panic!("a step broke"))).join();
        assert!(broke.is_err());
        assert_eq!(unshared(|| 1), 1);
    }

    /// Were the lock held while it waits, the step between two tries would
    /// never end.
    #[test]
    fn a_wait_lets_others_go_on() {
        let mut tries = 0;
        let mut wait = std::pin::pin!(polled(|_| {
            tries += 1;
            if tries == 2 {
                Poll::Ready("there")
            } else {
                Poll::Pending
            }
        }));
        let mut cx = Context::from_waker(std::task::Waker::noop());
        assert_eq!(wait.as_mut().poll(&mut cx), Poll::Pending);
        assert_eq!(unshared(|| 1), 1);
        assert_eq!(wait.as_mut().poll(&mut cx), Poll::Ready("there"));
    }
}
