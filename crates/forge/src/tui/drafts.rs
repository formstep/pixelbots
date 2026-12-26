//! What you began to write, by where it goes (spec §17.3): the factory's
//! chat, which the pages that write to the lead share, each project, each
//! card, each bot's page and each bot that asks keep their own. The composer
//! holds the one of the place you're in, and the others wait here until
//! you're back. Nothing written for one place is ever in the prompt of
//! another; only what you wrote about an ask goes on to where that stood, once
//! the ask is gone.

use super::app::{App, Composer, Screen};
use super::composer::draft_for;
use super::page_prompt::{About, Said};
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
    /// Where what you write now goes, sent or not, and to whom.
    fn writes_to(&self) -> String {
        match self.page_about() {
            Some(about) => {
                let bot = self.page_bot(about);
                draft_for(&self.page_place(about), bot.as_deref())
            }
            None => self.current.clone(),
        }
    }

    /// The composer holds the draft of the place you're in, and what you
    /// began to write about an ask that went is where it stood.
    pub(super) fn settle_draft(&mut self) {
        let here = self.writes_to();
        if here != self.drafts.of {
            self.turn_drafts_to(here);
        }
        self.move_drafts_of_gone_asks();
    }

    /// What you wrote to a bot about its ask stands in the draft of the chat
    /// or the card that was in, with the bot named, once the ask is gone. In
    /// the factory's chat it's the bot's page that keeps it.
    fn move_drafts_of_gone_asks(&mut self) {
        let asked: Vec<String> = self
            .waiting_items()
            .into_iter()
            .map(|item| {
                let about = About::Waiting(Some(item));
                draft_for(&self.page_place(about), self.page_bot(about).as_deref())
            })
            .collect();
        let goes = |of: &String| {
            let (_, place) = of.strip_prefix('@')?.split_once(' ')?;
            let gone = place != LEAD_CHAT && !asked.contains(of);
            gone.then(|| of.clone())
        };
        let gone: Vec<String> = self.drafts.kept.keys().filter_map(goes).collect();
        for of in gone {
            let Some(draft) = self.drafts.kept.remove(&of) else {
                continue;
            };
            if let Some((bot, place)) = of.split_once(' ') {
                self.add_to_draft(place, &format!("{bot} {}", draft.text()));
                if self.screen == Screen::Waiting {
                    self.say_on_page(Said::DraftMoved(place.into()));
                }
            }
        }
    }

    /// `text` under what you began to write for `place`.
    fn add_to_draft(&mut self, place: &str, text: &str) {
        let under = |was: &Composer| {
            let whole = match was.text() {
                "" => text.to_string(),
                was => format!("{was}\n{text}"),
            };
            Composer::from(whole.as_str())
        };
        if self.drafts.of == place && matches!(self.composer, Composer::Draft(_)) {
            self.composer = under(&self.composer);
        } else {
            let kept = self.drafts.kept.entry(place.into()).or_default();
            *kept = under(kept);
        }
    }

    /// `bot`'s setup is over, and what you began to answer it is for its page
    /// now, under any draft there. Is it in the prompt, it stays in it.
    pub(super) fn keep_answer_to_setup(&mut self, bot: &str) {
        let (was, now) = (format!("@{bot}"), draft_for(LEAD_CHAT, Some(bot)));
        if self.drafts.of == was {
            self.composer.unconfirm();
            let begun = self.composer.text().to_string();
            self.drafts.of.clone_from(&now);
            if let Some(earlier) = self.drafts.kept.remove(&now) {
                self.composer = earlier;
                if !begun.is_empty() {
                    self.add_to_draft(&now, &begun);
                }
            }
        } else if let Some(begun) = self.drafts.kept.remove(&was) {
            self.add_to_draft(&now, begun.text());
        }
    }

    fn turn_drafts_to(&mut self, here: String) {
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
}

#[cfg(test)]
pub(crate) mod tests;
