//! What you began to write, by where it goes (spec §17.3): the lead's chat,
//! which the pages that write to him share, each project and each card keep
//! their own. The composer holds the one of the place you're in, and the
//! others wait here until you're back. Nothing written for one place is ever
//! in the prompt of another, but for `^j` and `^k`: from one prompt that asks
//! the lead to the next they take it along.

use super::app::{App, Composer, ComposerMode};
use forge_proto::LEAD_CHAT;
use std::collections::HashMap;

#[derive(Debug)]
pub struct Drafts {
    /// Where what the composer holds goes.
    of: String,
    /// What waits elsewhere, by where it goes.
    kept: HashMap<String, Composer>,
}

impl Default for Drafts {
    fn default() -> Self {
        Self {
            of: LEAD_CHAT.into(),
            kept: HashMap::new(),
        }
    }
}

impl App {
    /// Where what you write now goes, sent or not.
    fn writes_to(&self) -> String {
        match self.about_now() {
            Some(about) => self.page_place(about),
            None => self.current.clone(),
        }
    }

    /// The composer holds the draft of the place you're in.
    pub(super) fn settle_draft(&mut self) {
        let here = self.writes_to();
        if here == self.drafts.of {
            return;
        }
        self.composer.unconfirm();
        let draft = self.drafts.kept.remove(&here).unwrap_or_default();
        let was = std::mem::replace(&mut self.composer, draft);
        let of = std::mem::replace(&mut self.drafts.of, here);
        // An ask's command goes with the ask you leave.
        if matches!(was, Composer::Draft(_)) && !was.is_empty() {
            self.drafts.kept.insert(of, was);
        }
        self.recalled = None;
    }

    /// Set the draft aside while the composer is needed for an ask's
    /// command.
    pub(super) fn set_draft_aside(&mut self) {
        self.composer.unconfirm();
        let draft = std::mem::take(&mut self.composer);
        if !draft.is_empty() {
            self.drafts.kept.insert(self.drafts.of.clone(), draft);
        }
    }

    /// The draft that was set aside is in the composer again.
    pub(super) fn take_draft_back(&mut self) {
        let draft = self.drafts.kept.remove(&self.drafts.of);
        self.composer = draft.unwrap_or_default();
    }

    /// `text`, sent to `place` and not taken there, is that place's draft
    /// again, unless you've begun another: whether it is.
    #[must_use]
    pub(super) fn give_back(&mut self, place: &str, text: &str) -> bool {
        let begun = if self.drafts.of == place {
            !self.composer.is_empty() || !matches!(self.composer, Composer::Draft(_))
        } else {
            self.drafts.kept.contains_key(place)
        };
        if !begun && self.drafts.of == place {
            self.composer = text.into();
        } else if !begun {
            self.drafts.kept.insert(place.to_string(), text.into());
        }
        !begun
    }

    /// Whether the prompt that's here writes to `place`.
    pub(super) fn writes_in(&self, place: &str) -> bool {
        self.has_prompt() && self.drafts.of == place
    }

    /// Where a message you're writing goes, if it's one that `^j` and `^k`
    /// take along: for the lead, in his chat or a project's.
    pub(super) fn draft_to_carry(&self) -> Option<String> {
        let to_the_lead = !self.drafts.of.starts_with(['#', '@']);
        let message = matches!(
            self.composer_mode(),
            ComposerMode::Message | ComposerMode::Confirm
        );
        (to_the_lead && message).then(|| self.drafts.of.clone())
    }

    /// Bring the draft from the place `from` here, unless one is here.
    pub(super) fn carry_draft(&mut self, from: &str) {
        if self.composer.is_empty()
            && let Some(draft) = self.drafts.kept.remove(from)
        {
            self.composer = draft;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
