//! The Board screen's state (spec §10.1, §17.2, mockup `Board`): the cards
//! by column, the card the keys are on, the card open with its comments and
//! activity, and what you are writing. No terminal, no socket: the keys
//! change it and ask for calls, forged's answers come back as [`BoardMsg`].
//!
//! The selection is a card, not a place: when a card moves (you moved it,
//! or Ready started it and forged moved it on) the keys go with it.

mod commands;
mod form;
mod workflows;

pub use commands::{STARTS, assign_words, assigning, has_it, move_words};
pub use form::{Field, Form};
pub use workflows::{Hold, words as workflow_words};

use forge::text::clean;
use forge_proto::{
    Actor, BoardInfo, CardColumn, CardDetail, CardEditParams, CardInfo, EventRecord, PlannedRun,
    PostPreview, Set, WorkflowInfo, WorkflowStatus,
};

/// A comment made: on which card, the runs its `@bot`s started, by bot,
/// and the mentions that asked nobody.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commented {
    pub number: u64,
    pub started: Vec<(String, u64)>,
    pub unknown: Vec<String>,
}

/// What a comment's `@bot`s would start (spec §6.2), to confirm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub runs: Vec<PlannedRun>,
    /// Mentions that would ask nobody.
    pub unknown: Vec<String>,
}

/// The columns, left to right.
pub const COLUMNS: &[CardColumn] = CardColumn::ALL;

/// A call to forged for the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardCall {
    Load,
    /// Load a card with its comments and activity.
    Open(u64),
    Create {
        column: CardColumn,
        title: String,
    },
    /// A change to a card's fields; the runtime names the factory.
    Edit(CardEditParams),
    Move {
        number: u64,
        version: u64,
        column: CardColumn,
    },
    /// Which runs a comment's `@bot`s would start, to confirm them.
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

/// What you are writing on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prompt {
    /// A new card's title; it's made in `column`.
    New {
        column: CardColumn,
        title: String,
    },
    Comment {
        number: u64,
        text: String,
        /// What its `@bot`s would start, once forged said: `⏎` then
        /// comments and starts them, `esc` goes back to writing.
        confirm: Option<Confirm>,
    },
    Edit(Box<Form>),
    /// Who a card is for: one of `choices`, the one at `at` highlighted.
    Assign {
        number: u64,
        version: u64,
        choices: Vec<Choice>,
        at: usize,
    },
}

impl Prompt {
    /// Whether you've written something in it, or may have.
    pub fn is_written_in(&self) -> bool {
        match self {
            Self::New { title: text, .. } | Self::Comment { text, .. } => !text.trim().is_empty(),
            Self::Edit(_) => true,
            Self::Assign { .. } => false,
        }
    }
}

/// Who a card can be assigned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Bot(String),
    You,
    Nobody,
}

impl Choice {
    pub fn name(&self) -> &str {
        match self {
            Self::Bot(id) => id,
            Self::You => "you",
            Self::Nobody => "nobody",
        }
    }
}

/// What was sent to forged and waits for its answer. A prompt stays open
/// until then, so a refusal loses nothing you wrote; after a move, the
/// keys that change a card wait, so none acts on a card about to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Awaiting {
    Prompt,
    Move,
    /// A change a slash command sent from the chat: the chat says the answer
    /// too.
    Chat,
}

/// The last thing a change said, shown on the board's title line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    /// It's a refusal, not news.
    pub refused: bool,
}

#[derive(Debug, Default)]
pub struct Board {
    /// The board as last loaded; `None` until it is.
    pub info: Option<BoardInfo>,
    /// The column the keys are on, an index into [`COLUMNS`].
    pub column: usize,
    /// The card the keys are on.
    pub selected: Option<u64>,
    /// The card open with its comments and activity (⏎), and what's
    /// loaded of it.
    pub open: Option<u64>,
    pub detail: Option<CardDetail>,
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
    /// Text pasted into the prompt, on one line; false where the prompt
    /// takes no text (picking who a card is for).
    pub fn paste(&mut self, line: &str) -> bool {
        match self {
            Self::New { title, .. } => title.push_str(line),
            // An edit asks again what the comment would start.
            Self::Comment { text, confirm, .. } => {
                text.push_str(line);
                *confirm = None;
            }
            Self::Edit(form) => line.chars().for_each(|c| form.push(c)),
            Self::Assign { .. } => return false,
        }
        true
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
        let mut calls = vec![BoardCall::Load];
        calls.extend(self.open.map(BoardCall::Open));
        calls
    }

    /// An event, if it changes what the board shows: a card's, a run's,
    /// which may be a card's run, or a workflow run's, which may be a
    /// card's work. A new version of the factory may change its workflows.
    pub fn heard(&self, e: &EventRecord) -> Vec<BoardCall> {
        if !self.visited {
            return Vec::new();
        }
        if e.kind == "factory.loaded" {
            return vec![BoardCall::Workflows];
        }
        // The board is the default project's, which `project.` may change.
        let shown = ["card.", "run.", "workflow.", "project."];
        if !shown.iter().any(|k| e.kind.starts_with(k)) {
            return Vec::new();
        }
        if e.kind == "run.queued" {
            // A card's run is queued with `card.started`; the board reloads on that.
            return Vec::new();
        }
        self.reload()
    }

