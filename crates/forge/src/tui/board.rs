//! A project's board (spec §10.1, §17.2): the cards by column, the card the
//! keys are on and the one that's open, whose page is `card_page`'s. No
//! terminal, no socket: the keys change it and ask for calls, forged's
//! answers come back as [`BoardMsg`].
//!
//! The selection is a card, not a place: when a card moves (a bot moved it,
//! or Ready started it and forged moved it on) the keys go with it.

mod shown;
mod workflows;

#[cfg(test)]
pub(crate) use shown::tests as shown_tests;
pub use workflows::{Hold, words as workflow_words};

use crate::tui::messages::Place;
use forge::text::clean;
use forge_proto::{
    ALL, BoardColumn, BoardInfo, BoardSummary, CardColumn, CardDetail, CardEditParams, CardInfo,
    EventRecord, WorkflowInfo, WorkflowStatus,
};
use std::collections::HashMap;

/// A call to forged for the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardCall {
    /// A project's board, or with `all` the one of every project's cards.
    Load(String),
    /// Which cards each project has, for those that aren't on the board
    /// shown.
    Boards,
    /// Load a card with its activity; what's written on it loads as a
    /// chat's messages do.
    Open(u64),
    /// A change to a card's fields; the runtime names the factory.
    Edit(CardEditParams),
    /// Take back your yes to a card whose work comes in.
    TakeBack(u64),
    /// Pause a card's workflow run, or let one you paused go on.
    Hold { run: u64, hold: Hold },
    /// The factory's workflows, for `/workflow` to offer.
    Workflows,
}

/// forged's answers to the board's calls.
#[derive(Debug, Clone)]
pub enum BoardMsg {
    Loaded(BoardInfo),
    /// The factory's boards.
    Boards(Vec<BoardSummary>),
    /// They couldn't be listed.
    Unlisted(String),
    Opened(Box<CardDetail>),
    /// A change was made, and the card is now as given; or why not.
    Changed(Result<Box<CardInfo>, String>),
    /// What became of a workflow run `space` paused or let go on, or why
    /// not.
    Held(Result<(u64, WorkflowStatus), String>),
    /// The factory's workflows.
    Workflows(Vec<WorkflowInfo>),
    /// The board couldn't be loaded.
    Failed(String),
    /// Card `card`'s details couldn't.
    Unopened {
        card: u64,
        why: String,
    },
}

/// Whether it's known which cards the projects have, those of boards that
/// aren't shown too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Listed {
    /// Asked for, or not yet.
    #[default]
    Loading,
    Here,
    Failed(String),
}

/// What became of the board shown since it was turned to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Since {
    /// It hasn't been asked for.
    #[default]
    TurnedTo,
    Asked,
    /// It was loaded, so a card it hasn't isn't there any more.
    Loaded,
}

/// The last thing a change said, shown on the board's title line, and on a
/// card's page under its facts until the next key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    /// It's a refusal, not news.
    pub refused: bool,
}

impl Notice {
    /// What a change did.
    pub fn news(text: String) -> Self {
        Self {
            text,
            refused: false,
        }
    }

    /// Why a change wasn't made.
    pub fn refusal(text: String) -> Self {
        Self {
            text,
            refused: true,
        }
    }
}

#[derive(Debug)]
pub struct Board {
    /// The board as last loaded; `None` until it is.
    pub info: Option<BoardInfo>,
    /// The other boards as you left them, by their project: what shows until
    /// they're loaded again.
    kept: HashMap<String, Kept>,
    /// How the board shown is, since it was turned to.
    since: Since,
    /// Why it couldn't be loaded the last time.
    pub failed: Option<String>,
    /// Whose board is shown: a project's, or `all` for every project's cards.
    pub picked: String,
    /// The projects' boards, as loaded with the board.
    pub boards: Vec<BoardSummary>,
    /// Whether those are here as they are now.
    pub listed: Listed,
    /// The column the keys are on, an index into [`Board::columns`].
    pub column: usize,
    /// The card the keys are on; none only on a board without cards.
    pub selected: Option<u64>,
    /// The card whose page is on screen, and its activity once it's loaded.
    pub open: Option<u64>,
    pub detail: Option<CardDetail>,
    /// Why its details didn't load the last time they were asked for, until
    /// they do.
    pub unopened: Option<String>,
    /// Where the open card's page is scrolled to; none until all of the
    /// card is here, and then where it opened.
    pub place: Option<Place>,
    /// Whether a change (`space`, `/workflow`) was sent to forged whose
    /// answer hasn't come: one at a time, so no answer is taken for
    /// another's.
    pub awaiting: bool,
    pub notice: Option<Notice>,
    /// The board was asked for (on connecting, since the chat names
    /// cards, and on every visit): from then on it's kept current.
    pub visited: bool,
    /// The factory's workflows, as loaded with the board.
    pub workflows: Vec<WorkflowInfo>,
}

