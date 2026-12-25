//! The Board screen's state (spec §10.1, §17.2, mockup `Board`): the cards
//! by column, the card the keys are on, the card open with its comments and
//! activity, and what you are writing. No terminal, no socket: the keys
//! change it and ask for calls, forged's answers come back as [`BoardMsg`].
//!
//! The selection is a card, not a place: when a card moves (a bot moved it,
//! or Ready started it and forged moved it on) the keys go with it.

mod shown;
mod workflows;

#[cfg(test)]
pub(crate) use shown::tests as shown_tests;
pub use workflows::{Hold, words as workflow_words};

use crate::tui::app::{Focus, Screen};
use forge::text::{clean, one_line};
use forge_proto::{
    BoardColumn, BoardInfo, BoardSummary, CardColumn, CardDetail, CardEditParams, CardInfo,
    EventRecord, PlannedRun, PostPreview, WorkflowInfo, WorkflowStatus,
};

/// A comment made, which is a message on its card: which card, the runs it
/// started, by bot, and the mentions that asked nobody.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commented {
    pub number: u64,
    pub started: Vec<(String, u64)>,
    pub unknown: Vec<String>,
}

/// What a comment would start (spec §6.2), to confirm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub runs: Vec<PlannedRun>,
    /// Mentions that would ask nobody.
    pub unknown: Vec<String>,
}

/// A call to forged for the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardCall {
    /// A project's board; without one, the default project's.
    Load(Option<String>),
    /// The factory's boards, to step through.
    Boards,
    /// Load a card with its activity; what's written on it loads as a
    /// chat's messages do.
    Open(u64),
    /// A change to a card's fields; the runtime names the factory.
    Edit(CardEditParams),
    /// Which runs a comment would start, to confirm them.
    CommentPreview {
        number: u64,
        text: String,
    },
    Comment {
        number: u64,
        text: String,
    },
    /// Pause a card's workflow run, or let one you paused go on.
    Hold {
        run: u64,
        hold: Hold,
    },
    /// The factory's workflows, for `/workflow` to offer.
    Workflows,
}

/// forged's answers to the board's calls.
#[derive(Debug, Clone)]
pub enum BoardMsg {
    Loaded(BoardInfo),
    /// The factory's boards.
    Boards(Vec<BoardSummary>),
    Opened(Box<CardDetail>),
    /// A change was made, and the card is now as given; or why not.
    Changed(Result<Box<CardInfo>, String>),
    Commented(Result<Commented, String>),
    /// What a comment would start, for the comment `text` on `number`.
    Previewed {
        number: u64,
        text: String,
        preview: PostPreview,
    },
    /// What became of a workflow run `space` paused or let go on, or why
    /// not.
    Held(Result<(u64, WorkflowStatus), String>),
    /// The factory's workflows.
    Workflows(Vec<WorkflowInfo>),
    /// The board or a card couldn't be loaded.
    Failed(String),
}

/// The comment you're writing on a card, under the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub number: u64,
    pub text: String,
    /// What it would start, once forged said: `⏎` then comments and starts
    /// them, `esc` goes back to writing.
    pub confirm: Option<Confirm>,
}

/// What was sent to forged and waits for its answer: one thing at a time,
/// so no answer is taken for another's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Awaiting {
    /// The comment you're writing, which stays open until then, so a
    /// refusal loses nothing you wrote.
    Prompt,
    /// `space` or `/workflow`.
    Change,
}

/// The last thing a change said, shown on the board's title line.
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

#[derive(Debug, Default)]
pub struct Board {
    /// The board as last loaded; `None` until it is.
    pub info: Option<BoardInfo>,
    /// The project whose board you stepped to; else it's the default's.
    pub picked: Option<String>,
    /// The factory's boards, as loaded with the board.
    pub boards: Vec<BoardSummary>,
    /// The column the keys are on, an index into [`Board::columns`].
    pub column: usize,
    /// The card the keys are on.
    pub selected: Option<u64>,
    /// The card open with its comments and activity (⏎), and what's
    /// loaded of it.
    pub open: Option<u64>,
    pub detail: Option<CardDetail>,
    /// The chat or Waiting, where the open card was opened from there, and
    /// the focus you had: `esc` goes back to it.
    pub back_to: Option<(Screen, Focus)>,
    /// Lines scrolled down in the open card.
    pub scroll: usize,
    pub prompt: Option<Prompt>,
    /// A change sent to forged whose answer hasn't come.
    pub awaiting: Option<Awaiting>,
    pub notice: Option<Notice>,
    /// The board was asked for (on connecting, since the chat names
    /// cards, and on every visit): from then on it's kept current.
    pub visited: bool,
    /// The factory's workflows, as loaded with the board.
    pub workflows: Vec<WorkflowInfo>,
}