    /// An answer from forged; what to load because of it.
    pub fn take(&mut self, msg: BoardMsg) -> Vec<BoardCall> {
        match msg {
            BoardMsg::Loaded(info) => self.loaded(info),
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
                self.notice = Some(Notice {
                    text: clean(&why),
                    refused: true,
                });
            }
        }
        Vec::new()
    }

    /// The cards of a column, in their order.
    pub fn cards_in(&self, column: CardColumn) -> Vec<&CardInfo> {
        self.info
            .iter()
            .flat_map(|b| &b.cards)
            .filter(|c| c.column == column)
            .collect()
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

    /// The column the keys are on.
    pub fn current_column(&self) -> CardColumn {
        COLUMNS[self.column.min(COLUMNS.len() - 1)]
    }

    /// The card the keys act on: the open one, else the selected one if
    /// it's in the current column, else that column's first.
    pub fn current(&self) -> Option<&CardInfo> {
        if let Some(open) = self.open {
            return self.card(open);
        }
        let here = self.cards_in(self.current_column());
        self.selected
            .and_then(|n| here.iter().find(|c| c.number == n).copied())
            .or_else(|| here.first().copied())
    }

    /// The board as loaded: the keys stay on the same card wherever it went.
    pub fn loaded(&mut self, info: BoardInfo) {
        self.info = Some(info);
        if let Some(column) = self.selected.and_then(|n| self.card(n)).map(|c| c.column) {
            self.column = index(column);
        } else {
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
        let last = COLUMNS.len() - 1;
        self.column = self.column.saturating_add_signed(by).min(last);
        let here = self.cards_in(self.current_column());
        self.selected = here
            .get(row.min(here.len().saturating_sub(1)))
            .map(|c| c.number);
    }

    /// Take the keys to card `number`, if it's on the board.
    pub fn pick(&mut self, number: u64) {
        if let Some(column) = self.card(number).map(|c| c.column) {
            self.column = index(column);
            self.selected = Some(number);
        }
    }

    /// Move `by` cards in `column`, where the pointer is: the first turn of
    /// the wheel there only takes the keys to it.
    pub fn step_in(&mut self, column: CardColumn, by: isize) {
        let (at, to) = (index(self.current_column()), index(column));
        if at == to {
            self.step_card(by);
        } else {
            self.step_column(to.cast_signed() - at.cast_signed());
        }
    }

    /// Move the keys up (`-1`) or down (`1`) the column.
    pub fn step_card(&mut self, by: isize) {
        let here = self.cards_in(self.current_column());
        let row = self
            .row()
            .saturating_add_signed(by)
            .min(here.len().saturating_sub(1));
        self.selected = here.get(row).map(|c| c.number);
    }

    /// Where the selected card is in its column.
    pub fn row(&self) -> usize {
        let here = self.cards_in(self.current_column());
        self.current()
            .and_then(|c| here.iter().position(|h| h.number == c.number))
            .unwrap_or(0)
    }

    /// Who a card can be given to: the bots, you, nobody.
    pub fn choices(bots: &[String]) -> Vec<Choice> {
        bots.iter()
            .cloned()
            .map(Choice::Bot)
            .chain([Choice::You, Choice::Nobody])
            .collect()
    }

    /// The change that gives a card to `choice`.
    pub fn assign(number: u64, version: u64, choice: &Choice) -> CardEditParams {
        let assignee = match choice {
            Choice::Bot(id) => Set::To(Actor::Bot(id.clone())),
            Choice::You => Set::To(Actor::You),
            Choice::Nobody => Set::Clear,
        };
        CardEditParams {
            assignee: Some(assignee),
            ..form::unchanged(number, version)
        }
    }

    /// forged's answer to a change: the keys follow the card, and what came
    /// of it is said; a refusal leaves your prompt open to try again.
    pub fn changed(&mut self, reply: Result<Box<CardInfo>, String>) {
        let awaited = self.awaiting.take();
        match reply {
            Ok(card) => {
                if awaited == Some(Awaiting::Prompt) {
                    self.prompt = None;
                }
                self.selected = Some(card.number);
                self.column = index(card.column);
                self.notice = Some(Notice {
                    text: said(&card),
                    refused: false,
                });
                // Shown at once; the events that follow load the rest.
                if let Some(info) = &mut self.info {
                    match info.cards.iter_mut().find(|c| c.number == card.number) {
                        Some(shown) => *shown = *card,
                        None => info.cards.push(*card),
                    }
                }
            }
            Err(why) => {
                // A refused move leaves the card where it was; the keys go back to it.
                if let Some(column) = self.selected.and_then(|n| self.card(n)).map(|c| c.column) {
                    self.column = index(column);
                }
                self.notice = Some(Notice {
                    text: clean(&why),
                    refused: true,
                });
            }
        }
    }

    /// forged said what the comment you're writing would start: with an
    /// `@` in it, it waits for you to confirm; else it's sent.
    pub fn previewed(&mut self, number: u64, text: String, preview: PostPreview) -> Vec<BoardCall> {
        let Some(Prompt::Comment {
            number: writing,
            text: written,
            confirm,
        }) = &mut self.prompt
        else {
            self.awaiting = None;
            return Vec::new();
        };
        if *writing != number || written.trim() != text {
            // You changed it meanwhile: it's yours to send again.
            self.awaiting = None;
            return Vec::new();
        }
        if !preview.mentioned {
            return vec![BoardCall::Comment { number, text }];
        }
        self.awaiting = None;
        *confirm = Some(Confirm {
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
                self.notice = Some(Notice {
                    text: said.join(" · "),
                    refused: false,
                });
            }
            Err(why) => {
                self.notice = Some(Notice {
                    text: clean(&why),
                    refused: true,
                });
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

/// Where a column is, left to right.
pub fn index(column: CardColumn) -> usize {
    COLUMNS.iter().position(|c| *c == column).unwrap_or(0)
}

/// What a change came to, in words: `#61 in progress · ● run #152`.
fn said(card: &CardInfo) -> String {
    let mut text = format!("#{} · {}", card.number, forge::cards::column(card.column));
    if let Some(state) = forge::cards::state(card) {
        text.push_str(" · ");
        text.push_str(&state.words());
    }
    text
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use forge_proto::{CardPriority, CardRun, RunStatus};

    pub fn card(number: u64, column: CardColumn, title: &str) -> CardInfo {
        CardInfo {
            number,
            project: Some("shop".into()),
            column,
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
            (b.current_column(), b.selected),
            (CardColumn::Ready, Some(63)),
            "the one card there, however low you were"
        );
        b.step_column(1);
        b.step_column(1);
        assert_eq!((b.current_column(), b.selected), (CardColumn::Review, None));
        b.step_column(5);
        assert_eq!(b.current_column(), CardColumn::Done);
        b.step_column(-9);
        assert_eq!(b.column, 0);

        // #63 moved to In progress elsewhere: the keys go with it.
        b.selected = Some(63);
        let mut moved = board();
        moved.cards[2].column = CardColumn::InProgress;
        b.loaded(moved);
        assert_eq!(b.current_column(), CardColumn::InProgress);
        assert_eq!(b.current().map(|c| c.number), Some(63));
        assert_eq!(b.waiting_on(61), [63]);
    }

    #[test]
    fn a_refused_change_keeps_what_you_wrote_and_says_why() {
        let mut b = Board::default();
        b.loaded(board());
        b.prompt = Some(Prompt::Comment {
            number: 61,
            text: "Needs a header row.".into(),
            confirm: None,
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
        assert_eq!(
            (b.current_column(), b.selected),
            (CardColumn::InProgress, Some(63))
        );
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
        assert_eq!(b.visit(), [BoardCall::Load, BoardCall::Workflows]);
        b.open = Some(61);
        let both = [BoardCall::Load, BoardCall::Open(61)];
        assert_eq!(b.heard(&event("card.commented")), both);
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
        assert_eq!(b.heard(&event("factory.loaded")), [BoardCall::Workflows]);
        let again = [BoardCall::Load, BoardCall::Open(61), BoardCall::Workflows];
        assert_eq!(b.visit(), again, "and when forged comes back");
    }

    #[test]
    fn assigning_names_a_bot_you_or_nobody() {
        let choices = Board::choices(&["developer".into()]);
        let names: Vec<&str> = choices.iter().map(Choice::name).collect();
        assert_eq!(names, ["developer", "you", "nobody"]);
        let edit = Board::assign(61, 3, &choices[0]);
        assert_eq!(
            (edit.number, edit.version, edit.assignee),
            (61, 3, Some(Set::To(Actor::Bot("developer".into()))))
        );
        assert_eq!(
            Board::assign(61, 3, &Choice::Nobody).assignee,
            Some(Set::Clear)
        );
        assert_eq!(edit.title, None, "nothing else changes");
    }

    #[test]
    fn a_paste_is_a_prompts_text_and_never_picks_who_a_card_is_for() {
        let mut new = Prompt::New {
            column: CardColumn::Ready,
            title: "Export ".into(),
        };
        assert!(new.paste("CSV"));
        assert!(matches!(new, Prompt::New { title, .. } if title == "Export CSV"));
        let mut assign = Prompt::Assign {
            number: 1,
            version: 1,
            choices: Vec::new(),
            at: 0,
        };
        assert!(!assign.paste("1"));
    }
}
