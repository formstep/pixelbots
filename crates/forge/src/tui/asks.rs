//! The asks waiting on you, and what you did with each so far (spec §8.4,
//! §17.3): answered it and wait for forged's reply, or edited its command, or
//! picked an answer, or wrote why not and didn't send it. One place, so
//! whatever goes with an ask goes when it does.

use super::not_done::whether_done;
use super::saying_no::{No, NoTo};
use forge::asks::{Act, Answer, answers};
use forge_proto::{ApprovalInfo, Ask, AskEnded, AskTarget, PermissionAsk};
use std::collections::{HashMap, HashSet};

/// The answers `ask`'s card shows: those it's offered.
pub fn answers_shown(ask: &Ask) -> Vec<Answer> {
    let mut shown = answers(ask);
    shown.retain(Answer::offered);
    shown
}

/// How far on ask `id`'s card is read, by the first row that shows of the
/// part that's read on in.
#[derive(Debug, Clone, Copy)]
struct Read {
    id: u64,
    from: usize,
}

#[derive(Debug, Default)]
pub struct Asks {
    /// Oldest first, as forged lists them.
    list: Vec<ApprovalInfo>,
    /// Those you answered and forged hasn't replied to: they show no card.
    answered: HashSet<u64>,
    /// Your edited command for an ask, used by the answer you pick next;
    /// kept until the ask is gone, so a refused answer loses no edit.
    edit: Option<(u64, String)>,
    /// The answer you're on in an ask's card, before `⏎` gives it. There's
    /// none until you pick one, so no `⏎` typed for something else answers.
    picked: Option<(u64, Act)>,
    /// How far you've read the plan you read last.
    read: Option<Read>,
    /// The plans whose end you've had in view.
    read_to_end: HashSet<u64>,
    /// What you wrote for a no and didn't send, one for an ask.
    unsent: Vec<No>,
    /// The nos forged may have taken: the connection ended before it said so,
    /// as is said beside each.
    in_doubt: Vec<(No, String)>,
    /// The ask you said no to last, until your next key or click: refused
    /// before that, the no is yours to write on.
    said_last: Option<u64>,
    /// The project you said yes to last, until your next key or click.
    making: Option<Making>,
    /// How the asks that wait no more ended, as forged said beside their
    /// messages or as they did. An ask ends once, so nothing leaves.
    ended: HashMap<u64, AskEnded>,
}

/// A project a yes of yours makes.
#[derive(Debug)]
struct Making {
    /// The plan's ask.
    ask: u64,
    project: String,
    /// Whether forged said it's made.
    made: bool,
}

impl Asks {
    /// The asks as forged listed them last: what you did with asks that
    /// are gone goes with them, but for the words you wrote for a no, which
    /// come back.
    #[must_use]
    pub fn take(&mut self, list: Vec<ApprovalInfo>) -> Vec<No> {
        self.list = list;
        let open = |id: &u64| self.list.iter().any(|a| a.id == *id);
        self.answered.retain(open);
        self.edit = self.edit.take().filter(|(id, _)| open(id));
        self.read = self.read.filter(|read| open(&read.id));
        self.read_to_end.retain(open);
        let unsent = std::mem::take(&mut self.unsent).into_iter();
        let (waits, gone) = unsent.partition(|no| self.still(&no.to).is_some());
        self.unsent = waits;
        gone
    }

    /// forged says how each of these asks ended.
    pub fn have_ended(&mut self, told: impl IntoIterator<Item = (u64, AskEnded)>) {
        self.ended.extend(told);
    }