/// A board you left, and where the keys were on it.
#[derive(Debug)]
struct Kept {
    info: BoardInfo,
    column: usize,
    selected: Option<u64>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            info: None,
            picked: ALL.into(),
            boards: Vec::new(),
            listed: Listed::default(),
            column: 0,
            selected: None,
            open: None,
            detail: None,
            unopened: None,
            kept: HashMap::new(),
            since: Since::default(),
            failed: None,
            place: None,
            awaiting: false,
            notice: None,
            visited: false,
            workflows: Vec::new(),
        }
    }
}

impl Board {
    /// Connecting, or arriving at the board: the board, loaded fresh, and
    /// the open card with it.
    pub fn visit(&mut self) -> Vec<BoardCall> {
        self.visited = true;
        let mut calls = self.reload();
        calls.push(BoardCall::Workflows);
        calls
    }

    fn reload(&mut self) -> Vec<BoardCall> {
        if self.since == Since::TurnedTo {
            self.since = Since::Asked;
        }
        self.listed = Listed::Loading;
        let mut calls = vec![BoardCall::Load(self.picked.clone()), BoardCall::Boards];
        calls.extend(self.open.map(BoardCall::Open));
        calls
    }

    /// An event, if it changes what the board shows: a card's, a run's,
    /// which may be a card's run, or a workflow run's, which may be a
    /// card's work. An ask, too: whether a card's work came in stands in the
    /// ask whether it's done, and a new one takes its place without a word of
    /// the card's. A new version of the factory may change its workflows and
    /// its boards' columns, and a routine switched on or off what a card that
    /// comes into one starts.
    pub fn heard(&mut self, e: &EventRecord) -> Vec<BoardCall> {
        if !self.visited {
            return Vec::new();
        }
        if e.kind == "factory.loaded" {
            let mut calls = self.reload();
            calls.push(BoardCall::Workflows);
            return calls;
        }
        let shown = [
            "card.",
            "run.",
            "approval.",
            "workflow.",
            "project.",
            "routine.",
        ];
        if !shown.iter().any(|k| e.kind.starts_with(k)) {
            return Vec::new();
        }
        // A card's run is queued with `card.started`; the board reloads on
        // that, and on the run a routine fired for.
        if ["run.queued", "routine.fired"].contains(&e.kind.as_str()) {
            return Vec::new();
        }
        self.reload()
    }

    /// An answer from forged.
    pub fn take(&mut self, msg: BoardMsg) {
        match msg {
            BoardMsg::Loaded(info) if self.wants(&info) => {
                self.loaded(info);
                (self.since, self.failed) = (Since::Loaded, None);
            }
            BoardMsg::Boards(boards) => (self.boards, self.listed) = (boards, Listed::Here),
            BoardMsg::Unlisted(why) => self.listed = Listed::Failed(clean(&why)),
            BoardMsg::Opened(detail) => self.opened(*detail),
            BoardMsg::Changed(reply) => self.changed(reply),
            BoardMsg::Held(reply) => self.held(reply),
            BoardMsg::Workflows(list) => self.workflows = list,
            BoardMsg::Failed(why) => {
                let why = clean(&why);
                // Without cards, what stands in their place says it.
                let shown = self.info.is_some();
                self.notice = shown.then(|| Notice::refusal(why.clone()));
                self.failed = Some(why);
            }
            BoardMsg::Unopened { card, why } if self.open == Some(card) => {
                self.unopened = Some(clean(&why));
            }
            BoardMsg::Loaded(_) | BoardMsg::Unopened { .. } => {}
        }
    }

