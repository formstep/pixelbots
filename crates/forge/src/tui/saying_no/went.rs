//! What the prompt's rule has yet to say of the words of your nos that have
//! no ask any more (spec §8.4): where each stands, one at a time, for the
//! rule has room for one. What's known of a no that may have reached a bot
//! goes before where words you never sent are. What stands in view needs no
//! saying.

use crate::tui::app::{App, Connection, Focus};
use crate::tui::page_prompt::{Said, Written};

#[derive(Debug, Default)]
pub struct WordsWent {
    /// Where the words are and what's said of it, the next one first.
    left: Vec<(String, Said)>,
    /// What the rule said last on this page that the next one waits for.
    said: Option<Said>,
    /// How many messages of yours forged hasn't replied to yet.
    replies_due: usize,
}

impl WordsWent {
    /// Say `says` of the words in `place`, once the rule is free.
    pub fn push(&mut self, place: String, says: Said) {
        if says.is_moved() {
            if self.left.iter().any(|(named, _)| *named == place) {
                return;
            }
        } else {
            // It names the place too.
            self.left
                .retain(|(named, s)| !(s.is_moved() && *named == place));
        }
        let at = self.left.iter().position(|(_, s)| s.is_moved());
        self.left
            .insert(at.unwrap_or(self.left.len()), (place, says));
    }

    /// A draft went to `place` as well: whether that's said with the words.
    pub fn draft_too(&mut self, to: &str) {
        for (_, says) in &mut self.left {
            if let Said::Moved { what, place } = says
                && place == to
            {
                *what = Written::WordsAndDraft;
            }
        }
    }

    /// The rule says `says` of a no whose line is in view: the others wait.
    pub fn saying(&mut self, says: Said) {
        self.said = Some(says);
    }

    /// Another page shows, whose rule has said nothing yet.
    pub fn left_page(&mut self) {
        self.said = None;
    }

    /// You sent a message, and forged's reply to it will be on the rule.
    pub fn posted(&mut self) {
        self.replies_due += 1;
    }

    /// The reply came, and the rule `says` this now: what waited for the
    /// reply also waits for you to have seen it.
    pub fn replied(&mut self, says: Option<Said>) {
        self.replies_due = self.replies_due.saturating_sub(1);
        if says.is_some() && !self.left.is_empty() {
            self.said = says;
        }
    }

    /// What to say now, where the rule `says` this and you may be `writing`.
    /// The next one waits for the one before it to go, while you write, as
    /// your next letter would take it away, and for a reply, which would too.
    fn next(&mut self, says: Option<&Said>, writing: bool) -> Option<Said> {
        if self.replies_due > 0 {
            return None;
        }
        let (_, next) = self.left.first()?;
        if let Some(said) = &self.said {
            let still = says == Some(said);
            let more_urgent = said.is_moved() && !next.is_moved();
            if (still || writing) && !more_urgent {
                return None;
            }
        }
        let (_, next) = self.left.remove(0);
        self.said = Some(next.clone());
        Some(next)
    }
}

impl App {
    /// Say where words went, unless that's in view.
    pub(in crate::tui) fn settle_words_went(&mut self) {
        // While you write another no the rule is that one's, and without a
        // factory no page has one.
        if self.no_to().is_some() || self.connection == Connection::NoFactory {
            return;
        }
        let mut went = std::mem::take(&mut self.words_went);
        went.left.retain(|(place, _)| !self.shows(place));
        // A chat's prompt has the keys also while you write nothing.
        let begun = self.has_page_prompt() || !self.composer.is_empty();
        let writing = self.focus() == Focus::Typing && begun;
        if let Some(says) = went.next(self.page_said(), writing) {
            self.say_on_page(says);
        }
        self.words_went = went;
    }
}
