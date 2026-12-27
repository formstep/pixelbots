//! `n` on an ask that takes your words with a no (spec §8.4): one for a
//! permission, and whether a card is done. The prompt of the page you're on
//! has the keys then, and what you write there goes with the no: to the bot
//! that asked, or to the one that works on. The ask stands above meanwhile,
//! with none of its keys live, and your draft is set aside.
//!
//! `e` on a bot's question (spec §5.5) is the same, but for what it means:
//! your words are the answer, not a no.
//!
//! What you write is only ever an answer to that ask. If it goes meanwhile,
//! `⏎` sends nothing, and once you leave, your words stand in a line where it
//! stood. Left or refused while it still asks, they're there again at the
//! next `n`. Where forged may have taken the no, they're never for another
//! ask than its own.

mod went;

pub use went::WordsWent;

use super::app::{App, Composer, Connection, Effect, Focus, Request, Screen};
use super::board::Listed;
use super::messages::Place;
use super::page_prompt::{Said, Written};
use super::waiting::Item;
use forge::text::{at_place, card_of, clean};
use forge_proto::{ApprovalInfo, Ask, GrantScope, LEAD_CHAT};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// The ask a no, or your answer in words, is for, with what's said of it
/// once it's gone.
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
    /// This bot asks you a question.
    Question(String),
}

/// A no of yours, with why, or your answer to a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct No {
    pub to: NoTo,
    pub words: String,
}

/// What's known of a no that forged didn't say it took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    /// It didn't take it.
    NotSent,
    /// The connection ended before it could say.
    InDoubt,
    /// The same, and its ask went since, as it does once it's answered.
    AskWent,
}

impl Fate {
    /// `what`, with the sign the prompt's rule has for it.
    fn said(self, what: String) -> Said {
        match self {
            Self::NotSent => Said::Refused(what),
            Self::InDoubt | Self::AskWent => Said::InDoubt(what),
        }
    }

    /// What's said of it after its name.
    fn of_it(self) -> &'static str {
        match self {
            Self::NotSent => "wasn't sent",
            Self::InDoubt => "may not have arrived",
            Self::AskWent => "may have arrived",
        }
    }

    /// The same where there's no name before it.
    fn alone(self) -> &'static str {
        match self {
            Self::NotSent => "not sent",
            Self::InDoubt | Self::AskWent => self.of_it(),
        }
    }

    /// The same as a sentence, in the line that has the words.
    fn in_a_line(self, to: &NoTo) -> String {
        match self {
            Self::NotSent => format!("{} {}", to.in_a_sentence().0, self.of_it()),
            Self::InDoubt | Self::AskWent => {
                format!("Forge doesn't know whether {} arrived", to.name())
            }
        }
    }
}