    /// Its columns, left to right; none until it's loaded.
    pub fn columns(&self) -> &[BoardColumn] {
        self.info.as_ref().map_or(&[], |b| &b.columns)
    }

    /// The cards of the column at `at`, in their order: of those that are
    /// done, the last one first.
    pub fn cards_in(&self, at: usize) -> Vec<&CardInfo> {
        let Some(column) = self.columns().get(at) else {
            return Vec::new();
        };
        let cards = self.info.iter().flat_map(|b| &b.cards);
        let mut cards: Vec<_> = cards
            .filter(|c| c.column_id() == column.column.id)
            .collect();
        // A card comes last into a column.
        if column.column.acts_as == CardColumn::Done {
            cards.reverse();
        }
        cards
    }

    /// Where the columns that have cards stand, left to right.
    pub fn filled(&self) -> Vec<usize> {
        let columns = 0..self.columns().len();
        columns
            .filter(|&at| !self.cards_in(at).is_empty())
            .collect()
    }

    /// Where the column `card` is in stands, left to right.
    fn column_of(&self, card: &CardInfo) -> Option<usize> {
        let id = card.column_id();
        self.columns().iter().position(|c| c.column.id == id)
    }

    /// Card `number`: one on the shown board, or the open one if that board
    /// isn't its project's. One the board should have and hasn't is gone.
    pub fn card(&self, number: u64) -> Option<&CardInfo> {
        let has = |card: &CardInfo| {
            let shown = self.info.as_ref().map(|board| board.project.as_str());
            shown.is_some_and(|project| project == ALL || project == card.project)
        };
        let open = || self.detail.as_ref().map(|detail| &detail.card);
        let elsewhere = || open().filter(|card| card.number == number && !has(card));
        self.among_shown(number).or_else(elsewhere)
    }

    /// Card `number` as the board saw it, whose version a change to it
    /// names; else why there's none.
    pub fn seen(&self, number: u64) -> Result<&CardInfo, String> {
        self.card(number)
            .ok_or_else(|| format!("there's no card #{number} on the board"))
    }

    /// The card the keys act on: the open one, else the selected one.
    pub fn current(&self) -> Option<&CardInfo> {
        match self.open {
            Some(open) => self.card(open),
            None => self.among_shown(self.selected?),
        }
    }

    /// The board as loaded: the keys stay on the same card wherever it went.
    /// If it's gone they go to the one in its place, or else to the nearest
    /// column with cards; on a board that's new, to where the work is.
    pub fn loaded(&mut self, info: BoardInfo) {
        let same = |shown: &BoardInfo| shown.project == info.project;
        let new = !self.info.as_ref().is_some_and(same);
        let row = self.row();
        self.info = Some(info);
        let on = self.open.or(self.selected);
        if let Some(card) = on.filter(|&card| self.among_shown(card).is_some()) {
            self.pick(card);
            return;
        }
        let filled = self.filled();
        let nearest = filled.iter().min_by_key(|at| at.abs_diff(self.column));
        let start = nearest.copied().filter(|_| !new);
        self.column = start.or_else(|| self.at_work(&filled)).unwrap_or(0);
        self.select(row);
    }

    /// Of the columns `filled`, the one where the work goes on, or is
    /// nearest to.
    fn at_work(&self, filled: &[usize]) -> Option<usize> {
        use CardColumn::{Backlog, Done, InProgress, Ready, Review};
        let acts_as = |at: &&usize| {
            let column = self.columns()[**at].column.acts_as;
            [InProgress, Review, Ready, Backlog, Done]
                .iter()
                .position(|other| *other == column)
        };
        filled.iter().min_by_key(acts_as).copied()
    }

    /// Take the keys to the card at `row` of their column, or its last.
    fn select(&mut self, row: usize) {
        let here = self.cards_in(self.column);
        let card = here.get(row).or(here.last());
        self.selected = card.map(|card| card.number);
    }

    /// The card you opened, if it's still the open one.
    pub fn opened(&mut self, detail: CardDetail) {
        if self.open == Some(detail.card.number) {
            self.detail = Some(detail);
            self.unopened = None;
        }
    }

