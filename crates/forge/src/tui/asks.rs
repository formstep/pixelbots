//! The asks waiting on you, and what you did with each so far (spec §8.4,
//! §17.3): put it off, answered it and wait for forged's reply, or edited
//! its command, or picked an answer. One place, so whatever goes with an ask
//! goes when it does.

use super::not_done::whether_done;
use forge::asks::Act;
use forge_proto::{ApprovalInfo, Ask, AskTarget, PermissionAsk};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// What you did with an ask that is still open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// Put off with esc: it waits under Waiting, with no card in the chat.
    Later,
    /// Answered; forged hasn't replied, so it shows no card.
    Answering,
}

#[derive(Debug, Default)]
pub struct Asks {
    /// Oldest first, as forged lists them.
    list: Vec<ApprovalInfo>,
    /// An ask with no entry is open.
    held: HashMap<u64, Held>,
    /// Your edited command for an ask, used by the answer you pick next;
    /// kept until the ask is gone, so a refused answer loses no edit.
    edit: Option<(u64, String)>,
    /// The answer you're on in an ask's card, before `⏎` gives it. There's
    /// none until you pick one, so no `⏎` typed for something else answers.
    picked: Option<(u64, Act)>,
    /// The card last drawn, and when it first was.
    shown: Option<(u64, Instant)>,
}

impl Asks {
    /// The asks as forged listed them last: what you did with asks that
    /// are gone goes with them.
    pub fn take(&mut self, list: Vec<ApprovalInfo>) {
        self.list = list;
        let open = |id: &u64| self.list.iter().any(|a| a.id == *id);
        self.held.retain(|id, _| open(id));
        self.edit = self.edit.take().filter(|(id, _)| open(id));
    }

    pub fn iter(&self) -> impl Iterator<Item = &ApprovalInfo> {
        self.list.iter()
    }

    pub fn get(&self, id: u64) -> Option<&ApprovalInfo> {
        self.list.iter().find(|a| a.id == id)
    }

    /// The oldest ask in the chat `place` that takes a card there: not put
    /// off, not answered.
    pub fn card_in(&self, place: &str) -> Option<&ApprovalInfo> {
        self.list
            .iter()
            .find(|a| a.channel.as_deref() == Some(place) && !self.held.contains_key(&a.id))
    }

    /// The ask whether card `number` is done, put off or not, unless you
    /// answered it.
    pub fn whether_done(&self, number: u64) -> Option<&ApprovalInfo> {
        self.list.iter().find(|a| {
            whether_done(a).is_some_and(|done| done.card == number) && !self.answering(a.id)
        })
    }

    /// Ask `id` takes a card again, with no answer picked.
    pub fn open_again(&mut self, id: u64) {
        self.held.remove(&id);
        self.picked = None;
    }

    /// Ask `id`, unless you answered it and forged hasn't replied.
    pub fn unanswered(&self, id: u64) -> Option<&ApprovalInfo> {
        self.get(id).filter(|_| !self.answering(id))
    }

    pub fn answering(&self, id: u64) -> bool {
        self.held.get(&id) == Some(&Held::Answering)
    }

    /// esc: its card goes; it waits under Waiting.
    pub fn put_off(&mut self, id: u64) {
        self.held.insert(id, Held::Later);
        self.picked = None;
    }

    /// You answered it: its card goes until forged replies.
    pub fn answer(&mut self, id: u64) {
        self.held.insert(id, Held::Answering);
        self.picked = None;
    }

    /// forged refused your answer: the ask is yours again.
    pub fn refused(&mut self, id: u64) {
        self.held.remove(&id);
    }

    /// forged restarted: replies cut off never come, and the asks still
    /// open come again with cards.
    pub fn reconnected(&mut self) {
        self.held.retain(|_, held| *held != Held::Answering);
    }

    /// `/asks`: everything put off or still without a reply has its card
    /// again (forged refuses a second answer).
    pub fn bring_back(&mut self) {
        self.held.clear();
    }

    /// Your edit of ask `id`'s command, if you made one.
    pub fn edit_for(&self, id: u64) -> Option<&str> {
        self.edit
            .as_ref()
            .filter(|(edited, _)| *edited == id)
            .map(|(_, command)| command.as_str())
    }

    /// Keep `command` for the answer to ask `id` you pick next. An empty
    /// one drops the edit, and so does the command as it was asked: what
    /// you were shown has secrets and hidden characters marked, so sending
    /// it back would run something else than the bot asked.
    pub fn edited(&mut self, id: u64, command: String) {
        let as_asked = matches!(
            self.get(id).map(|a| &a.ask),
            Some(Ask::Permission(PermissionAsk {
                target: AskTarget::Command { line, .. },
                ..
            })) if line.trim() == command
        );
        self.edit = (!command.is_empty() && !as_asked).then_some((id, command));
        // What you picked was for the command as it stood.
        self.picked = None;
    }

    /// The answer you've picked in ask `id`'s card, if you have.
    pub fn picked(&self, id: u64) -> Option<Act> {
        self.picked
            .filter(|(ask, _)| *ask == id)
            .map(|(_, act)| act)
    }

