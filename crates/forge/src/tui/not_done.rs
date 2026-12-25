//! `n` on `#80 is finished: done?` (spec §8.4): what you write in the prompt
//! of the card's page is the answer then, and its bot works on with it. The
//! ask stands above meanwhile, with none of its keys live. An answer that
//! forged didn't take puts your words back in the prompt, where the next `⏎`
//! answers the ask as it is now.

use super::app::{App, CARD_SETTLE, Composer, Effect, Focus, Request};
use super::page_prompt::About;
use forge::text::clean;
use forge_proto::{ApprovalInfo, Ask, DoneAsk};

/// Your no to an ask whether a card is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhatsMissing {
    /// The ask.
    pub id: u64,
    pub card: u64,
    /// What you wrote.
    pub words: String,
}

impl App {
    /// The ask that what you write in the prompt answers, if you're saying
    /// what's missing on its card.
    pub fn saying_whats_missing(&self) -> Option<&ApprovalInfo> {
        if self.focus != Focus::Typing || !self.page_prompt.says_whats_missing {
            return None;
        }
        match self.page_about()? {
            About::Card(card) => self.asks.whether_done(card),
            _ => None,
        }
    }

    /// `n` on ask `id`: the keys go to the prompt of its card's page, which
    /// opens if it isn't.
    pub(super) fn say_whats_missing(&mut self, id: u64) -> Vec<Effect> {
        let Some(card) = self.asks.get(id).and_then(whether_done) else {
            return Vec::new();
        };
        let card = card.card;
        let effects = if self.card_page() == Some(card) {
            Vec::new()
        } else {
            self.open_card(card)
        };
        // It isn't open while the boards load, and the prompt here is another
        // place's.
        if self.card_page() != Some(card) {
            return effects;
        }
        // Its page shows it again, also if you had put it off.
        self.asks.open_again(id);
        self.write_whats_missing();
        effects
    }

    fn write_whats_missing(&mut self) {
        self.write_here();
        self.page_prompt.says_whats_missing = true;
    }

    /// `⏎` on what's missing: it's the answer to ask `id`, once that has
    /// been on screen long enough to be seen.
    pub(super) fn answer_whats_missing(&mut self, id: u64) -> Vec<Effect> {
        let card = self.asks.get(id).and_then(whether_done).map(|d| d.card);
        let Some(card) = card.filter(|_| self.asks.settled(id, CARD_SETTLE)) else {
            return Vec::new();
        };
        let words = self.composer.take().trim().to_string();
        self.asks.answer(id);
        self.focus = self.nearest(Focus::Reading);
        self.show_newest();
        let answer = WhatsMissing { id, card, words };
        vec![Effect::Request(Request::WhatsMissing(answer))]
    }

    /// Whether `text` was words for an ask that went as you wrote, and would
    /// run in your shell or as a command now: that takes another `⏎`.
    pub(super) fn were_whats_missing(&mut self, text: &str) -> bool {
        let said = std::mem::take(&mut self.page_prompt.says_whats_missing);
        let runs = said && text.starts_with(['!', '/']);
        if runs {
            self.refuse("the card isn't asking any more; ⏎ again runs this".into());
        }
        runs
    }

    /// forged didn't take `answer`: your words are in the prompt again, if
    /// you're still on the card and wrote nothing else.
    pub(super) fn whats_missing_refused(
        &mut self,
        answer: &WhatsMissing,
        why: String,
    ) -> Vec<Effect> {
        self.asks.refused(answer.id);
        let words = answer.words.as_str();
        if self.card_page() == Some(answer.card) && self.composer.is_empty() {
            self.composer = Composer::from(words);
            self.write_whats_missing();
            self.refuse(why);
        } else {
            self.note(&format!("forge: {why}. You wrote: {words}"));
        }
        Vec::new()
    }

    /// Who works on with what you're writing, for the prompt's rule: also
    /// whom you name that doesn't.
    pub(super) fn works_on_with_it(&self) -> Option<String> {
        let ask = self.saying_whats_missing()?;
        let bot = whether_done(ask)?.works_on.as_deref()?;
        let others = self.bots_named_in(self.composer.text());
        let others: Vec<&str> = others.into_iter().filter(|other| *other != bot).collect();
        let bot = clean(bot);
        Some(match others.as_slice() {
            [] => format!("not done: {bot} works on with what you write"),
            [one] => format!("not done: {bot} works on, {} isn't started", clean(one)),
            _ => format!("not done: {bot} works on, the others aren't started"),
        })
    }
}

/// What `ask` asks, if it's whether a card is done.
pub(super) fn whether_done(ask: &ApprovalInfo) -> Option<&DoneAsk> {
    match &ask.ask {
        Ask::Done(done) => Some(done),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests;