    /// Move the keys to the next column left (`-1`) or right (`1`) that has
    /// cards, on the one at the same height there.
    pub fn step_column(&mut self, by: isize) {
        let row = self.row();
        let filled = self.filled();
        let next = if by < 0 {
            filled.iter().rfind(|at| **at < self.column)
        } else {
            filled.iter().find(|at| **at > self.column)
        };
        if let Some(&next) = next {
            self.column = next;
            self.select(row);
        }
    }

    /// Take the keys to card `number`, if it's on the board.
    pub fn pick(&mut self, number: u64) {
        let card = self.among_shown(number);
        if let Some(column) = card.and_then(|c| self.column_of(c)) {
            self.column = column;
            self.selected = Some(number);
        }
    }

    /// Take the keys to the column at `at`, on the card at the same height
    /// there.
    pub fn pick_column(&mut self, at: usize) {
        let row = self.row();
        self.column = at;
        self.select(row);
    }

    /// Move the keys `by` cards up or down the column.
    pub fn step_card(&mut self, by: isize) {
        self.select(self.row().saturating_add_signed(by));
    }

    /// Where the selected card is in its column.
    pub fn row(&self) -> usize {
        let here = self.cards_in(self.column);
        let at = self.current().map(|card| card.number);
        let row = here.iter().position(|card| Some(card.number) == at);
        row.unwrap_or(0)
    }

    /// forged's answer to a change: the keys follow the card, and what came
    /// of it is said, unless the card's page is open, whose facts say it.
    pub fn changed(&mut self, reply: Result<Box<CardInfo>, String>) {
        self.awaiting = false;
        match reply {
            Ok(mut card) => {
                let (number, open) = (card.number, self.open == Some(card.number));
                self.notice = (!open).then(|| Notice::news(said(&card)));
                // It stands in one of the five there, whatever its own
                // project calls its column.
                if self.picked == ALL {
                    card.place = None;
                }
                // Shown at once; the events that follow load the rest.
                let mut cards = self.info.iter_mut().flat_map(|b| &mut b.cards);
                if let Some(shown) = cards.find(|c| c.number == number) {
                    *shown = *card;
                }
                self.pick(number);
            }
            Err(why) => {
                self.notice = Some(Notice::refusal(clean(&why)));
            }
        }
    }

    /// The cards that wait for `number` and aren't done: what starts when
    /// it is.
    pub fn waiting_on(&self, number: u64) -> Vec<u64> {
        self.info
            .iter()
            .flat_map(|b| &b.cards)
            .filter(|c| c.waits_for.contains(&number))
            .map(|c| c.number)
            .collect()
    }

    /// The open card, if its work comes in: ^c takes your yes back.
    pub fn coming(&self) -> Option<u64> {
        let card = self.current()?;
        card.coming.as_ref().map(|_| card.number)
    }

    /// The open card's run, if it isn't over: what ^c stops.
    pub fn live_run(&self) -> Option<u64> {
        let run = self.current()?.run.as_ref()?;
        (!forge::cards::ended(run.status)).then_some(run.number)
    }
}