    /// Move the pick in ask `id`'s card `by` of its `answers`, stopping at
    /// the ends; the first move lands on the end it comes from.
    pub fn pick(&mut self, id: u64, answers: &[Act], by: isize) {
        let Some(last) = answers.len().checked_sub(1) else {
            return;
        };
        let here = self.picked(id);
        let here = here.and_then(|act| answers.iter().position(|a| *a == act));
        let next = match here {
            Some(here) => here.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => 0,
        };
        self.picked = Some((id, answers[next]));
    }

    /// No answer is picked any more.
    pub fn unpick(&mut self) {
        self.picked = None;
    }

    /// The screen was drawn at `at` with `card` on it: a card first shown
    /// now starts settling.
    pub fn drawn(&mut self, card: Option<u64>, at: Instant) {
        // A pick lasts while its card is on screen.
        self.picked = self.picked.filter(|(id, _)| card == Some(*id));
        self.shown = match (self.shown, card) {
            (Some((shown, since)), Some(id)) if shown == id => Some((shown, since)),
            (_, Some(id)) => Some((id, at)),
            (_, None) => None,
        };
    }

    /// Whether `card` has been on screen for `settle` (spec §17.3: a key
    /// never answers an ask you haven't seen).
    pub fn settled(&self, card: u64, settle: Duration) -> bool {
        matches!(self.shown, Some((shown, since)) if shown == card && since.elapsed() >= settle)
    }

    /// Forget when the card was first shown, as if it just came.
    #[cfg(test)]
    pub fn unseen(&mut self) {
        self.shown = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::keys::asks::tests::ask;

    fn asks() -> Asks {
        let mut asks = Asks::default();
        asks.take(vec![
            ask(1, "all", "cargo test", &["cargo test"]),
            ask(2, "all", "cargo fmt", &["cargo fmt"]),
            ask(3, "all", "cargo doc", &["cargo doc"]),
        ]);
        asks
    }

    fn card(asks: &Asks) -> Option<u64> {
        asks.card_in("all").map(|a| a.id)
    }

    #[test]
    fn an_ask_put_off_or_answered_takes_no_card_until_brought_back() {
        let mut asks = asks();
        assert_eq!(card(&asks), Some(1));
        asks.put_off(1);
        assert_eq!(card(&asks), Some(2), "put off, 1 waits under Waiting");
        asks.answer(2);
        assert_eq!(card(&asks), Some(3), "answered, 2 waits for forged");
        assert!(asks.unanswered(2).is_none() && asks.unanswered(1).is_some());
        assert_eq!(asks.card_in("@developer").map(|a| a.id), None);

        asks.refused(2);
        assert_eq!(card(&asks), Some(2), "refused, 2 is yours again");
        asks.answer(2);
        asks.reconnected();
        assert_eq!(card(&asks), Some(2), "no reply comes after a restart");
        asks.bring_back();
        assert_eq!(card(&asks), Some(1), "/asks brings back what you put off");

        // Put off, then answered from Waiting: a refused answer brings its
        // card back to the chat, as any refused answer does.
        asks.put_off(1);
        asks.answer(1);
        asks.refused(1);
        assert_eq!(card(&asks), Some(1));
    }

    #[test]
    fn what_you_did_with_an_ask_goes_with_it() {
        let mut asks = asks();
        asks.put_off(1);
        asks.answer(2);
        asks.edited(3, "cargo doc --no-deps".into());
        assert_eq!(asks.edit_for(3), Some("cargo doc --no-deps"));
        assert_eq!(asks.edit_for(1), None, "an edit is one ask's");
        asks.take(vec![ask(9, "all", "cargo test", &["cargo test"])]);
        asks.take(vec![
            ask(1, "all", "cargo test", &["cargo test"]),
            ask(2, "all", "cargo fmt", &["cargo fmt"]),
            ask(3, "all", "cargo doc", &["cargo doc"]),
        ]);
        assert_eq!(card(&asks), Some(1), "gone, 1 was put off no more");
        assert!(!asks.answering(2));
        assert_eq!(asks.edit_for(3), None);
        asks.edited(3, String::new());
        assert_eq!(asks.edit_for(3), None, "an empty edit is none");
    }

    #[test]
    fn a_card_settles_from_when_it_was_first_drawn() {
        let mut asks = asks();
        let then = Instant::now();
        asks.drawn(Some(1), then);
        assert!(!asks.settled(1, Duration::from_secs(60)));
        assert!(asks.settled(1, Duration::ZERO));
        assert!(!asks.settled(2, Duration::ZERO), "only the card drawn");
        asks.drawn(Some(1), Instant::now() + Duration::from_secs(60));
        assert!(
            asks.settled(1, Duration::ZERO),
            "drawn again, it keeps its start"
        );
        asks.drawn(None, Instant::now());
        assert!(
            !asks.settled(1, Duration::ZERO),
            "gone from screen, it starts over"
        );
    }
}
