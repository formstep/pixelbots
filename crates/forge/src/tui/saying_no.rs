//! `n` on an ask that takes your words with a no (spec §8.4): one for a
//! permission, and whether a card is done. The prompt of the page you're on
//! has the keys then, and what you write there goes with the no: to the bot
//! that asked, or to the one that works on. The ask stands above meanwhile,
//! with none of its keys live, and your draft is set aside.
//!
//! What you write is only ever an answer to that ask. If it goes meanwhile,
//! `⏎` sends nothing, and once you leave, your words stand in a line where it
//! stood. Left or refused while it still asks, they're there again at the
//! next `n`.

use super::app::{App, Composer, Effect, Focus, Request, Screen};
use super::board::Listed;
use super::not_done::whether_done;
use super::page_prompt::{Said, Written};
use super::waiting::Item;
use forge::text::{card_of, clean};
use forge_proto::{ApprovalInfo, Ask, GrantScope, LEAD_CHAT};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// The ask a no is for, with what's said of it once it's gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoTo {
    pub id: u64,
    whose: Whose,
    /// The chat or the card it stands in.
    place: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Whose {
    /// This bot asks for a permission.
    Bot(String),
    /// Whether this card is done. That's asked anew, by another number, when
    /// something changes.
    Card(u64),
}

/// A no of yours, with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct No {
    pub to: NoTo,
    pub words: String,
}

impl NoTo {
    /// The one to `ask`, if that takes words.
    pub fn of(ask: &ApprovalInfo) -> Option<Self> {
        let whose = match &ask.ask {
            Ask::Permission(_) => Whose::Bot(ask.requested_by.clone()),
            Ask::Done(done) => Whose::Card(done.card),
            _ => return None,
        };
        // What was said to a bot alone has no page any more.
        let place = ask.channel.as_deref().filter(|at| !at.starts_with('@'));
        Some(Self {
            id: ask.id,
            whose,
            place: place.unwrap_or(LEAD_CHAT).into(),
        })
    }

    /// Whether `other` is for the same ask, or for the one that came in its
    /// place.
    pub fn is_for_the_ask_of(&self, other: &Self) -> bool {
        match (&self.whose, &other.whose) {
            (Whose::Card(card), Whose::Card(other)) => card == other,
            _ => self.id == other.id,
        }
    }

    /// What it's called: `your no to qa`.
    fn name(&self) -> String {
        match &self.whose {
            Whose::Bot(bot) => format!("your no to {}", clean(bot)),
            Whose::Card(card) => format!("your \"not yet\" on #{card}"),
        }
    }

    /// The same where a sentence starts, and what its ask is called there.
    fn in_a_sentence(&self) -> (String, &'static str) {
        let name = self.name().replacen("your", "Your", 1);
        match self.whose {
            Whose::Bot(_) => (name, "its ask"),
            Whose::Card(_) => (name, "the ask"),
        }
    }
}

impl App {
    /// The ask your words are for, while you write them; it may be gone.
    pub fn no_to(&self) -> Option<&NoTo> {
        match &self.composer {
            Composer::SayingNo { to, .. } => Some(to),
            _ => None,
        }
    }

    /// The same ask as it is now, while it asks.
    pub fn saying_no_to(&self) -> Option<&ApprovalInfo> {
        self.asks.still(self.no_to()?)
    }

    /// Whether the ask went as you wrote: nothing you do sends your words.
    pub fn no_is_too_late(&self) -> bool {
        self.no_to().is_some() && self.saying_no_to().is_none()
    }

    /// `n` on ask `id`: the keys go to the prompt that's here, with what you
    /// wrote for that ask before and didn't send.
    pub(super) fn say_no(&mut self, id: u64) {
        let Some(to) = self.asks.get(id).and_then(NoTo::of) else {
            return;
        };
        // What you write is the answer now, and nothing picked is.
        self.asks.unpick();
        self.write_here();
        self.unsay();
        self.set_draft_aside();
        let words = self.asks.take_words(&to).unwrap_or_default();
        let text = words.as_str().into();
        self.composer = Composer::SayingNo { to, text };
        self.put_keys(Focus::Typing);
    }