impl Prompt {
    /// An empty one, on card `number`.
    pub fn on(number: u64) -> Self {
        Self {
            number,
            text: String::new(),
            confirm: None,
        }
    }

    /// Whether you've written something in it.
    pub fn is_written_in(&self) -> bool {
        !self.text.trim().is_empty()
    }

    /// Text pasted into it, on one line. An edit asks again what the
    /// comment would start.
    pub fn paste(&mut self, line: &str) {
        self.text.push_str(line);
        self.confirm = None;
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

    fn reload(&self) -> Vec<BoardCall> {
        let mut calls = vec![BoardCall::Load(self.picked.clone()), BoardCall::Boards];
        calls.extend(self.open.map(BoardCall::Open));
        calls
    }

    /// An event, if it changes what the board shows: a card's, a run's,
    /// which may be a card's run, or a workflow run's, which may be a
    /// card's work. A new version of the factory may change its workflows
    /// and its boards' columns, and a routine switched on or off what
    /// a card that comes into one starts.
    pub fn heard(&mut self, e: &EventRecord) -> Vec<BoardCall> {
        if !self.visited {
            return Vec::new();
        }
        if e.kind == "factory.loaded" {
            let mut calls = self.reload();
            calls.push(BoardCall::Workflows);
            return calls;
        }
        let gone =
            e.kind == "project.unlinked" && e.data["project"].as_str() == self.picked.as_deref();
        if gone || e.kind == "project.default_set" {
            self.follow_default();
        }
        let shown = ["card.", "run.", "workflow.", "project.", "routine."];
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

    /// An answer from forged; what to load because of it.
    pub fn take(&mut self, msg: BoardMsg) -> Vec<BoardCall> {
        match msg {
            BoardMsg::Loaded(info) if self.wants(&info) => self.loaded(info),
            BoardMsg::Loaded(_) => {}
            BoardMsg::Boards(boards) => self.boards = boards,
            BoardMsg::Opened(detail) => self.opened(*detail),
            BoardMsg::Changed(reply) => self.changed(reply),
            BoardMsg::Commented(reply) => self.commented(reply),
            BoardMsg::Previewed {
                number,
                text,
                preview,
            } => return self.previewed(number, text, preview),
            BoardMsg::Held(reply) => self.held(reply),
            BoardMsg::Workflows(list) => self.workflows = list,
            BoardMsg::Failed(why) => {
                self.notice = Some(Notice::refusal(clean(&why)));
            }
        }
        Vec::new()
    }

    /// Its columns, left to right; none until it's loaded.
    pub fn columns(&self) -> &[BoardColumn] {
        self.info.as_ref().map_or(&[], |b| &b.columns)
    }

    /// The cards of the column at `at`, in their order.
    pub fn cards_in(&self, at: usize) -> Vec<&CardInfo> {
        let Some(column) = self.columns().get(at) else {
            return Vec::new();
        };
        self.info
            .iter()
            .flat_map(|b| &b.cards)
            .filter(|c| c.column_id() == column.column.id)
            .collect()
    }

    /// Where the column `card` is in stands, left to right.
    fn column_of(&self, card: &CardInfo) -> Option<usize> {
        let id = card.column_id();
        self.columns().iter().position(|c| c.column.id == id)
    }

    /// What the board calls the column that starts a card's work.
    pub fn ready(&self) -> String {
        let ready = |c: &&BoardColumn| c.column.acts_as == CardColumn::Ready;
        let ready = self.columns().iter().find(ready);
        ready.map_or_else(|| "Ready".into(), |c| one_line(&c.column.name))
    }

    pub fn card(&self, number: u64) -> Option<&CardInfo> {
        self.info
            .iter()
            .flat_map(|b| &b.cards)
            .find(|c| c.number == number)
    }

    /// Card `number` as the board saw it, whose version a change to it
    /// names; else why there's none.
    pub fn seen(&self, number: u64) -> Result<&CardInfo, String> {
        self.card(number)
            .ok_or_else(|| format!("there's no card #{number} on the board"))
    }

    /// The card the keys act on: the open one, else the selected one if
    /// it's in the current column, else that column's first.
    pub fn current(&self) -> Option<&CardInfo> {
        if let Some(open) = self.open {
            return self.card(open);
        }
        let here = self.cards_in(self.column);
        self.selected
            .and_then(|n| here.iter().find(|c| c.number == n).copied())
            .or_else(|| here.first().copied())
    }

    /// The board as loaded: the keys stay on the same card wherever it went.
    /// On a board that wasn't shown before they start where its first card
    /// is, so its summary isn't of an empty column.
    pub fn loaded(&mut self, info: BoardInfo) {
        let same = |shown: &BoardInfo| shown.project == info.project;
        let new = !self.info.as_ref().is_some_and(same);
        self.info = Some(info);
        if new && self.selected.is_none() && self.cards_in(self.column).is_empty() {
            let holds = |&at: &usize| !self.cards_in(at).is_empty();
            self.column = (0..self.columns().len()).find(holds).unwrap_or(self.column);
        }
        let selected = self.selected.and_then(|n| self.card(n));
        if let Some(column) = selected.and_then(|c| self.column_of(c)) {
            self.column = column;
        } else {
            self.column = self.column.min(self.columns().len().saturating_sub(1));
            self.selected = self.current().map(|c| c.number);
        }
    }

    /// The card you opened, if it's still the open one.
    pub fn opened(&mut self, detail: CardDetail) {
        if self.open == Some(detail.card.number) {
            self.detail = Some(detail);
        }
    }

    /// Move the keys to the next column left (`-1`) or right (`1`), on the
    /// card at the same height there.
    pub fn step_column(&mut self, by: isize) {
        let row = self.row();
        let last = self.columns().len().saturating_sub(1);
        self.column = self.column.saturating_add_signed(by).min(last);
        let here = self.cards_in(self.column);
        self.selected = here
            .get(row.min(here.len().saturating_sub(1)))
            .map(|c| c.number);
    }

    /// Take the keys to card `number`, if it's on the board.
    pub fn pick(&mut self, number: u64) {
        if let Some(column) = self.card(number).and_then(|c| self.column_of(c)) {
            self.column = column;
            self.selected = Some(number);
        }
    }

    /// Move `by` cards in the column at `to`, where the pointer is: the
    /// first turn of the wheel there only takes the keys to it.
    pub fn step_in(&mut self, to: usize, by: isize) {
        if self.column == to {
            self.step_card(by);
        } else {
            self.step_column(to.cast_signed() - self.column.cast_signed());
        }
    }

    /// Move the keys up (`-1`) or down (`1`) the column.
    pub fn step_card(&mut self, by: isize) {
        let here = self.cards_in(self.column);
        let row = self
            .row()
            .saturating_add_signed(by)
            .min(here.len().saturating_sub(1));
        self.selected = here.get(row).map(|c| c.number);
    }

    /// Where the selected card is in its column.
    pub fn row(&self) -> usize {
        let here = self.cards_in(self.column);
        self.current()
            .and_then(|c| here.iter().position(|h| h.number == c.number))
            .unwrap_or(0)
    }

    /// forged's answer to a change: the keys follow the card, and what came
    /// of it is said.
    pub fn changed(&mut self, reply: Result<Box<CardInfo>, String>) {
        self.awaiting = None;
        match reply {
            Ok(card) => {
                self.selected = Some(card.number);
                self.column = self.column_of(&card).unwrap_or(self.column);
                self.notice = Some(Notice::news(said(&card)));
                // Shown at once; the events that follow load the rest.
                let mut cards = self.info.iter_mut().flat_map(|b| &mut b.cards);
                if let Some(shown) = cards.find(|c| c.number == card.number) {
                    *shown = *card;
                }
            }
            Err(why) => {
                self.notice = Some(Notice::refusal(clean(&why)));
            }
        }
    }

    /// forged said what the comment you're writing would start: one that
    /// starts a bot, or has an `@` in it, waits for you to confirm, since
    /// nothing else here says that a comment may; else it's sent.
    pub fn previewed(&mut self, number: u64, text: String, preview: PostPreview) -> Vec<BoardCall> {
        // One you changed meanwhile is yours to send again.
        let asked = |prompt: &&mut Prompt| prompt.number == number && prompt.text.trim() == text;
        let Some(prompt) = self.prompt.as_mut().filter(asked) else {
            self.awaiting = None;
            return Vec::new();
        };
        if !preview.mentioned && preview.runs.is_empty() {
            return vec![BoardCall::Comment { number, text }];
        }
        self.awaiting = None;
        prompt.confirm = Some(Confirm {
            runs: preview.runs,
            unknown: preview.unknown_mentions,
        });
        Vec::new()
    }

    pub fn commented(&mut self, reply: Result<Commented, String>) {
        let awaited = self.awaiting.take();
        match reply {
            Ok(done) => {
                if awaited == Some(Awaiting::Prompt) {
                    self.prompt = None;
                }
                let mut said = vec![format!("commented on #{}", done.number)];
                for (bot, run) in &done.started {
                    said.push(format!("started {} as run #{run}", clean(bot)));
                }
                if !done.unknown.is_empty() {
                    let names: Vec<String> = done
                        .unknown
                        .iter()
                        .map(|m| format!("@{}", clean(m)))
                        .collect();
                    said.push(format!("asked nobody for {}", names.join(", ")));
                }
                self.notice = Some(Notice::news(said.join(" · ")));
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

    /// The run a card's `o` opens.
    pub fn run_of(&self) -> Option<u64> {
        self.current()
            .and_then(|c| c.run.as_ref())
            .map(|r| r.number)
    }

    /// The selected card's run, if it isn't over: what ^c stops.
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
    use forge_proto::{Actor, CardPriority, CardRun, RunStatus};

    /// Where the five stand on a board that doesn't name its own.
    const READY: usize = 1;
    const IN_PROGRESS: usize = 2;
    const REVIEW: usize = 3;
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
            project: Some("shop".into()),
            column,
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
        }
    }

    pub fn running(mut card: CardInfo, run: u64, status: RunStatus) -> CardInfo {
        card.run = Some(CardRun {
            number: run,
            bot: "developer".into(),
            status,
            wait_reason: None,
        });
        card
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

    /// The columns of a board that doesn't name its own.
    pub fn five() -> Vec<BoardColumn> {
        CardColumn::ALL.iter().map(|c| (*c).into()).collect()
    }

    /// A board like the canvas's: two in backlog, one waiting in ready,
    /// one at work, one done.
    pub fn board() -> BoardInfo {
        let mut waiting = card(63, CardColumn::Ready, "Document the CSV columns");
        waiting.blocked_by = vec![61];
        waiting.waits_for = vec![61];
        let mut yours = card(64, CardColumn::Backlog, "Rotate JWT signing keys");
        yours.assignee = Some(Actor::You);
        let mut nobodys = card(65, CardColumn::Backlog, "Audit session cookies");
        nobodys.assignee = None;
        BoardInfo {
            project: Some("shop".into()),
            columns: five(),
            cards: vec![
                yours,
                nobodys,
                waiting,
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
        assert_eq!((b.column, b.selected), (0, Some(64)));
        b.step_card(1);
        assert_eq!(b.selected, Some(65));
        b.step_column(1);
        assert_eq!(
            (b.column, b.selected),
            (READY, Some(63)),
            "the one card there, however low you were"
        );
        b.step_column(1);
        b.step_column(1);
        assert_eq!((b.column, b.selected), (REVIEW, None));
        b.step_column(5);
        assert_eq!(b.column, DONE);
        b.step_column(-9);
        assert_eq!(b.column, 0);

        // #63 moved to In progress elsewhere: the keys go with it.
        b.selected = Some(63);
        let mut moved = board();
        moved.cards[2].column = CardColumn::InProgress;
        b.loaded(moved);
        assert_eq!(b.column, IN_PROGRESS);
        assert_eq!(b.current().map(|c| c.number), Some(63));
        assert_eq!(b.waiting_on(61), [63]);
    }

    /// A board opens where its first card is, so what's said under the
    /// columns is about a card; after that the keys stay where you put them.
    #[test]
    fn a_board_opens_on_the_first_column_with_a_card() {
        let mut b = Board::default();
        let mut only = board();
        only.cards.retain(|c| c.number == 61);
        b.loaded(only.clone());
        assert_eq!((b.column, b.selected), (IN_PROGRESS, Some(61)));
        b.step_column(-1);
        b.loaded(only.clone());
        assert_eq!((b.column, b.selected), (READY, None), "loaded again");
        only.project = Some("web".into());
        b.loaded(only.clone());
        assert_eq!(b.selected, Some(61), "another board");

        only.cards.clear();
        let mut empty = Board::default();
        empty.loaded(only);
        assert_eq!((empty.column, empty.selected), (0, None));
    }

    #[test]
    fn a_refused_change_keeps_what_you_wrote_and_says_why() {
        let mut b = Board::default();
        b.loaded(board());
        b.prompt = Some(Prompt {
            text: "Needs a header row.".into(),
            ..Prompt::on(61)
        });
        b.awaiting = Some(Awaiting::Prompt);
        b.commented(Err("there's no card #61\u{1b}[2J".into()));
        assert!(b.prompt.is_some(), "kept");
        assert_eq!(
            b.notice,
            Some(Notice {
                text: "there's no card #61".into(),
                refused: true
            })
        );
        b.awaiting = Some(Awaiting::Prompt);
        b.commented(Ok(Commented {
            number: 61,
            started: Vec::new(),
            unknown: Vec::new(),
        }));
        assert_eq!(b.prompt, None);

        let started = running(
            card(63, CardColumn::InProgress, "Docs"),
            153,
            RunStatus::Queued,
        );
        b.changed(Ok(Box::new(started)));
        assert_eq!((b.column, b.selected), (IN_PROGRESS, Some(63)));
        assert_eq!(
            b.notice.as_ref().map(|n| n.text.as_str()),
            Some("#63 · in progress · ● run #153 queued")
        );
    }

    #[test]
    fn the_board_reloads_on_card_run_and_workflow_events_once_visited() {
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
        let load = || BoardCall::Load(None);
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
        assert_eq!(
            b.heard(&event("project.default_set")),
            both,
            "another project's board"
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
