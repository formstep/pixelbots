//! A bot's page (ADR 58, "A bot's work" in docs/design/sidebar-screens.md):
//! its cards in every project and what it does without one, the work under
//! way first, and which of them the keys are on. Its memory, the page's other
//! view, is `memory`'s, and `view::work` draws this one.

use super::app::{App, Effect, Focus};
use super::memory::MemoryTab;
use super::places::{Place, View};
use super::roll_call;
use forge::cards::{State, ended, shown, state};
use forge::text::card_of;
use forge_proto::{Actor, BotInfo, BotStatus, CardColumn, CardInfo, RunStatus, RunSummary};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::collections::HashSet;

/// How many of the cards done last show until you ask for the rest.
const DONE: usize = 3;

/// What a bot's page keeps.
#[derive(Debug, Default)]
pub struct WorkPage {
    /// The bot, by its id.
    pub bot: String,
    /// What the keys were on last.
    selected: Option<Item>,
    /// The projects all of whose done cards show.
    all_done: HashSet<String>,
}

/// What the keys can be on, by what it is: a row that comes or goes takes no
/// key onto another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Card(u64),
    /// A run without a card.
    Run(u64),
    /// The cards of this project that were done longer ago.
    Done(String),
}

/// How a card stands, in the order they're listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    AtWork,
    /// It failed, asks you or is finished.
    Stopped,
    Ready,
    Backlog,
    Done,
}

/// One thing a bot works on.
#[derive(Debug, Clone, Copy)]
pub enum Task<'a> {
    Card(&'a CardInfo),
    /// Its run that answers on a card it doesn't work on now, by the card's
    /// number, with the card if that's loaded.
    Answer {
        number: u64,
        card: Option<&'a CardInfo>,
        run: &'a RunSummary,
    },
    /// Work without a card.
    Run(&'a RunSummary),
}

impl Task<'_> {
    pub fn item(&self) -> Item {
        match self {
            Self::Card(card) => Item::Card(card.number),
            Self::Answer { number, .. } => Item::Card(*number),
            Self::Run(run) => Item::Run(run.number),
        }
    }

    pub fn standing(&self) -> Standing {
        let state = match self {
            Self::Card(card) if card.column == CardColumn::Done => return Standing::Done,
            Self::Card(card) => state(card),
            Self::Answer { run, .. } | Self::Run(run) => Some(of_run(run)),
        };
        match (state, self) {
            (Some(State::Run { status, .. } | State::Workflow { status, .. }), _) => match status {
                RunStatus::Running | RunStatus::Queued => Standing::AtWork,
                _ => Standing::Stopped,
            },
            (Some(State::WaitsForClaude(_)), _) => Standing::AtWork,
            (Some(State::CanGoOn(_) | State::DidntComeIn | State::ComesIn { .. }), _) => {
                Standing::Stopped
            }
            (_, Self::Card(card)) if card.column == CardColumn::Backlog => Standing::Backlog,
            _ => Standing::Ready,
        }
    }
}

/// How a run stands that works on no card, as a card says it of its own.
pub fn of_run(run: &RunSummary) -> State {
    State::Run {
        number: run.number,
        status: shown(run.status, run.wait_reason),
    }
}

/// What a bot works on in one project, or what belongs to none.
#[derive(Debug)]
pub struct InPlace<'a> {
    /// The project; none for the factory itself.
    pub project: Option<&'a str>,
    pub tasks: Vec<Task<'a>>,
    /// How many more are done.
    pub more: usize,
}

impl InPlace<'_> {
    fn items(&self) -> Vec<Item> {
        let tasks = self.tasks.iter().map(Task::item);
        let more = (self.more > 0).then(|| self.of_the_rest());
        tasks.chain(more).collect()
    }

    /// What stands for the done cards that don't show.
    pub fn of_the_rest(&self) -> Item {
        Item::Done(self.project.unwrap_or_default().into())
    }
}

impl App {
    /// The bot's pages are of `bot` from now on.
    pub(super) fn turn_to_bot(&mut self, bot: &str) {
        if self.work.bot != bot {
            self.work = WorkPage {
                bot: bot.into(),
                ..WorkPage::default()
            };
        }
        if self.memory.bot != bot {
            self.memory = MemoryTab {
                bot: bot.into(),
                ..MemoryTab::default()
            };
        }
    }