/// What a change came to, in words: `#61 in progress · ● run #152`.
fn said(card: &CardInfo) -> String {
    let column = forge::cards::column(&card.place().column);
    let mut text = format!("#{} · {column}", card.number);
    if let Some(state) = forge::cards::state(card) {
        text.push_str(" · ");
        text.push_str(&state.words());
    }
    text
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{App, Msg};
    use crate::tui::messages::Page;
    use crate::tui::stands;
    use forge_proto::{Actor, CardPriority, CardRun, RunStatus};

    /// Where the five stand on a board that doesn't name its own.
    const READY: usize = 1;
    const IN_PROGRESS: usize = 2;
    const DONE: usize = 4;

    /// A workflow for cards, and one that isn't.
    pub fn workflows() -> Vec<WorkflowInfo> {
        let workflow = |id: &str, input: &str| WorkflowInfo {
            id: id.into(),
            version: 1,
            input: input.into(),
            workspace: "branch".into(),
            steps: vec!["build".into()],
        };
        vec![workflow("feature", "card"), workflow("heal", "incident")]
    }

    pub fn card(number: u64, column: CardColumn, title: &str) -> CardInfo {
        CardInfo {
            number,
            project: "shop".into(),
            column,
            standing: None,
            place: None,
            title: title.into(),
            description: String::new(),
            priority: CardPriority::Normal,
            labels: Vec::new(),
            assignee: Some(Actor::Bot("developer".into())),
            due: None,
            blocked_by: Vec::new(),
            version: 1,
            created_by: Actor::You,
            created_at_ms: 0,
            updated_at_ms: 0,
            run: None,
            waits_for: Vec::new(),
            workflow: None,
            workflow_run: None,
            coming: None,
            on_no_branch: None,
        }
    }

    pub fn running(mut card: CardInfo, run: u64, status: RunStatus) -> CardInfo {
        card.run = Some(CardRun {
            number: run,
            bot: "developer".into(),
            status,
            wait_reason: None,
            standing: stands::run(status, None),
        });
        stands::card(card)
    }

    /// What's written on card `number` came: by whom, of what kind, and
    /// what, in order.
    pub fn written_on(app: &mut App, number: u64, said: &[(&str, &str, &str)]) {
        let channel = format!("#{number}");
        let messages = (1..).zip(said).map(|(seq, (author, kind, text))| {
            crate::tui::app::tests::message(seq, &channel, author, kind, text)
        });
        let page = Page::new(messages.collect());
        app.update(Msg::History { channel, page });
    }

    /// forged sends the board `info`, and which cards each project has.
    pub fn arrives(app: &mut App, mut info: BoardInfo) {
        info.cards = stands::cards(info.cards);
        let mut boards: Vec<BoardSummary> = Vec::new();
        for card in &info.cards {
            match boards.iter_mut().find(|b| b.project == card.project) {
                Some(its) => its.numbers.push(card.number),
                None => boards.push(BoardSummary {
                    project: card.project.clone(),
                    cards: Vec::new(),
                    numbers: vec![card.number],
                }),
            }
        }
        app.update(Msg::Board(BoardMsg::Boards(boards)));
        app.update(Msg::Board(BoardMsg::Loaded(info)));
    }

    /// The columns of a board that doesn't name its own.
    pub fn five() -> Vec<BoardColumn> {
        CardColumn::ALL.iter().map(|c| (*c).into()).collect()
    }

    /// [`board`], as the board of `shop`.
    pub fn shop_board() -> BoardInfo {
        BoardInfo {
            project: "shop".into(),
            ..board()
        }
    }

    /// The board of every project's cards, like the canvas's: two in backlog, one
    /// waiting in ready, one at work, one done, all of them `shop`'s.
    pub fn board() -> BoardInfo {
        let mut waiting = card(63, CardColumn::Ready, "Document the CSV columns");
        waiting.blocked_by = vec![61];
        waiting.waits_for = vec![61];
        let mut yours = card(64, CardColumn::Backlog, "Rotate JWT signing keys");
        yours.assignee = Some(Actor::You);
        let mut nobodys = card(65, CardColumn::Backlog, "Audit session cookies");
        nobodys.assignee = None;
        BoardInfo {
            project: ALL.into(),
            columns: five(),
            cards: vec![
                yours,
                nobodys,
                stands::card(waiting),
                running(
                    card(
                        61,
                        CardColumn::InProgress,
                        "Export endpoint GET /orders.csv",
                    ),
                    152,
                    RunStatus::Running,
                ),
                card(58, CardColumn::Done, "Paginate GET /orders"),
            ],
        }
    }

    #[test]
    fn the_keys_follow_a_card_wherever_it_goes() {
        let mut b = Board::default();
        b.loaded(board());
        b.pick(65);
        b.step_column(1);
        assert_eq!(
            (b.column, b.selected),
            (READY, Some(63)),
            "the one card there, however low you were"
        );
        b.step_column(1);
        assert_eq!((b.column, b.selected), (IN_PROGRESS, Some(61)));
        b.step_column(1);
        assert_eq!((b.column, b.selected), (DONE, Some(58)), "past the empty");
        b.step_column(1);
        assert_eq!(b.selected, Some(58), "no further");

        // #63 moved to In progress elsewhere: the keys go with it.
        b.pick(63);
        let mut moved = board();
        moved.cards[2].column = CardColumn::InProgress;
        b.loaded(moved);
        assert_eq!(b.column, IN_PROGRESS);
        assert_eq!(b.current().map(|c| c.number), Some(63));
        assert_eq!(b.waiting_on(61), [63]);
    }

    /// It opens where the work is; after that the keys stay where you put
    /// them, or go to the nearest card if theirs is gone.
    #[test]
    fn a_board_opens_where_the_work_is() {
        let mut b = Board::default();
        b.loaded(board());
        assert_eq!((b.column, b.selected), (IN_PROGRESS, Some(61)));
        b.pick(64);
        b.loaded(board());
        assert_eq!((b.column, b.selected), (0, Some(64)), "loaded again");
        let mut less = board();
        less.cards.retain(|c| c.column != CardColumn::Backlog);
        b.loaded(less.clone());
        assert_eq!((b.column, b.selected), (READY, Some(63)), "the nearest");
        less.project = "web".into();
        less.cards.retain(|c| c.number != 61);
        b.loaded(less.clone());
        assert_eq!(b.selected, Some(63), "another board: next up");

        less.cards.clear();
        b.loaded(less);
        assert_eq!((b.column, b.selected), (0, None));
    }

    #[test]
    fn what_came_of_a_change_is_said_and_why_it_was_refused() {
        let mut b = Board::default();
        b.loaded(board());
        b.awaiting = true;
        b.changed(Err("there's no card #61\u{1b}[2J".into()));
        assert_eq!(
            b.notice,
            Some(Notice::refusal("there's no card #61".into()))
        );
        assert!(!b.awaiting);

        let started = running(
            card(63, CardColumn::InProgress, "Docs"),
            153,
            RunStatus::Queued,
        );
        b.changed(Ok(Box::new(started.clone())));
        assert_eq!((b.column, b.selected), (IN_PROGRESS, Some(63)));
        assert_eq!(
            b.notice.as_ref().map(|n| n.text.as_str()),
            Some("#63 · in progress · ● run #153 queued")
        );
        b.open = Some(63);
        b.changed(Ok(Box::new(started)));
        assert_eq!(b.notice, None, "its page says it");
    }

    #[test]
    fn the_board_reloads_on_card_run_ask_and_workflow_events_once_visited() {
        let event = |kind: &str| EventRecord {
            seq: 1,
            factory: "acme".into(),
            ts_ms: 0,
            kind: kind.into(),
            subject: "card:61".into(),
            data: serde_json::Value::Null,
        };
        let mut b = Board::default();
        assert_eq!(b.heard(&event("card.moved")), [], "never visited");
        let load = || BoardCall::Load(ALL.into());
        let first = [load(), BoardCall::Boards, BoardCall::Workflows];
        assert_eq!(b.visit(), first);
        b.open = Some(61);
        let both = [load(), BoardCall::Boards, BoardCall::Open(61)];
        assert_eq!(b.heard(&event("card.changed")), both);
        assert_eq!(b.heard(&event("run.completed")), both, "a card's run ended");
        assert_eq!(b.heard(&event("run.running")), both, "queued no more");
        assert_eq!(
            b.heard(&event("workflow.paused")),
            both,
            "a card's work held"
        );
        assert_eq!(b.heard(&event("workflow.completed")), both);
        for asked in ["approval.superseded", "approval.requested"] {
            assert_eq!(b.heard(&event(asked)), both, "its work may come in now");
        }
        assert_eq!(
            b.heard(&event("project.changed")),
            both,
            "its columns, or another project's board"
        );
        assert_eq!(b.heard(&event("run.queued")), []);
        assert_eq!(b.heard(&event("message.posted")), []);
        assert_eq!(b.heard(&event("routine.switched")), both);
        assert_eq!(b.heard(&event("routine.fired")), []);
        let again = [both.as_slice(), &[BoardCall::Workflows]].concat();
        assert_eq!(b.heard(&event("factory.loaded")), again, "its columns");
        assert_eq!(b.visit(), again, "and when forged comes back");
    }
}
