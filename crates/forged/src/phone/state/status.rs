//! What `phone.status` answers: the paired phones, how this Mac stands with
//! their relay, by whose door connecting fails, and what a removal still has
//! to do (docs/spec-relay.md §5.9).

use super::State;
use crate::phone::here::Here;
use crate::phone::paired::At;
use crate::phone::tries;
use forge_proto::{PhoneConnection, PhoneInfo, PhoneStatus, PhoneUnfinished};
use jiff::Timestamp;

impl State {
    /// A phone that's shut out isn't among the phones, though it may still
    /// be in the file: it's what's unfinished.
    pub(in crate::phone) fn status(&mut self, here: &Here, now: Timestamp) -> PhoneStatus {
        self.tick(now);
        let phones = self.paired.phones().iter();
        let phones = phones.filter(|phone| !self.away.is_leaving(phone.number));
        PhoneStatus {
            relay: self.paired.relay().map(ToString::to_string),
            connection: if self.doors().is_empty() {
                PhoneConnection::Off
            } else {
                self.standing.connection()
            },
            another_mac_ms: self.standing.another_mac().map(Timestamp::as_millisecond),
            signed_answers: self.paired.signed_answers(),
            phones: phones
                .map(|phone| PhoneInfo {
                    number: phone.number,
                    name: phone.name.as_str().to_string(),
                    paired_ms: phone.paired.as_millisecond(),
                    seen_ms: phone.seen.map(At::as_millisecond),
                    is_here: here.has(phone.number),
                })
                .collect(),
            failed: self
                .tries
                .often(now)
                .filter(|its| self.is_paired(its.number))
                .collect(),
            unfinished: self.unfinished(),
        }
    }

    /// A channel by phone `number`'s door ended before it had proved the
    /// phone's key, for this reason. That keeps nobody out: see `tries`.
    pub(in crate::phone) fn handshake_failed(&mut self, number: u32, why: &str, now: Timestamp) {
        // One that's removed is cut off, and nobody has to hear of it.
        if self.is_paired(number) {
            let this_hour = self.tries.failed(number, now);
            if tries::is_logged(this_hour) {
                tracing::info!(number, this_hour, "a phone's handshake failed: {why}");
            }
        }
    }

    /// A channel by the pairing door ended before any key was proven, for
    /// this reason. The log alone says so, with the limit it has for a phone.
    pub(in crate::phone) fn pairing_handshake_failed(&mut self, why: &str, now: Timestamp) {
        let this_hour = self.tries.pairing_failed(now);
        if tries::is_logged(this_hour) {
            tracing::info!(this_hour, "a pairing's handshake failed: {why}");
        }
    }

    /// A channel by the pairing door broke for this reason, once a key was
    /// proven. Any key is taken there, so it has the same limit.
    pub(in crate::phone) fn pairing_broke(&mut self, why: &str, now: Timestamp) {
        let this_hour = self.tries.pairing_broke(now);
        if tries::is_logged(this_hour) {
            tracing::info!(this_hour, "a pairing's channel was closed: {why}");
        }
    }

    /// How many handshakes are counted as failed, by whichever phone's door.
    #[cfg(test)]
    pub(in crate::phone) fn failures(&self) -> u32 {
        self.tries.all()
    }

    /// How many are by the pairing door.
    #[cfg(test)]
    pub(in crate::phone) fn pairing_failures(&self) -> u32 {
        self.tries.at_pairing()
    }

    /// How many broke there once a key was proven.
    #[cfg(test)]
    pub(in crate::phone) fn pairings_broken(&self) -> u32 {
        self.tries.broken_at_pairing()
    }

    /// What removals still have to do.
    pub(in crate::phone) fn unfinished(&self) -> Vec<PhoneUnfinished> {
        let in_file = self.away.leaving().into_iter().filter_map(|number| {
            let why = self.away.why_still_there(number)?.to_string();
            Some(PhoneUnfinished::File { number, why })
        });
        let untold = self.standing.untold();
        let at_relay = untold.map(|number| PhoneUnfinished::Relay { number });
        let keys = self.has_keys_left().then_some(PhoneUnfinished::Keys);
        in_file.chain(at_relay).chain(keys).collect()
    }
}

#[cfg(test)]
mod tests;
