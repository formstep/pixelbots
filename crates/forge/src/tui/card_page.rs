//! A card's page (spec §17.2): the card lit in a project's list is a place
//! like the project's chat, and stands beside the list as that does, drawn
//! with the chat's own rows. Here is
//! which place the screen shows and where that's scrolled to, what a message
//! of yours on the card does, and which of them its bot has yet to read.
//! How it looks is `view::chat::card`'s.

use super::app::{App, ComposerMode, Screen};
use super::details::Level;
use super::messages::{Author, Entry, Place};
use super::page_prompt::About;
use super::project::Right;
use super::{roll_call, view};
use forge::cards::ended;
use forge::mentions::mentions;
use forge::works::is_over;
use forge_proto::{ALL, Actor, CardColumn, CardInfo, RunStatus, RunSummary, WorkflowStatus};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

/// Where a card opens: at its newest message, or at what it asks for while
/// no run of it has started.
static NEWEST: Place = Place::Newest;
static TOP: Place = Place::At {
    spot: None,
    lines: 0,
};

/// What a message of yours on a card does when it names nobody, by where
/// the card is (spec §6.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// Its work hasn't begun: this bot reads it then, if it has one.
    Before(Option<String>),
    Done,
    /// Its work comes in, and this bot, the card's, reads it if it comes
    /// back.
    ComesIn(Option<String>),
    /// It has begun, and nobody is at work: this bot goes on.
    Begun(String),
    /// Something works on it, and this bot, the card's, reads it then.
    AtWork(String, When),
    /// It can't be worked before these cards are done, and this bot, the
    /// card's, answers.
    Answers(String, Vec<u64>),
    /// It has begun, and there's neither a bot on it nor a lead.
    Nobody,
}

/// When a card's bot reads what you wrote while something worked on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// Its run goes on.
    RunEnds,
    /// The card's workflow goes on, whoever's step it's at.
    NextRun,
    /// Its work broke off, and nothing follows by itself.
    WorksOn,
}

impl fmt::Display for When {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::RunEnds => "when its run ends",
            Self::NextRun => "in its next run",
            Self::WorksOn => "when it works on",
        })
    }
}

/// Which bot reads a message of yours that it hasn't yet, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub bot: String,
    pub when: When,
}

/// Whom a message on a card names.
#[derive(Debug, Default, PartialEq, Eq)]
struct Named<'a> {
    bots: Vec<&'a str>,
    you: bool,
    /// Names nobody has, and `@all`, which asks nobody there.
    unknown: Vec<String>,
}

/// The order a card's messages stand in, by their index in its log.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub read: Vec<usize>,
    /// Yours that its bot has yet to read, which stand last, and which bot
    /// reads each when.
    pub unread: Vec<(usize, Unread)>,
}

impl App {
    /// The card whose page is on screen: the one lit in its project's list.
    /// No card doesn't mean the chat is there: that's [`App::right`]'s to
    /// say.
    pub fn card_page(&self) -> Option<u64> {
        match self.right()? {
            Right::Card(card) => Some(card),
            Right::Chat => None,
        }
    }

    /// Whether the screen shows a place's messages: the open chat's or a
    /// card's.
    pub fn shows_a_place(&self) -> bool {
        self.screen == Screen::Chat && !self.list_covers()
    }