    /// A key while you write why.
    pub(super) fn saying_no_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Esc => {
                self.leave_no();
                self.keys_to_the_ask();
            }
            KeyCode::Enter if self.starts_a_line(key) => self.new_line(),
            KeyCode::Enter => return self.send_no(),
            KeyCode::Up => {
                self.step_row(-1);
            }
            KeyCode::Down => {
                self.step_row(1);
            }
            _ => self.write(key),
        }
        Vec::new()
    }

    /// `⏎`: the no goes, with what you wrote or without, once its ask has
    /// been on screen long enough to be seen. That a card isn't done says
    /// nothing without words.
    fn send_no(&mut self) -> Vec<Effect> {
        let asked = self.saying_no_to();
        let asked = asked.filter(|ask| self.has_settled(Item::Ask(ask.id)));
        let words = self.composer.text().trim().to_string();
        let asked = asked.filter(|ask| !words.is_empty() || whether_done(ask).is_none());
        let Some(to) = asked.and_then(NoTo::of) else {
            return Vec::new();
        };
        let id = to.id;
        let command = self.edit_for(id).map(String::from);
        self.forget_mention();
        self.asks.said_no(id);
        self.take_draft_back();
        self.keys_to_the_ask();
        if self.screen == Screen::Card {
            self.show_newest();
        }
        vec![Effect::Request(if words.is_empty() {
            Request::Resolve {
                id,
                answer: GrantScope::Deny,
                command,
            }
        } else {
            Request::SayNo {
                no: No { to, words },
                command,
            }
        })]
    }

    /// You're out of the prompt without having sent your no: the draft that
    /// was there is back, and your words wait with their ask. If that's gone
    /// they stand where it stood.
    pub(super) fn leave_no(&mut self) {
        let Composer::SayingNo { to, text } = &self.composer else {
            return;
        };
        let no = No {
            to: to.clone(),
            words: text.text().into(),
        };
        self.take_draft_back();
        if no.words.trim().is_empty() {
            return;
        }
        if self.asks.still(&no.to).is_some() {
            self.asks.keep_words(no);
        } else {
            self.words_went(&no);
        }
    }

    /// The ask of `no` is gone: its words stand where it stood, and the
    /// prompt's rule says so where that's out of view.
    pub(super) fn words_went(&mut self, no: &No) {
        let place = self.say_what_wasnt_sent(no);
        self.page_prompt.words_went = Some((place, Written::Words));
    }

    /// The asks were listed: what you're writing is for the one that came in
    /// the place of its own, which is lit on Waiting.
    pub(super) fn settle_no(&mut self) {
        let Some(now) = self.saying_no_to().and_then(NoTo::of) else {
            return;
        };
        let Composer::SayingNo { to, .. } = &mut self.composer else {
            return;
        };
        let id = now.id;
        let another = std::mem::replace(to, now).id != id;
        if another && self.screen == Screen::Waiting {
            self.pick_item(Item::Ask(id));
        }
    }

    /// forged didn't take `no`, and why. If you've pressed nothing since,
    /// your words are in the prompt again. Else they wait with the ask, and
    /// it's said where you are and where that stands.
    pub(super) fn no_refused(&mut self, no: No, why: &str) -> Vec<Effect> {
        self.asks.refused(no.to.id);
        let why = why.trim_end_matches('.');
        let (whole, its_ask) = no.to.in_a_sentence();
        let name = no.to.name();
        let Some(ask) = self.asks.still(&no.to).map(|ask| ask.id) else {
            let place = self.say_what_wasnt_sent(&no);
            let why = format!("{its_ask} is gone");
            if self.shows(&place) {
                self.refuse(format!("{name} wasn't sent: {why}"));
            } else {
                self.say_on_page(Said::NoNotSent { place, why });
            }
            return Vec::new();
        };
        let waits = self.asks.was_said_last(no.to.id) && self.goes_to_ask(ask);
        let place = self.place_of(&no.to);
        self.asks.keep_words(no);
        if waits {
            self.say_no(ask);
            self.refuse(why.into());
        } else {
            self.refuse(format!("{name} wasn't sent: {why}"));
            let there = format!("Your words are there when you press n on {its_ask}.");
            self.note_in(place, &format!("{whole} wasn't sent: {why}. {there}"));
        }
        Vec::new()
    }

    /// Whether ask `id` is on the page that's here; on Waiting it's lit.
    fn goes_to_ask(&mut self, id: u64) -> bool {
        if self.screen == Screen::Waiting {
            self.pick_item(Item::Ask(id));
        }
        self.card().is_some_and(|ask| ask.id == id)
    }

    /// The words of `no`, whose ask is gone, in a line where it stood: the
    /// place that's in.
    fn say_what_wasnt_sent(&mut self, no: &No) -> String {
        let (whole, its_ask) = no.to.in_a_sentence();
        let place = self.place_of(&no.to);
        let words = no.words.trim();
        let says = format!("{whole} wasn't sent: {its_ask} is gone. You wrote: {words}");
        self.note_in(place.clone(), &says);
        place
    }

    /// Where the ask of `to` stands or stood, or the factory's chat if that's
    /// a card or a project that isn't there any more.
    fn place_of(&self, to: &NoTo) -> String {
        let known = matches!(self.board.listed, Listed::Here);
        let card_gone = |card| known && self.board.project_of(card).is_none();
        let gone = card_of(&to.place).is_some_and(card_gone);
        if gone || self.project_gone(&to.place).is_some() {
            return LEAD_CHAT.into();
        }
        to.place.clone()
    }

    /// Who goes on with what you're writing, for the prompt's rule: also whom
    /// you name that doesn't start.
    pub fn no_does(&self) -> Option<String> {
        let ask = self.saying_no_to()?;
        let (no, bot, goes_on) = match whether_done(ask) {
            Some(done) => ("not yet", done.works_on.as_deref()?, "works on"),
            None => ("deny", ask.requested_by.as_str(), "goes on"),
        };
        let others = self.bots_named_in(self.composer.text());
        let others: Vec<&str> = others.into_iter().filter(|other| *other != bot).collect();
        let bot = clean(bot);
        Some(match others.as_slice() {
            [] => format!("{no}: {bot} {goes_on} with what you write"),
            [one] => format!("{no}: {bot} {goes_on}, {} isn't started", clean(one)),
            _ => format!("{no}: {bot} {goes_on}, the others aren't started"),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
