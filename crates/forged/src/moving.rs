//! The runs with a command line under way, whose moves of refs aren't
//! written yet (ADR 13). The automation engine reads them after it lists a
//! project's branches: a move no written one explains is such a run's.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Which runs have a command under way, each how many times.
#[derive(Debug, Default)]
pub struct Moving(Mutex<HashMap<String, usize>>);

/// A run's command under way, until this is dropped: after the write that
/// keeps what it moved.
#[derive(Debug)]
#[must_use = "the command is under way only while this is kept"]
pub struct UnderWay {
    moving: Arc<Moving>,
    run_id: String,
}

impl Moving {
    /// The run `run_id` starts a command line.
    pub fn start(self: &Arc<Self>, run_id: &str) -> UnderWay {
        *self.lock().entry(run_id.to_owned()).or_default() += 1;
        UnderWay {
            moving: Arc::clone(self),
            run_id: run_id.to_owned(),
        }
    }

    /// The runs with a command under way now.
    pub fn now(&self) -> Vec<String> {
        self.lock().keys().cloned().collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, usize>> {
        // A count is never left half-changed.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        let mut all = self.moving.lock();
        if let Some(n) = all.get_mut(&self.run_id) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.run_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run is under way while any of its commands is.
    #[test]
    fn a_run_is_under_way_until_its_last_command_is_written() {
        let moving = Arc::new(Moving::default());
        let first = moving.start("r1");
        let second = moving.start("r1");
        assert_eq!(moving.now(), ["r1"]);
        drop(first);
        assert_eq!(moving.now(), ["r1"]);
        drop(second);
        assert!(moving.now().is_empty());
    }
}