    /// The place you're in: the card whose page is on screen, or else the
    /// open chat.
    pub fn here(&self) -> Cow<'_, str> {
        match self.right() {
            Some(Right::Card(card)) => Cow::Owned(format!("#{card}")),
            Some(Right::Chat) | None => Cow::Borrowed(&self.current),
        }
    }

    /// Where the place you're in is scrolled to.
    pub fn place_here(&self) -> &Place {
        let card = match self.right() {
            Some(Right::Card(card)) => card,
            Some(Right::Chat) | None => return &self.place,
        };
        let opens = if self.has_started(card) {
            &NEWEST
        } else {
            &TOP
        };
        self.board.place.as_ref().unwrap_or(opens)
    }

    /// Scroll the place you're in to `place`.
    pub(super) fn go_to(&mut self, place: Place) {
        match self.right() {
            Some(Right::Card(_)) => self.board.place = Some(place),
            Some(Right::Chat) | None => self.place = place,
        }
    }

    /// How much the screen you're on shows of a run's machinery.
    pub fn level_here(&self) -> Level {
        self.details.level(self.details_here())
    }

    /// Open card `number`'s page where you left it, or where it opens, with
    /// nothing of the one before on it.
    pub(super) fn enter_card(&mut self, number: u64) {
        self.leave_card();
        self.board.open = Some(number);
        self.board.place = self.places.remove(&format!("#{number}"));
        self.folds.left();
        self.left_page();
        self.settle_page();
    }

    /// Close the open card, if there's one: where you were on its page is
    /// kept.
    pub(super) fn leave_card(&mut self) {
        let Some(card) = self.board.open.take() else {
            return;
        };
        if let Some(place) = self.board.place.take() {
            self.places.insert(format!("#{card}"), place);
        }
        self.board.detail = None;
        self.board.unopened = None;
        self.board.notice = None;
        self.sought = None;
    }

    /// Once all of an opened card is here, hold the place it opened at, so
    /// that a run that starts as you read moves nothing. A text that fits
    /// is at its newest message too, and follows what comes.
    pub(super) fn settle_page(&mut self) {
        let Some(card) = self.card_page() else {
            return;
        };
        if self.board.place.is_some() || !self.has_all_of(card) {
            return;
        }
        self.board.place = Some(if self.has_started(card) {
            Place::Newest
        } else {
            view::first_place(self)
        });
    }

    /// Whether what card `number`'s page shows is here: the card, what was
    /// said on it, and who wrote what it asks for, which only its details
    /// tell of one that changed since it was made. Details that didn't load
    /// hold back nothing else.
    pub fn has_all_of(&self, number: u64) -> bool {
        let detail = self.board.detail.as_ref();
        let known = detail.is_some_and(|detail| detail.card.number == number);
        let settled = known || self.board.unopened.is_some();
        let card = self.board.card(number);
        card.is_some_and(|card| card.version == 1 || settled) && self.on_card(number).is_some()
    }

    /// Whether a run of card `number` has started, one of its own or a step
    /// of its workflow.
    pub(super) fn has_started(&self, number: u64) -> bool {
        let Some(card) = self.board.card(number) else {
            return false;
        };
        card.run.is_some()
            || card.workflow_run.is_some()
            || self.runs.iter().any(|run| run.card == Some(number))
            || !self.own_runs(card).is_empty()
    }

    /// The bot a message on `card` that names nobody is for: the card's, or
    /// the lead once its work has begun without one.
    fn bot_of(&self, card: &CardInfo) -> Option<String> {
        match (&card.assignee, card.column) {
            (Some(Actor::Bot(bot)), _) => Some(bot.clone()),
            (_, CardColumn::InProgress | CardColumn::Review) => self.lead().map(String::from),
            _ => None,
        }
    }

    /// The runs of that bot on `card`, the oldest first.
    fn own_runs(&self, card: &CardInfo) -> Vec<&RunSummary> {
        let (bot, place) = (self.bot_of(card), format!("#{}", card.number));
        let its = |run: &&RunSummary| run.channel == place && Some(&run.bot) == bot.as_ref();
        let runs = self.runs.iter().filter(its);
        let mut runs: Vec<_> = runs.filter(|run| !roll_call::is_of_one(run)).collect();
        runs.sort_by_key(|run| (run.created_at_ms, run.number));
        runs
    }

    /// What a message of yours on card `number` does, if the board has it.
    pub fn stage(&self, number: u64) -> Option<Stage> {
        let card = self.board.card(number)?;
        let bot = self.bot_of(card);
        if card.coming.is_some() {
            return Some(Stage::ComesIn(bot));
        }
        Some(match (card.column, bot) {
            (CardColumn::Backlog | CardColumn::Ready, bot) => Stage::Before(bot),
            (CardColumn::Done, _) => Stage::Done,
            (_, None) => Stage::Nobody,
            // Who leads answers on a card of nobody's, whatever goes on.
            (_, Some(bot)) if card.assignee.is_none() => Stage::Begun(bot),
            (_, Some(bot)) => match going(card) {
                Some(when) => Stage::AtWork(bot, when),
                None if card.waits_for.is_empty() => Stage::Begun(bot),
                None => Stage::Answers(bot, card.waits_for.clone()),
            },
        })
    }

    /// What `⏎` does with what you're writing on the card, said as you
    /// write; none for a command, nor where it names a bot, whose run you
    /// confirm.
    pub fn does_on_card(&self) -> Option<String> {
        let About::Card(card) = self.page_about()? else {
            return None;
        };
        if self.saying_whats_missing().is_some() {
            return self.works_on_with_it();
        }
        let text = self.composer.text().trim();
        let message = self.composer_mode() == ComposerMode::Message && !text.starts_with('/');
        if !message || is_a_stop(text) {
            return None;
        }
        let named = self.named_in(text);
        if !named.bots.is_empty() {
            return None;
        }
        if !named.unknown.is_empty() {
            // A name you're picking isn't written yet.
            let written = self.completion().is_none();
            return Self::nobody_on_card(&named.unknown).filter(|_| written);
        }
        Some(match self.stage(card)? {
            _ if named.you => "a note: it starts nobody".into(),
            Stage::Before(_) | Stage::Done | Stage::ComesIn(_) => "a note: it starts nobody".into(),
            Stage::Begun(bot) => format!("{bot} works on"),
            Stage::AtWork(bot, when) => format!("{bot} reads it {when}"),
            Stage::Answers(bot, waits_for) => {
                let more = match waits_for.len() {
                    0 | 1 => String::new(),
                    all => format!(" and {} more", all - 1),
                };
                let first = waits_for.first()?;
                format!("{bot} answers: the card waits for #{first}{more}")
            }
            Stage::Nobody => return None,
        })
    }

    /// Whom `text` names, as forged reads what you write on a card (spec
    /// §6.2).
    fn named_in(&self, text: &str) -> Named<'_> {
        let mut named = Named::default();
        for (_, name) in mentions(text) {
            match self.called(name) {
                Some(bot) => named.bots.push(bot),
                None if self.is_you(name) => named.you = true,
                None => named.unknown.push(name.to_string()),
            }
        }
        named
    }

    /// The bots `text` names, each as often as it does.
    pub(super) fn bots_named_in(&self, text: &str) -> Vec<&str> {
        self.named_in(text).bots
    }

    /// Whether `text` is for `bot`, the card's: it names it, or nobody at
    /// all. A name that's nobody's is a slip, and your own a note.
    fn is_for(&self, bot: &str, text: &str) -> bool {
        let named = self.named_in(text);
        named.bots.contains(&bot) || named == Named::default()
    }

    /// When the workflow run that `card` has now began, once its details say.
    fn workflow_began(&self, card: &CardInfo) -> Option<i64> {
        let workflow = card.workflow_run.as_ref()?.number;
        let detail = self.board.detail.as_ref();
        let detail = detail.filter(|detail| detail.card.number == card.number)?;
        let began = detail.activity.iter().rfind(|e| {
            e.kind == "card.started" && e.data["workflow_run"].as_u64() == Some(workflow)
        });
        began.map(|e| e.ts_ms)
    }

    /// The order the messages on card `number` stand in. One of yours that
    /// came while something worked on it stands last until its bot reads
    /// it, and from then on after what the run it came in wrote.
    pub fn order_on(&self, number: u64) -> Order {
        let entries = self.entries();
        let Some((card, bot)) = self
            .board
            .card(number)
            .and_then(|card| Some((card, self.bot_of(card)?)))
        else {
            return Order {
                read: (0..entries.len()).collect(),
                unread: Vec::new(),
            };
        };
        let runs = self.own_runs(card);
        let began = self.workflow_began(card);
        let mut order = Order::default();
        let mut last_of: HashMap<&str, usize> = HashMap::new();
        for (index, e) in entries.iter().enumerate() {
            if let (Author::Bot, Some(run)) = (e.kind, e.run_id.as_deref()) {
                last_of.insert(run, index);
            }
        }
        // Those that stand after a later message, by that one's index.
        let mut moved: HashMap<usize, Vec<usize>> = HashMap::new();
        for (index, e) in entries.iter().enumerate() {
            let to_it = e.kind == Author::You && !is_a_stop(&e.text) && self.is_for(&bot, &e.text);
            let unread = to_it.then(|| unread(card, &runs, began, e)).flatten();
            let during = came_during(&runs, e).filter(|_| to_it);
            let last = during.and_then(|run| last_of.get(run.id.as_str()));
            match (unread, last) {
                (Some(when), _) => order.unread.push((
                    index,
                    Unread {
                        bot: bot.clone(),
                        when,
                    },
                )),
                (None, Some(&last)) if last > index => moved.entry(last).or_default().push(index),
                _ => order.read.push(index),
            }
            order.read.extend(moved.remove(&index).unwrap_or_default());
        }
        order
    }

    /// What's wrong with a message that was posted on a card, if anything:
    /// whom it named that isn't there, or can't be asked there.
    pub(super) fn nobody_on_card(unknown: &[String]) -> Option<String> {
        let (all, names): (Vec<_>, Vec<_>) = unknown.iter().partition(|name| *name == ALL);
        let mut said = Vec::new();
        if !names.is_empty() {
            let names: Vec<String> = names.iter().map(|name| format!("@{name}")).collect();
            said.push(format!("no bot called {}", names.join(", ")));
        }
        if !all.is_empty() {
            said.push("@all asks nobody on a card".to_string());
        }
        (!said.is_empty()).then(|| said.join(" · "))
    }
}

