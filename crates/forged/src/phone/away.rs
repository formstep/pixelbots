//! The phones that aren't let in, or not for long (docs/spec-relay.md §4.5,
//! step 7, and §4.6): who was paired, hasn't come back by its own door yet
//! and still has time to, and who is to be removed, for that or because you
//! said so.
//!
//! It only keeps count of them. Taking one out of `phone.toml`, closing its
//! door and telling anybody is `state`'s.

use super::paired::Paired;
use super::pairing::Wait;
use jiff::Timestamp;
use std::collections::BTreeMap;

pub(super) struct Away {
    /// Paired by a forged that stopped before they came back, each with its
    /// wait once its door is open.
    unseen: BTreeMap<u32, Option<Wait>>,
    /// Nobody lets them in any more. Each stays here until it's out of the
    /// file, with why it isn't once that was tried.
    leaving: BTreeMap<u32, Option<String>>,
    /// The one of them whose pairing is told so once it's removed.
    not_back: Option<u32>,
}

impl Away {
    /// As a forged that starts finds them in the file.
    pub(super) fn of(paired: &Paired) -> Self {
        let unseen = paired.phones().iter().filter(|phone| phone.seen.is_none());
        Self {
            unseen: unseen.map(|phone| (phone.number, None)).collect(),
            leaving: BTreeMap::new(),
            not_back: None,
        }
    }

    // ----------------------------------------------------- still have time

    /// The relay has the doors open now: they can come back.
    pub(super) fn doors_are_open(&mut self, now: Timestamp) {
        for wait in self.unseen.values_mut() {
            wait.get_or_insert(Wait::for_a_phone(now));
        }
    }

    /// Whether phone `number` has its 30 seconds now, after a restart.
    #[cfg(test)]
    pub(super) fn is_waited_for(&self, number: u32) -> bool {
        self.unseen.get(&number).is_some_and(Option::is_some)
    }

    /// When the first of them had its 30 seconds.
    pub(super) fn until(&self) -> Option<Timestamp> {
        let waits = self.unseen.values().flatten();
        waits.map(|wait| wait.until()).min()
    }

    /// Phone `number` is back, and that's saved.
    pub(super) fn came_back(&mut self, number: u32) {
        self.unseen.remove(&number);
    }

    // ---------------------------------------------------- are to be removed

    /// The time is `now`: those that had their 30 seconds are to go.
    pub(super) fn tick(&mut self, now: Timestamp) {
        let is_late = |wait: &Option<Wait>| wait.is_some_and(|wait| wait.is_over(now));
        let late = self.unseen.iter().filter(|(_, wait)| is_late(wait));
        let late: Vec<u32> = late.map(|(number, _)| *number).collect();
        for number in late {
            self.gives_up(number);
        }
    }

    /// Those from before a restart are to go now, however long they had.
    pub(super) fn give_up_unseen(&mut self) {
        let unseen: Vec<u32> = self.unseen.keys().copied().collect();
        for number in unseen {
            self.gives_up(number);
        }
    }

    /// Phone `number` didn't come back to the pairing that's open, which is
    /// told so once the phone is removed.
    pub(super) fn didnt_come_back(&mut self, number: u32) {
        self.gives_up(number);
        self.not_back = Some(number);
    }

    fn gives_up(&mut self, number: u32) {
        tracing::info!(number, "a phone didn't come back");
        self.shut_out(number);
    }

    /// Phone `number` is to go: from here on nobody lets it in.
    pub(super) fn shut_out(&mut self, number: u32) {
        self.unseen.remove(&number);
        self.leaving.entry(number).or_default();
    }

    /// Whether phone `number` is to be removed, so that nobody lets it in.
    pub(super) fn is_leaving(&self, number: u32) -> bool {
        self.leaving.contains_key(&number)
    }

    pub(super) fn is_any_leaving(&self) -> bool {
        !self.leaving.is_empty()
    }

    pub(super) fn leaving(&self) -> Vec<u32> {
        self.leaving.keys().copied().collect()
    }

    /// Phone `number` can't be removed yet, and `why`. Whether the log is
    /// still to say so.
    pub(super) fn cant_be_removed(&mut self, number: u32, why: String) -> bool {
        self.leaving.insert(number, Some(why)).flatten().is_none()
    }

    /// Why phone `number` is still in the file, if it's to be removed and
    /// couldn't be.
    pub(super) fn why_still_there(&self, number: u32) -> Option<&str> {
        self.leaving.get(&number)?.as_deref()
    }

    /// Phone `number` is out of the file. Whether its pairing is to be told.
    pub(super) fn removed(&mut self, number: u32) -> bool {
        self.leaving.remove(&number);
        self.not_back.take_if(|its| *its == number).is_some()
    }
}
