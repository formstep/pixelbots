//! Taking a phone out of `phone.toml`, and what goes with it
//! (docs/spec-relay.md §4.5, §4.6).

use super::State;
use super::errands::Word;
use crate::phone::paired::Refused;
use crate::phone::pairing::Over;
use jiff::Timestamp;

impl State {
    /// Take the phones that didn't come back out of the file. One that can't
    /// be stays shut out, and is tried again.
    pub(super) fn remove_leaving(&mut self, now: Timestamp) {
        for number in self.away.leaving() {
            match self.paired.remove(number) {
                Ok(phone) => {
                    let name = phone.name.as_str();
                    tracing::info!(number, name, "a phone that didn't come back was removed");
                }
                Err(Refused::NotPaired(_)) => {}
                Err(why) => {
                    if self.away.cant_be_removed(number) {
                        tracing::warn!(number, "a phone can't be removed yet: {why}");
                    }
                    continue;
                }
            }
            let is_told = self.away.removed(number);
            let step = self.pairing.removed(number, &self.paired, now);
            self.after(step);
            if self.paired.phones().is_empty() {
                self.starts.lose_keys();
            }
            if is_told {
                self.say(Word::Over(Over::NotBack(number).to_string()));
            }
        }
    }
}
