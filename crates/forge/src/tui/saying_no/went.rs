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
    /// What the rule said of a no last on this page.
    said: Option<Said>,
}

impl WordsWent {
    /// Say `says` of the words in `place`, once the rule is free.
    pub fn push(&mut self, place: String, says: Said) {
        let moved = |says: &Said| matches!(says, Said::Moved { .. });
        if moved(&says) {
            if self.left.iter().any(|(named, _)| *named == place) {
                return;
            }
        } else {
            // It names the place too.
            self.left
                .retain(|(named, s)| !(moved(s) && *named == place));
        }
        let at = self.left.iter().position(|(_, s)| moved(s));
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

    /// What to say now, where the rule `says` this and you may be `writing`.
    /// The next one waits for the one before it to go, and while you write,
    /// as your next letter would take it away.
    fn next(&mut self, says: Option<&Said>, writing: bool) -> Option<Said> {
        let (_, next) = self.left.first()?;
        if let Some(said) = &self.said {
            let still = says == Some(said);
            let moved = |says: &Said| matches!(says, Said::Moved { .. });
            let more_urgent = moved(said) && !moved(next);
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
