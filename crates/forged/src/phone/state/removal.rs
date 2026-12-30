//! Taking a phone out of `phone.toml`, and what goes with it
//! (docs/spec-relay.md §4.5, §4.6): one you remove, and one that didn't come
//! back.

use super::State;
use super::errands::Word;
use crate::phone::paired::Refused;
use crate::phone::pairing::Over;
use jiff::Timestamp;
use tokio::sync::oneshot;

/// Why a phone you removed is still in the file, or was never there.
#[derive(Debug, thiserror::Error)]
pub(in crate::phone) enum NotRemoved {
    #[error("phone {0} isn't paired")]
    NotPaired(u32),
    /// Nobody lets it in any more, for as long as this forged runs.
    #[error(
        "phone {0} is shut out, but not removed yet: {1}. forged tries again every second; \
         if it restarts before that works, the phone is let in again: remove it again then"
    )]
    StillThere(u32, String),
}

impl State {
    /// Remove phone `number`, as you said, and give its name. From here on
    /// it's refused everything, also if it can't be taken out of the file.
    /// `done` is told once the keys nobody needs then are gone, or couldn't
    /// be deleted.
    pub(in crate::phone) fn remove(
        &mut self,
        number: u32,
        done: oneshot::Sender<()>,
        now: Timestamp,
    ) -> Result<String, NotRemoved> {
        self.tick(now);
        let phones = self.paired.phones();
        let its = phones.iter().find(|phone| phone.number == number);
        let name = its.ok_or(NotRemoved::NotPaired(number))?.name.clone();
        self.away.shut_out(number);
        self.remove_leaving(now);
        if let Some(why) = self.away.why_still_there(number) {
            return Err(NotRemoved::StillThere(number, why.to_string()));
        }
        self.say(Word::Removed(done));
        Ok(name.into())
    }

    /// Take the phones that are to go out of the file. One that can't be
    /// stays shut out, and is tried again.
    pub(super) fn remove_leaving(&mut self, now: Timestamp) {
        for number in self.away.leaving() {
            match self.paired.remove(number) {
                Ok(phone) => {
                    tracing::info!(number, name = phone.name.as_str(), "a phone was removed");
                    self.standing.removed(number, phone.door);
                }
                Err(Refused::NotPaired(_)) => {}
                Err(why) => {
                    if self.away.cant_be_removed(number, why.to_string()) {
                        tracing::warn!(number, "a phone can't be removed yet: {why}");
                    }
                    continue;
                }
            }
            self.tries.forget(number);
            let is_told = self.away.removed(number);
            let step = self.pairing.removed(number, &self.paired, now);
            self.after(step);
            if self.paired.phones().is_empty() {
                self.starts.lose_keys();
                self.standing.leaves_its_place();
            }
            if is_told {
                self.say(Word::Over(Over::NotBack(number).to_string()));
            }
        }
    }
}

#[cfg(test)]
mod tests;
