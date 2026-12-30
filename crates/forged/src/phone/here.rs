//! Which paired phones are connected now.
//!
//! It has a lock of its own, held for a moment: a channel's task that ends
//! says so as it's dropped, and couldn't wait there for the phones' lock.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// By number, how many channels each has: a new one may come before the last
/// has ended.
#[derive(Clone, Default)]
pub(super) struct Here(Arc<Mutex<BTreeMap<u32, usize>>>);

impl Here {
    /// Phone `number` proved its key. It's here for as long as this is held.
    pub(super) fn comes(&self, number: u32) -> Stay {
        *self.lock().entry(number).or_default() += 1;
        tracing::info!(number, "a phone connected");
        Stay {
            number,
            here: self.clone(),
        }
    }

    pub(super) fn has(&self, number: u32) -> bool {
        self.lock().contains_key(&number)
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<u32, usize>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A phone's channel, from its handshake to its end, however that comes.
pub(super) struct Stay {
    number: u32,
    here: Here,
}

impl Drop for Stay {
    fn drop(&mut self) {
        let mut here = self.here.lock();
        if let Some(channels) = here.get_mut(&self.number) {
            *channels -= 1;
            if *channels == 0 {
                here.remove(&self.number);
            }
        }
        drop(here);
        tracing::info!(number = self.number, "a phone left");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_is_here_until_its_last_channel_ends() {
        let here = Here::default();
        let older = here.comes(1);
        let newer = here.comes(1);
        assert!(here.has(1));
        assert!(!here.has(2));
        drop(older);
        assert!(here.has(1), "it came again");
        drop(newer);
        assert!(!here.has(1));
    }
}