/// What works on `card` now, by when its bot reads what you write
/// meanwhile: its newest run or its newest workflow run, as forged counts
/// them (`going` in forge-store's `cards::ready`). A run it only answered
/// in is neither.
fn going(card: &CardInfo) -> Option<When> {
    let workflow = card.workflow_run.as_ref();
    if workflow.is_some_and(|run| !is_over(run.status)) {
        return Some(When::NextRun);
    }
    let run = card.run.as_ref().filter(|run| !ended(run.status))?;
    Some(until(run.status))
}

/// When a message is read that came during a run which is at `status` and
/// hasn't ended.
fn until(status: RunStatus) -> When {
    match status {
        RunStatus::Interrupted => When::WorksOn,
        _ => When::RunEnds,
    }
}

/// When `card`'s bot reads `e`, a message for it, if it hasn't: whatever
/// went on as it came hasn't begun a run of that bot since. `runs` are the
/// bot's on the card, the oldest first, and `began` is when its workflow
/// did.
fn unread(card: &CardInfo, runs: &[&RunSummary], began: Option<i64>, e: &Entry) -> Option<When> {
    if runs.last().is_some_and(|run| run.created_at_ms >= e.ts_ms) {
        return None;
    }
    let workflow = card.workflow_run.as_ref();
    if let Some(workflow) = workflow.filter(|_| began.is_some_and(|began| began < e.ts_ms)) {
        return match workflow.status {
            WorkflowStatus::Completed => None,
            WorkflowStatus::Failed | WorkflowStatus::Cancelled => Some(When::WorksOn),
            _ => Some(When::NextRun),
        };
    }
    // One that only answered you holds nothing back.
    let run = came_during(runs, e).filter(|run| run.card == Some(card.number))?;
    if ended(run.status) {
        broke_off(run).then_some(When::WorksOn)
    } else {
        Some(until(run.status))
    }
}

/// The run of `runs`, the oldest first, that went as `e` came.
fn came_during<'a>(runs: &[&'a RunSummary], e: &Entry) -> Option<&'a RunSummary> {
    let run = runs.iter().rfind(|run| run.created_at_ms < e.ts_ms)?;
    (!ended(run.status) || e.ts_ms <= run.updated_at_ms).then_some(run)
}

/// Whether `run` was stopped or failed, and so starts no other by itself.
fn broke_off(run: &RunSummary) -> bool {
    matches!(run.status, RunStatus::Failed | RunStatus::Cancelled)
}

/// Whether `text` only tells bots to stop, as forged reads it (spec §6.2):
/// that's nothing for one to read.
fn is_a_stop(text: &str) -> bool {
    const BESIDE: [&str; 7] = [
        "guys",
        "all",
        "everyone",
        "everybody",
        "please",
        "now",
        "it",
    ];
    let words = text
        .split_whitespace()
        .filter(|word| !word.starts_with('@'))
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase);
    let words: Vec<String> = words.collect();
    words.iter().any(|word| word == "stop")
        && (words.iter()).all(|word| word == "stop" || BESIDE.contains(&word.as_str()))
}

#[cfg(test)]
pub(crate) mod tests;