impl NoTo {
    /// The one to `ask`, if that takes words.
    pub fn of(ask: &ApprovalInfo) -> Option<Self> {
        let whose = match &ask.ask {
            Ask::Permission(_) => Whose::Bot(ask.requested_by.clone()),
            Ask::Done(done) => Whose::Card(done.card),
            Ask::Question(_) => Whose::Question(ask.requested_by.clone()),
            _ => return None,
        };
        Some(Self {
            id: ask.id,
            whose,
            place: ask.channel.as_deref().unwrap_or(LEAD_CHAT).into(),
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

    /// Whether the words are the answer to a question, and no no.
    pub fn is_a_question(&self) -> bool {
        matches!(self.whose, Whose::Question(_))
    }

    /// What it's called: `your no to qa`.
    fn name(&self) -> String {
        match &self.whose {
            Whose::Bot(bot) => format!("your no to {}", clean(bot)),
            Whose::Card(card) => format!("your \"not yet\" on #{card}"),
            Whose::Question(bot) => format!("your answer to {}", clean(bot)),
        }
    }

    /// The key on its ask that has you write the words.
    fn key(&self) -> char {
        if self.is_a_question() { 'e' } else { 'n' }
    }

    /// The same where a sentence starts, and what its ask is called there.
    fn in_a_sentence(&self) -> (String, &'static str) {
        let name = self.name().replacen("your", "Your", 1);
        match self.whose {
            Whose::Bot(_) => (name, "its ask"),
            Whose::Card(_) => (name, "the ask"),
            Whose::Question(_) => (name, "its question"),
        }
    }

    /// Why its words have nowhere to go: `its ask is gone`.
    fn is_gone(&self) -> String {
        format!("{} is gone", self.in_a_sentence().1)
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

    /// `n` on ask `id`, or `e` on a question: the keys go to the prompt that's here, with what you
    /// wrote for that ask before and didn't send. `false` if it takes no
    /// words.
    pub(super) fn say_no(&mut self, id: u64) -> bool {
        let Some(to) = self.asks.get(id).and_then(NoTo::of) else {
            return false;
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
        true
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
    /// nothing without words, nor does an answer to a question.
    fn send_no(&mut self) -> Vec<Effect> {
        let asked = self.saying_no_to();
        let asked = asked.filter(|ask| self.has_settled(Item::Ask(ask.id)));
        let words = self.composer.text().trim().to_string();
        let asked = asked.filter(|ask| !words.is_empty() || matches!(ask.ask, Ask::Permission(_)));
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
        let place = self.say_what_was_written(no, Fate::NotSent, &no.to.is_gone());
        let what = Written::Words;
        self.words_went
            .push(place.clone(), Said::Moved { what, place });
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

    /// forged didn't take `no`, and why.
    pub(super) fn no_refused(&mut self, no: No, why: &str) -> Vec<Effect> {
        match self.asks.still(&no.to).map(|ask| ask.id) {
            Some(ask) => self.no_came_back(no, ask, why, Fate::NotSent),
            None => self.set_down(&no, Fate::NotSent, &no.to.is_gone()),
        }
        Vec::new()
    }

    /// The connection ended before forged's answer to `no`, and why. Whether
    /// its ask is still there shows once the asks are listed again: your
    /// words wait for that, if a list may come.
    pub(super) fn no_in_doubt(&mut self, no: No, why: String) -> Vec<Effect> {
        let fate = Fate::InDoubt;
        let says = format!("{} {}: {}", no.to.name(), fate.of_it(), ended(&why));
        self.say_on_page(fate.said(says));
        self.asks.doubt(no, why);
        self.settle_doubts_unlisted();
        Vec::new()
    }

    /// The asks were listed: what's known now of the nos in doubt. Under
    /// another number the ask may be there because the no arrived, so its
    /// words aren't for that one.
    pub(super) fn settle_doubts(&mut self) {
        for (no, why) in self.asks.take_doubts() {
            let id = no.to.id;
            if self.asks.get(id).is_some() {
                self.no_came_back(no, id, &why, Fate::InDoubt);
            } else if self.asks.still(&no.to).is_some() {
                self.set_down(&no, Fate::AskWent, "there's a new ask");
            } else {
                self.set_down(&no, Fate::AskWent, &no.to.is_gone());
            }
        }
    }

    /// The nos in doubt where forged answers and lists no asks: nothing more
    /// will be known of them here, so their words don't wait for it, and
    /// their asks are drawn as before you answered.
    pub(super) fn settle_doubts_unlisted(&mut self) {
        let listed = match self.connection {
            Connection::Connecting | Connection::Connected { .. } | Connection::Lost => true,
            Connection::AnotherVersion | Connection::NoFactory | Connection::Refused(_) => false,
        };
        if listed {
            return;
        }
        for (no, why) in self.asks.take_doubts() {
            self.asks.refused(no.to.id);
            self.set_down(&no, Fate::InDoubt, ended(&why));
        }
    }

    /// `no` is yours again, for `ask`, and why. If you've pressed nothing
    /// since, your words are in the prompt again. Else they wait with the
    /// ask, and it's said where you are and where that stands.
    fn no_came_back(&mut self, no: No, ask: u64, why: &str, fate: Fate) {
        self.asks.refused(no.to.id);
        let why = ended(why);
        let (whole, its_ask) = no.to.in_a_sentence();
        let (name, key) = (no.to.name(), no.to.key());
        let waits = self.asks.was_said_last(no.to.id) && self.goes_to_ask(ask);
        let place = self.place_of(&no.to);
        self.asks.keep_words(no);
        if waits {
            self.say_no(ask);
            // The words are there, so that they weren't sent is plain.
            let says = match fate {
                Fate::NotSent => why.into(),
                _ => format!("{}: {why}", fate.of_it()),
            };
            self.say_on_page(fate.said(says));
        } else {
            let of_it = fate.of_it();
            self.say_of_a_no(fate.said(format!("{name} {of_it}: {why}")));
            let there = format!("Your words are there when you press {key} on {its_ask}.");
            self.note_in(place, &format!("{whole} {of_it}: {why}. {there}"));
        }
    }

    /// `no` has no ask to go back to, and `why`: its words stand where that
    /// stood, and the prompt's rule says what's known.
    fn set_down(&mut self, no: &No, fate: Fate, why: &str) {
        let place = self.say_what_was_written(no, fate, why);
        // Without a factory a form covers the line, and no prompt is there.
        if self.connection != Connection::NoFactory && self.shows(&place) {
            self.say_of_a_no(fate.said(format!("{} {}: {why}", no.to.name(), fate.of_it())));
            return;
        }
        // The place first: a narrow window cuts the reason.
        let at = at_place(&place);
        let away = format!("{}, your words are {at}: {why}", fate.alone());
        self.words_went.push(place, fate.said(away));
    }

    /// The rule says `says` now, and where other words went after it.
    fn say_of_a_no(&mut self, says: Said) {
        self.words_went.saying(says.clone());
        self.say_on_page(says);
    }

    /// Whether ask `id` is on the page that's here; on Waiting it's lit.
    fn goes_to_ask(&mut self, id: u64) -> bool {
        if self.screen == Screen::Waiting {
            self.pick_item(Item::Ask(id));
        }
        self.card().is_some_and(|ask| ask.id == id)
    }

    /// The words of `no` in a line where its ask stood, with what's known of
    /// it and `why`: the place that's in.
    fn say_what_was_written(&mut self, no: &No, fate: Fate, why: &str) -> String {
        let place = self.place_of(&no.to);
        let (what, words) = (fate.in_a_line(&no.to), no.words.trim());
        self.note_in(place.clone(), &format!("{what}: {why}. You wrote: {words}"));
        if self.connection == Connection::NoFactory {
            // The form over the chat goes once there's a factory, and the
            // line is in view then.
            if self.current == place {
                self.place = Place::Newest;
            } else {
                self.places.remove(&place);
            }
        }
        place
    }

    /// Where the ask of `to` stands or stood, or the factory's chat if that's
    /// a card or a project that isn't there any more. Without a factory none
    /// is.
    fn place_of(&self, to: &NoTo) -> String {
        if self.connection == Connection::NoFactory {
            return LEAD_CHAT.into();
        }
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
        let asks = ask.requested_by.as_str();
        let (no, bot, goes_on) = match &ask.ask {
            Ask::Done(done) => ("not yet: ", done.works_on.as_deref()?, "works on"),
            Ask::Question(_) => ("", asks, "goes on"),
            _ => ("deny: ", asks, "goes on"),
        };
        let others = self.bots_named_in(self.composer.text());
        let others: Vec<&str> = others.into_iter().filter(|other| *other != bot).collect();
        let bot = clean(bot);
        Some(match others.as_slice() {
            [] => format!("{no}{bot} {goes_on} with what you write"),
            [one] => format!("{no}{bot} {goes_on}, {} isn't started", clean(one)),
            _ => format!("{no}{bot} {goes_on}, the others aren't started"),
        })
    }
}

/// `why` as the end of a sentence that goes on after it.
fn ended(why: &str) -> &str {
    why.trim_end_matches('.')
}

#[cfg(test)]
pub(crate) mod tests;