    /// How ask `id` ended, if it has and that's known.
    pub fn ended(&self, id: u64) -> Option<AskEnded> {
        self.ended.get(&id).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ApprovalInfo> {
        self.list.iter()
    }

    pub fn get(&self, id: u64) -> Option<&ApprovalInfo> {
        self.list.iter().find(|a| a.id == id)
    }

    /// The oldest ask in the chat `place` that takes a card there: one you
    /// haven't answered.
    pub fn card_in(&self, place: &str) -> Option<&ApprovalInfo> {
        self.list
            .iter()
            .find(|a| a.channel.as_deref() == Some(place) && !self.answering(a.id))
    }

    /// The ask whether card `number` is done, unless you answered it.
    pub fn whether_done(&self, number: u64) -> Option<&ApprovalInfo> {
        self.list.iter().find(|a| {
            whether_done(a).is_some_and(|done| done.card == number) && !self.answering(a.id)
        })
    }

    /// Ask `id`, unless you answered it and forged hasn't replied.
    pub fn unanswered(&self, id: u64) -> Option<&ApprovalInfo> {
        self.get(id).filter(|_| !self.answering(id))
    }

    pub fn answering(&self, id: u64) -> bool {
        self.answered.contains(&id)
    }

    /// You answered it: its card goes until forged replies.
    pub fn answer(&mut self, id: u64) {
        self.answered.insert(id);
        self.picked = None;
    }

    /// The ask a no is for, or the one that came in its place, while it asks.
    pub fn still(&self, to: &NoTo) -> Option<&ApprovalInfo> {
        let its = |a: &&ApprovalInfo| NoTo::of(a).is_some_and(|other| to.is_for_the_ask_of(&other));
        self.get(to.id).or_else(|| self.list.iter().find(its))
    }

    /// You said no to it, the last thing you did.
    pub fn said_no(&mut self, id: u64) {
        self.answer(id);
        self.said_last = Some(id);
    }

    /// Whether you've done nothing since you said no to ask `id`.
    pub fn was_said_last(&self, id: u64) -> bool {
        self.said_last == Some(id)
    }

    /// You pressed a key or clicked.
    pub fn went_on(&mut self) {
        self.said_last = None;
        self.making = None;
    }

    /// You said yes to the plan of ask `ask`, for `project`.
    pub fn makes(&mut self, ask: u64, project: String) {
        self.making = Some(Making {
            ask,
            project,
            made: false,
        });
    }

    /// forged took your answer to ask `id`.
    pub fn taken(&mut self, id: u64) {
        if let Some(making) = self.making.as_mut().filter(|making| making.ask == id) {
            making.made = true;
        }
    }

    /// The project you just had made, if nothing was pressed since.
    pub fn just_made(&self) -> Option<&str> {
        let made = self.making.as_ref().filter(|making| making.made);
        made.map(|making| making.project.as_str())
    }

    /// Keep the words of a no that wasn't sent, under any that are there.
    pub fn keep_words(&mut self, no: No) {
        let mut unsent = self.unsent.iter_mut();
        match unsent.find(|had| had.to.is_for_the_ask_of(&no.to)) {
            Some(had) => had.words = format!("{}\n{}", had.words, no.words),
            None => self.unsent.push(no),
        }
    }

    /// The words kept for a no to the ask of `to`, to write on.
    pub fn take_words(&mut self, to: &NoTo) -> Option<String> {
        let its = |no: &No| no.to.is_for_the_ask_of(to);
        let at = self.unsent.iter().position(its)?;
        Some(self.unsent.remove(at).words)
    }

    /// forged may have taken `no`, or not, and `why` that isn't known.
    pub fn doubt(&mut self, no: No, why: String) {
        self.in_doubt.push((no, why));
    }

    /// The nos in doubt, now that a new list says of each whether it's still
    /// asked, or that none will come.
    pub fn take_doubts(&mut self) -> Vec<(No, String)> {
        std::mem::take(&mut self.in_doubt)
    }

    /// forged refused your answer: the ask is yours again.
    pub fn refused(&mut self, id: u64) {
        self.answered.remove(&id);
    }

    /// `/asks`, or forged restarted, so that replies cut off never come:
    /// everything still without one has its card again. forged refuses a
    /// second answer.
    pub fn bring_back(&mut self) {
        self.answered.clear();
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

    /// The first row that shows of what's read on in on ask `id`'s card.
    pub fn read_on_from(&self, id: u64) -> usize {
        self.read
            .filter(|read| read.id == id)
            .map_or(0, |read| read.from)
    }

    /// Read on in ask `id`'s card, to its row `from`.
    pub fn read_on(&mut self, id: u64, from: usize) {
        self.read = Some(Read { id, from });
    }

    /// Whether the end of ask `id`'s card was in view, however far on it's
    /// read now.
    pub fn was_read(&self, id: u64) -> bool {
        self.read_to_end.contains(&id)
    }

    /// The end of ask `id`'s card is in view.
    pub fn now_read(&mut self, id: u64) {
        self.read_to_end.insert(id);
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

    /// The screen was drawn with the card of ask `id` on it, or with none: a
    /// pick lasts while its card is there.
    pub fn on_screen(&mut self, id: Option<u64>) {
        self.picked = self.picked.filter(|(picked, _)| id == Some(*picked));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::keys::asks::tests::ask;

    fn asks() -> Asks {
        let mut asks = Asks::default();
        assert_eq!(asks.take(three()), []);
        asks
    }

    fn three() -> Vec<ApprovalInfo> {
        vec![
            ask(1, "all", "cargo test", &["cargo test"]),
            ask(2, "all", "cargo fmt", &["cargo fmt"]),
            ask(3, "all", "cargo doc", &["cargo doc"]),
        ]
    }

    fn card(asks: &Asks) -> Option<u64> {
        asks.card_in("all").map(|a| a.id)
    }

    #[test]
    fn an_answered_ask_takes_no_card_until_brought_back() {
        let mut asks = asks();
        assert_eq!(card(&asks), Some(1));
        asks.answer(1);
        assert_eq!(card(&asks), Some(2), "answered, 1 waits for forged");
        assert!(asks.unanswered(1).is_none() && asks.unanswered(2).is_some());
        assert_eq!(asks.card_in("shop").map(|a| a.id), None);

        asks.refused(1);
        assert_eq!(card(&asks), Some(1), "refused, 1 is yours again");
        asks.answer(1);
        asks.bring_back();
        assert_eq!(card(&asks), Some(1), "no reply comes after a restart");
    }

    #[test]
    fn what_you_did_with_an_ask_goes_with_it() {
        let mut asks = asks();
        asks.answer(2);
        asks.edited(3, "cargo doc --no-deps".into());
        assert_eq!(asks.edit_for(3), Some("cargo doc --no-deps"));
        assert_eq!(asks.edit_for(1), None, "an edit is one ask's");
        let another = vec![ask(9, "all", "cargo test", &["cargo test"])];
        assert_eq!(asks.take(another), []);
        assert_eq!(asks.take(three()), []);
        assert!(!asks.answering(2), "gone, it was answered no more");
        assert_eq!(asks.edit_for(3), None);
        asks.edited(3, String::new());
        assert_eq!(asks.edit_for(3), None, "an empty edit is none");
    }
}