    /// Whether `bot` has a run at work now.
    pub fn works(&self, bot: &str) -> bool {
        let of_it = |known: &&BotInfo| known.id == bot;
        let bot = self.bots.iter().find(of_it);
        bot.is_some_and(|bot| bot.status == BotStatus::Running)
    }

    /// Show `view` of `bot`'s page, the keys in it.
    pub(super) fn go_to_bot(&mut self, bot: &str, view: View) -> Vec<Effect> {
        self.go_to_view(&Place::Bot(bot.into()), Some(view), Focus::Within)
    }

    /// What the bot works on: the projects with work under way first, then as
    /// the sidebar has them, and last what's no project's.
    pub fn work_of_bot(&self) -> Vec<InPlace<'_>> {
        let projects = self.projects_in_order().into_iter();
        let projects = projects.map(|project| Some(project.name.as_str()));
        let mut places: Vec<_> = projects
            .chain([None])
            .map(|project| self.work_in(project))
            .filter(|place| !place.tasks.is_empty())
            .collect();
        let works = |place: &InPlace<'_>| {
            let mut tasks = place.tasks.iter();
            tasks.any(|task| task.standing() == Standing::AtWork)
        };
        places.sort_by_key(|place| !works(place));
        places
    }

    fn work_in<'a>(&'a self, project: Option<&'a str>) -> InPlace<'a> {
        let bot = self.work.bot.as_str();
        let its = |card: &'a CardInfo| {
            let runs = card.run.as_ref();
            if runs.is_some_and(|run| run.bot == bot && !ended(run.status)) {
                return Some(Task::Card(card));
            }
            let assigned = card.assignee == Some(Actor::Bot(bot.into()));
            let answer = self.answer_on(card.number);
            let answer = answer.map(|run| Task::Answer {
                number: card.number,
                card: Some(card),
                run,
            });
            answer.or(assigned.then_some(Task::Card(card)))
        };
        let here = |card: &&CardInfo| Some(card.project.as_str()) == project;
        let cards = self.board.info.iter().flat_map(|board| &board.cards);
        let mut tasks: Vec<_> = cards.filter(here).filter_map(its).collect();
        let alone = |run: &'a RunSummary| {
            let (place, task) = match card_of(&run.channel) {
                Some(number) => {
                    // The card's own row says it, or the newest run there does.
                    let newest = self.answer_on(number)?.number == run.number;
                    if !newest || self.board.card(number).is_some() {
                        return None;
                    }
                    let place = self.board.project_of(number).unwrap_or(&run.project);
                    let card = None;
                    (place, Task::Answer { number, card, run })
                }
                None => (run.channel.as_str(), Task::Run(run)),
            };
            let there = self.projects.named(place);
            let there = there.map(|project| project.name.as_str());
            (there == project).then_some(task)
        };
        tasks.extend(self.without_a_card().filter_map(alone));
        // The cards done last come last on the board.
        let done = tasks.iter().filter(|t| t.standing() == Standing::Done);
        let done = done.count();
        tasks.sort_by_key(Task::standing);
        let first_done = tasks.len() - done;
        tasks[first_done..].reverse();
        let all = self.work.all_done.contains(project.unwrap_or_default());
        let more = if all { 0 } else { done.saturating_sub(DONE) };
        tasks.truncate(tasks.len() - more);
        InPlace {
            project,
            tasks,
            more,
        }
    }

    /// The bot's runs that haven't ended and work on no card. Reading for a
    /// roll call is no work (spec §17.2).
    fn without_a_card(&self) -> impl Iterator<Item = &RunSummary> {
        let its = |run: &&RunSummary| run.bot == self.work.bot && run.card.is_none();
        let works = |run: &&RunSummary| !ended(run.status) && !roll_call::is_of_one(run);
        self.runs.iter().filter(its).filter(works)
    }

    /// The newest of those that answers on card `number`.
    fn answer_on(&self, number: u64) -> Option<&RunSummary> {
        let there = |run: &&RunSummary| card_of(&run.channel) == Some(number);
        self.without_a_card()
            .filter(there)
            .max_by_key(|run| run.number)
    }

    /// The bot's run on `task` that says most of it: the one its card is on,
    /// or its newest there.
    pub fn run_of_task<'a>(&'a self, task: Task<'a>) -> Option<&'a RunSummary> {
        let card = match task {
            Task::Card(card) => card,
            Task::Answer { run, .. } | Task::Run(run) => return Some(run),
        };
        let its = |run: &&RunSummary| run.card == Some(card.number) && run.bot == self.work.bot;
        let runs = self.runs.iter().filter(its);
        let on_card = card.run.as_ref().map(|run| run.number);
        runs.max_by_key(|run| (Some(run.number) == on_card, run.number))
    }

    /// Everything the keys can be on.
    fn work_items(&self) -> Vec<Item> {
        let places = self.work_of_bot();
        places.iter().flat_map(InPlace::items).collect()
    }

    /// Whether the bot has anything to work on.
    pub fn has_work(&self) -> bool {
        !self.work_items().is_empty()
    }

    /// What the keys are on, while they're in the page.
    pub fn work_at(&self) -> Option<Item> {
        let within = self.focus() == Focus::Within;
        within.then(|| self.work_lit()).flatten()
    }

    /// What they'd be on: what they were on last if it's there, else the top.
    fn work_lit(&self) -> Option<Item> {
        let mut items = self.work_items();
        let was = self.work.selected.as_ref();
        let at = was.and_then(|was| items.iter().position(|item| item == was));
        (!items.is_empty()).then(|| items.swap_remove(at.unwrap_or(0)))
    }

    /// Light the row `run` is on, if it has one.
    pub(super) fn light_run(&mut self, run: u64) {
        let card = self.run_numbered(run).and_then(|run| run.card);
        self.work.selected = Some(card.map_or(Item::Run(run), Item::Card));
    }

    /// Go `by` rows down the list, or up.
    pub(super) fn step_work(&mut self, by: isize) {
        let mut items = self.work_items();
        let Some(last) = items.len().checked_sub(1) else {
            return;
        };
        let lit = self.work_lit();
        let at = items.iter().position(|item| Some(item) == lit.as_ref());
        let to = at.unwrap_or(0).saturating_add_signed(by).min(last);
        self.work.selected = Some(items.swap_remove(to));
    }

    /// A key on what the bot works on.
    pub(super) fn work_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.step_work(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step_work(1),
            KeyCode::Home => self.step_work(isize::MIN),
            KeyCode::End => self.step_work(isize::MAX),
            KeyCode::Enter => return self.open_work(),
            KeyCode::Esc => self.go_out(),
            _ => {}
        }
        Vec::new()
    }

    /// A click on `item`, with the keys on `was` before it: they're on it,
    /// and clicked again it's `⏎`.
    pub(super) fn click_work(&mut self, item: Item, was: Focus) -> Vec<Effect> {
        if was == Focus::Within && self.work_lit().as_ref() == Some(&item) {
            return self.open_work();
        }
        self.work.selected = Some(item);
        Vec::new()
    }

    /// The chat `run` is in; none if it's the one you had with a bot alone,
    /// which has no page any more.
    fn chat_of_run(&self, run: u64) -> Option<&str> {
        let chat = self.run_numbered(run)?.channel.as_str();
        (!chat.starts_with('@')).then_some(chat)
    }

    /// Whether `⏎` opens anything on what the keys are on.
    pub fn work_opens(&self) -> bool {
        match self.work_lit() {
            Some(Item::Card(_) | Item::Done(_)) => true,
            Some(Item::Run(run)) => self.chat_of_run(run).is_some(),
            None => false,
        }
    }

    /// `⏎`: the card, the chat a run without one is in, or the rest of what's
    /// done, with the keys on the first of those.
    fn open_work(&mut self) -> Vec<Effect> {
        match self.work_lit() {
            Some(Item::Card(card)) => self.open_card(card),
            Some(Item::Run(run)) => {
                let chat = self.chat_of_run(run).map(String::from);
                chat.map_or_else(Vec::new, |chat| self.go_to_chat(&chat, Focus::Navigating))
            }
            Some(item @ Item::Done(_)) => {
                let items = self.work_items();
                let at = items.iter().position(|other| *other == item);
                if let Item::Done(project) = item {
                    self.work.all_done.insert(project);
                }
                self.work.selected = at.and_then(|at| self.work_items().into_iter().nth(at));
                Vec::new()
            }
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
