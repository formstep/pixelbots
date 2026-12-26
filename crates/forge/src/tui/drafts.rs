//! What you began to write, by where it goes (spec §17.3): the factory's
//! chat, which the pages that write to the lead share, each project, each
//! card, each bot's page and each bot that asks keep their own. The composer
//! holds the one of the place you're in, and the others wait here until
//! you're back. Nothing written for one place is ever in the prompt of
//! another; only what you wrote about an ask goes on to where that stood, once
//! the ask is gone, and what you wrote in a project or to a bot to the
//! factory's chat, once that is.

use super::app::{App, Composer, Screen};
use super::composer::draft_for;
use super::page_prompt::{About, Said, Written};
use forge::text::card_of;
use forge_proto::LEAD_CHAT;
use std::collections::HashMap;

#[derive(Debug)]
pub struct Drafts {
    /// Where what the composer holds goes.
    of: String,
    /// What waits elsewhere, by where it goes.
    kept: HashMap<String, Composer>,
    /// The project of each card you were in the prompt of: once it goes, the
    /// boards no longer say.
    projects: HashMap<u64, String>,
}

impl Default for Drafts {
    fn default() -> Self {
        Self {
            of: LEAD_CHAT.into(),
            kept: HashMap::new(),
            projects: HashMap::new(),
        }
    }
}

/// Where a draft goes on to that can't stay where it is.
struct Onward {
    place: String,
    /// The bot it's for, which is named before it there.
    named: Option<String>,
    /// The project or the bot whose end it is.
    gone: Option<String>,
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
    /// began to write where nothing is any more goes on to where it can be
    /// sent.
    pub(super) fn settle_draft(&mut self) {
        let here = self.writes_to();
        if here != self.drafts.of {
            self.turn_drafts_to(here);
        }
        self.move_drafts_on();
    }

    /// What you wrote to a bot about its ask stands in the draft of the chat
    /// or the card that was in, with the bot named, once the ask is gone. In
    /// the factory's chat it's the bot's page that keeps it. What you wrote
    /// to a bot or in a project that's gone, on its cards too, stands in the
    /// factory's chat.
    fn move_drafts_on(&mut self) {
        let asked: Vec<String> = self
            .waiting_items()
            .into_iter()
            .map(|item| {
                let about = About::Waiting(Some(item));
                draft_for(&self.page_place(about), self.page_bot(about).as_deref())
            })
            .collect();
        // One set aside for an ask is back in the composer first.
        let kept = self.drafts.kept.iter();
        let kept = kept.filter(|(of, _)| **of != self.drafts.of);
        let mut moves: Vec<_> = kept
            .filter_map(|(of, draft)| {
                let on = self.goes_on(of, &asked)?;
                Some((of.clone(), on, draft.text().to_string()))
            })
            .collect();
        moves.sort_by(|a, b| a.0.cmp(&b.0));
        // Of the projects and the bots that went.
        let mut names = Vec::new();
        let words = self.page_prompt.words_went.take();
        let beside_words = moves
            .iter()
            .any(|(_, on, _)| words.as_ref() == Some(&on.place));
        for (of, on, text) in moves {
            self.drafts.kept.remove(&of);
            let text = match &on.named {
                Some(bot) => format!("@{bot} {text}"),
                None => text,
            };
            self.add_to_draft(&on.place, &text);
            if let Some(name) = on.gone {
                names.push(name);
            } else if self.screen == Screen::Waiting || on.named.is_none() {
                self.say_on_page(Said::Moved {
                    what: Written::Draft,
                    place: on.place,
                });
            }
        }
        names.sort();
        names.dedup();
        if !names.is_empty() {
            let one = names.pop().filter(|_| names.is_empty());
            self.say_on_page(Said::DraftKept(one));
        }
        // You wrote those last, and only on Waiting is their line out of view.
        if let Some(place) = words.filter(|_| self.screen == Screen::Waiting) {
            let what = if beside_words {
                Written::WordsAndDraft
            } else {
                Written::Words
            };
            self.say_on_page(Said::Moved { what, place });
        }
    }

    /// Where the draft kept by the key `of` goes on to, if it can't stay
    /// there: `asked` are the keys of what waits on you.
    fn goes_on(&self, of: &str, asked: &[String]) -> Option<Onward> {
        let (bot, place) = match of.strip_prefix('@').and_then(|of| of.split_once(' ')) {
            Some((bot, place)) => (Some(bot), place),
            None => (None, of),
        };
        let known = |bot: &&str| self.bots.is_empty() || self.bots.iter().any(|b| b.id == **bot);
        let named = bot.filter(known).map(String::from);
        if let Some(project) = self.project_gone(place) {
            return Some(Onward {
                place: LEAD_CHAT.into(),
                named,
                gone: Some(project),
            });
        }
        let bot = bot?;
        // The bot's own page keeps it for as long as there's the bot.
        let of_its_page = place == LEAD_CHAT;
        let stays = if of_its_page {
            named.is_some()
        } else {
            asked.iter().any(|asked| asked == of)
        };
        (!stays).then(|| Onward {
            place: place.into(),
            gone: of_its_page.then(|| bot.into()),
            named,
        })
    }

    /// The project that's gone of which `place` is the chat or a card, once
    /// forged has listed those there are.
    pub(super) fn project_gone(&self, place: &str) -> Option<String> {
        let listed = matches!(self.projects.asked, Some(Ok(())));
        if !listed || place == LEAD_CHAT {
            return None;
        }
        let project = match card_of(place) {
            Some(card) => {
                let was = self.drafts.projects.get(&card).map(String::as_str);
                self.board.project_of(card).or(was)?
            }
            None => place,
        };
        let there = self.projects.named(project).is_some();
        (!there).then(|| project.to_string())
    }

    /// `text` under what you began to write for `place`. A message you're
    /// confirming there is a draft again: you confirm what you've seen.
    fn add_to_draft(&mut self, place: &str, text: &str) {
        if self.drafts.of == place {
            self.composer.unconfirm();
        }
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

    fn turn_drafts_to(&mut self, here: String) {
        self.leave_no();
        self.composer.unconfirm();
        let place = here.rsplit(' ').next().unwrap_or(&here);
        if let Some(card) = card_of(place)
            && let Some(project) = self.board.project_of(card)
        {
            self.drafts.projects.insert(card, project.into());
        }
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
    /// command, or for why you say no to it.
    pub(super) fn set_draft_aside(&mut self) {
        // Settled only later, the draft of the place you're in now would take
        // the place of what you write for the ask, which would be a message.
        self.settle_draft();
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
