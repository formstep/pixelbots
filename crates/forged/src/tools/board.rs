//! The board tools (spec §8.1, §10.1): a bot makes a card, moves or edits
//! one, or writes on it (its comment), as itself, on its run's board: its
//! project's.
//!
//! A bot's card is made in Backlog with nobody assigned, so it starts
//! nothing. Work starts one way (§9.3, ADR 15): with its own `ready_card`
//! rule, a bot whose run is your own request makes a card in Ready for a
//! bot, moves one there, or puts one in Done, and what that starts does as
//! if you had moved it, in that run's chain. Its comment
//! is trusted as a bot's, never as yours, and so is what it writes on a card
//! (§16.1). What it writes fits the limits yours does (`forge_core::board`)
//! and is cleared of secrets first, as its ask showed it (§16.2).
//! Its rule (`[permissions.board]`) is decided by the run's gate; this
//! module checks a call against the board and writes it. Moving and editing
//! are in [`changes`], and other projects' boards in [`elsewhere`].

pub mod changes;
pub mod elsewhere;
mod yours;

pub use yours::{AskedYou, requester, your_request};

use crate::board::Starter;
use crate::requests;
use changes::{Against, EditArgs, MoveArgs};
use elsewhere::Reach;
use forge_core::Slug;
use forge_core::approval::{EditAsk, MoveAsk};
use forge_core::board::columns::Columns;
use forge_core::board::request::Start;
use forge_core::board::{self, BoardAction, Column, Priority, Unfit, Who};
use forge_core::chat::{Asked, Place, Trust, Visibility};
use forge_core::ids::IdGen;
use forge_core::redact::Redactor;
use forge_store::cards::{self, Card, NewCard};
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, messages, projects, runs};
use serde::Deserialize;
use serde_json::{Value, json};
use std::borrow::Cow;

/// `create_card`: a card, as the bot would make it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardArgs {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub priority: Option<Priority>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// `create_ready_card`: a card in Ready for a bot, which starts its work,
/// as the bot would make it for your request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadyArgs {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub priority: Option<Priority>,
    /// The bot it's for, by id.
    pub assignee: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// `comment_on_card`: a message on a card, by its number.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentArgs {
    pub card: u64,
    pub text: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// A call of one of the board tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardCall {
    CreateCard(CardArgs),
    ReadyCard(ReadyArgs),
    Comment(CommentArgs),
    Move(MoveArgs),
    Edit(EditArgs),
    /// A card made on another project's board.
    Elsewhere(elsewhere::NewArgs),
    /// A card taken to another project's board.
    ToProject(elsewhere::ToProjectArgs),
}

impl BoardCall {
    /// Whether it names another project than the run's: only for a run that
    /// carries your words ([`Reach`]).
    pub fn leaves_its_board(&self) -> bool {
        matches!(self, Self::Elsewhere(_) | Self::ToProject(_))
    }

    /// The permission its tool needs. A move into Ready or to Done needs
    /// another ([`Would::action`]).
    pub fn action(&self) -> BoardAction {
        match self {
            Self::CreateCard(_) => BoardAction::CreateCard,
            Self::ReadyCard(_) => BoardAction::ReadyCard,
            Self::Comment(_) => BoardAction::Comment,
            Self::Move(_) | Self::ToProject(_) => BoardAction::MoveCard,
            Self::Edit(_) => BoardAction::EditCard,
            Self::Elsewhere(a) => a.action(),
        }
    }

    /// Whether it may start cards, or name a bot or a column: what it would
    /// do then takes a [`Starter`] to say.
    pub fn needs_starter(&self) -> bool {
        match self {
            Self::CreateCard(_) | Self::Comment(_) => false,
            Self::ReadyCard(_) | Self::Move(_) | Self::ToProject(_) => true,
            Self::Edit(a) => a.assignee.is_some(),
            Self::Elsewhere(a) => a.assignee.is_some(),
        }
    }

    /// Why the bot says it needs it.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::CreateCard(a) => a.reason.as_deref(),
            Self::ReadyCard(a) => a.reason.as_deref(),
            Self::Comment(a) => a.reason.as_deref(),
            Self::Move(a) => a.reason.as_deref(),
            Self::Edit(a) => a.reason.as_deref(),
            Self::Elsewhere(a) => a.reason.as_deref(),
            Self::ToProject(a) => a.reason.as_deref(),
        }
    }

    /// What it acts on, in a few words: the card's title, `#12`, or `#12 to
    /// Review`, the column as the call names it ([`Would::target`] says its
    /// name).
    pub fn target(&self) -> String {
        match self {
            Self::CreateCard(a) => a.title.trim().to_string(),
            Self::ReadyCard(a) => a.title.trim().to_string(),
            Self::Comment(a) => format!("#{}", a.card),
            Self::Move(a) => format!("#{} to {}", a.card, a.named()),
            Self::Edit(a) => format!("#{}", a.card),
            Self::Elsewhere(a) => format!("{} in {}", a.title.trim(), a.project.trim()),
            Self::ToProject(a) => format!("#{} to {}", a.card, a.project.trim()),
        }
    }
}

/// What a call would do, as the store is: what the gate decides, what its
/// ask shows, and all that's written of it. A call that would do anything
/// else by the time it's written isn't written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Would {
    /// Make a card in Backlog, or comment: what it does is in the call.
    Write,
    /// Comment on any card there is, as what carries your words: it asks
    /// nobody, whoever it names.
    Carry,
    /// Make a card in Ready, which starts this, in words.
    Start(String),
    Move(Box<MoveAsk>),
    Edit(Box<EditAsk>),
    /// Change nothing: the card is so already. What the model is told.
    Nothing(String),
    /// Start work this way, but a card it starts can't start: why, for the
    /// model. Told only to a bot that may start work, once its rule and its
    /// run are checked.
    Stuck(Start, String),
}

impl Would {
    /// The rule that decides it: its tool's own, but for a move into Ready
    /// or to Done, which is decided as making a card in Ready is.
    pub fn action(&self, call: &BoardCall) -> BoardAction {
        match self {
            Self::Move(asked) => asked.action(),
            Self::Stuck(..) => BoardAction::ReadyCard,
            Self::Write | Self::Carry | Self::Start(_) | Self::Edit(_) | Self::Nothing(_) => {
                call.action()
            }
        }
    }

    /// What the call acts on, as [`BoardCall::target`], with the column a
    /// move takes the card to called what its board calls it.
    pub fn target(&self, call: &BoardCall) -> String {
        match self {
            Self::Move(asked) if asked.into.is_none() => {
                format!("#{} to {}", asked.card.number, asked.to.name)
            }
            _ => call.target(),
        }
    }

    /// How it starts work or finishes a card, if it does or may: only for
    /// your own request ([`your_request`]).
    pub fn start(&self) -> Option<Start> {
        match self {
            Self::Start(_) => Some(Start::NewCard),
            Self::Move(asked) => changes::start_of(asked),
            Self::Stuck(start, _) => Some(*start),
            Self::Write | Self::Carry | Self::Edit(_) | Self::Nothing(_) => None,
        }
    }
}

/// A board call allowed to go ahead, with who writes it and on which
/// board. It is written in the same transaction as its result, so it's
/// written once, or not at all if Forge stops first (spec §16.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardWrite {
    pub call: BoardCall,
    /// The run's bot: it writes as itself.
    pub by: Slug,
    /// The run: a card it makes after reading untrusted content is marked
    /// so (spec §16.1).
    pub run_id: String,
    /// The run's project, whose board it writes on.
    pub board: String,
    /// Who a comment asks with its mentions: asked only once it's written.
    pub asks: Asked,
    /// What it does, as decided and asked: it's written only if it does
    /// that still.
    pub would: Would,
    /// The ask of this call, if it had one: what you said to it is read
    /// from the store as it's written.
    pub approval: Option<i64>,
}

/// What writing a board call did: what the model is told, whether it did
/// what it was asked, and the runs of the cards it started, to drive once
/// the transaction is in ([`crate::board::drive`]).
#[derive(Debug)]
pub struct Applied {
    pub said: String,
    pub ok: bool,
    pub started: Vec<Run>,
}

impl Applied {
    fn told(said: String, ok: bool) -> Self {
        Self {
            said,
            ok,
            started: Vec::new(),
        }
    }
}

/// What a checked call writes.
enum Write {
    Card {
        title: String,
        description: String,
        labels: Vec<String>,
        priority: Priority,
        /// For whom, in Ready; in Backlog, for nobody, if `None`.
        ready: Option<Slug>,
    },
    Comment {
        card: i64,
        text: String,
    },
}

/// What the model is told about the tool for `action`, on a board with
/// `columns`, and its arguments.
pub fn spec(action: BoardAction, columns: &Columns) -> (Cow<'static, str>, Value) {
    let reason = json!({ "type": "string", "description": "Why, shown to the person if it needs permission" });
    let (description, arguments) = match action {
        BoardAction::MoveCard => {
            let (description, arguments) = changes::move_spec(columns, &reason);
            return (description.into(), arguments);
        }
        BoardAction::ProposeBrief => super::briefs::spec(),
        BoardAction::ProposeGlossaryTerm => super::knowledge::terms::spec(),
        BoardAction::ProposeAdr => super::knowledge::decisions::spec(),
        BoardAction::CreateCard => (
            "Make a card on this run's board, its project's: in Backlog, with nobody assigned, \
             made by you. For work found that should be done later.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "One line, at most 200 characters" },
                    "description": { "type": "string" },
                    "labels": { "type": "array", "items": { "type": "string" } },
                    "priority": { "type": "string", "enum": ["low", "normal", "high", "urgent"] },
                    "reason": reason
                },
                "required": ["title"],
                "additionalProperties": false
            }),
        ),
        BoardAction::ReadyCard => (
            "Make a card in Ready on this run's board, its project's, for a bot, made by you: it \
             starts work at once, the board's workflow for cards or a run of that bot, as if the \
             person had moved it there. Only for work the person asked of you in this \
             conversation; for anything else, create_card.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "One line, at most 200 characters" },
                    "description": { "type": "string" },
                    "labels": { "type": "array", "items": { "type": "string" } },
                    "priority": { "type": "string", "enum": ["low", "normal", "high", "urgent"] },
                    "assignee": { "type": "string", "description": "The id of the bot it's for" },
                    "reason": reason
                },
                "required": ["title", "assignee"],
                "additionalProperties": false
            }),
        ),
        BoardAction::EditCard => changes::edit_spec(&reason),
        BoardAction::Comment => (
            "Write a comment, as you, on a card of this run's board: card 12 is `#12`.",
            json!({
                "type": "object",
                "properties": {
                    "card": { "type": "integer", "minimum": 1, "description": "The card's number" },
                    "text": { "type": "string" },
                    "reason": reason
                },
                "required": ["card", "text"],
                "additionalProperties": false
            }),
        ),
    };
    (description.into(), arguments)
}

/// What a call would do on the board it works `to`, changing nothing: what
/// it says, without secrets, fits, a card it names is on that board, and
/// one it starts can start. The inner error is what the model is told.
pub fn would(
    conn: &Connection,
    call: &BoardCall,
    to: &Against<'_>,
) -> Result<Result<Would, String>, StoreError> {
    let written = match call {
        BoardCall::Move(a) => return changes::would_move(conn, a, to),
        BoardCall::Edit(a) => return changes::would_edit(conn, a, to),
        _ if call.leaves_its_board() && to.reach == Reach::OwnBoard => {
            return Ok(Err(elsewhere::NOT_ASKED.into()));
        }
        BoardCall::ToProject(a) => return elsewhere::would_leave(conn, a, to),
        BoardCall::Elsewhere(a) => {
            let all = projects::all(conn)?;
            let project = match elsewhere::project(&all, &a.project, to.secrets) {
                Ok(project) => project,
                Err(why) => return Ok(Err(why)),
            };
            let board = project.as_str();
            return would(conn, &a.there(), &Against { board, ..*to });
        }
        BoardCall::CreateCard(_) | BoardCall::ReadyCard(_) | BoardCall::Comment(_) => {
            checked(conn, call, to)?
        }
    };
    Ok(written.and_then(|write| match write {
        Write::Card {
            ready: Some(assignee),
            ..
        } => to
            .starter()?
            .starts(to.board, &assignee)
            .map(Would::Start)
            .or_else(|why| {
                let why = format!("The card can't start: {why}. Nothing was written.");
                Ok(Would::Stuck(Start::NewCard, why))
            }),
        Write::Comment { .. } if to.reach == Reach::EveryBoard => Ok(Would::Carry),
        Write::Card { ready: None, .. } | Write::Comment { .. } => Ok(Would::Write),
    }))
}

/// Card `number`, if it's on `board`. The inner error is what the model is
/// told: a bot changes only its run's board.
fn on_board(
    conn: &Connection,
    number: u64,
    board: &str,
) -> Result<Result<Card, String>, StoreError> {
    card_of(conn, number, board, Reach::OwnBoard)
}

/// Card `number`, if a run whose board is `board` reaches it.
fn card_of(
    conn: &Connection,
    number: u64,
    board: &str,
    reach: Reach,
) -> Result<Result<Card, String>, StoreError> {
    let n = i64::try_from(number).unwrap_or(i64::MAX);
    let Some(card) = cards::get(conn, n)? else {
        return Ok(Err(format!(
            "There's no card #{number}; nothing was written."
        )));
    };
    if card.project != board && reach == Reach::OwnBoard {
        return Ok(Err(format!(
            "Card #{number} is on another board; you work only on cards of {}. Nothing was \
             written.",
            board_name(board)
        )));
    }
    Ok(Ok(card))
}

/// What a call writes that isn't a change to a card, checked as [`would`]
/// says.
fn checked(
    conn: &Connection,
    call: &BoardCall,
    to: &Against<'_>,
) -> Result<Result<Write, String>, StoreError> {
    let secrets = to.secrets;
    match call {
        BoardCall::Move(_)
        | BoardCall::Edit(_)
        | BoardCall::ToProject(_)
        | BoardCall::Elsewhere(_) => Ok(Err(
            "That changes a card that's there. Nothing was written.".into(),
        )),
        BoardCall::CreateCard(a) => Ok(card(a, None, secrets)),
        BoardCall::ReadyCard(a) => Ok(match Slug::new(a.assignee.trim()) {
            Ok(assignee) => card(&a.as_card(), Some(assignee), secrets),
            Err(_) => Err(format!(
                "`{}` isn't a bot's id; nothing was written.",
                secrets.redact(&a.assignee)
            )),
        }),
        BoardCall::Comment(a) => {
            let text = match board::comment(&secrets.redact(&a.text)) {
                Ok(text) => text,
                Err(why) => return Ok(Err(unfit(why))),
            };
            let card = card_of(conn, a.card, to.board, to.reach)?;
            Ok(card.map(|card| Write::Comment {
                card: card.number,
                text,
            }))
        }
    }
}

/// The card a call would make, without secrets, if what it says fits: in
/// Ready for `ready`, else in Backlog.
fn card(a: &CardArgs, ready: Option<Slug>, secrets: &Redactor) -> Result<Write, String> {
    let clear = |text: &str| secrets.redact(text).into_owned();
    let title = board::title(&clear(&a.title)).map_err(unfit)?;
    let description = clear(&a.description);
    board::check_text("the description", &description).map_err(unfit)?;
    let labels = board::labels(a.labels.iter().map(|l| clear(l)).collect()).map_err(unfit)?;
    Ok(Write::Card {
        title,
        description,
        labels,
        priority: a.priority.unwrap_or(Priority::Normal),
        ready,
    })
}

impl ReadyArgs {
    /// The card it makes, as `create_card` would.
    pub fn as_card(&self) -> CardArgs {
        CardArgs {
            title: self.title.clone(),
            description: self.description.clone(),
            labels: self.labels.clone(),
            priority: self.priority,
            reason: self.reason.clone(),
        }
    }
}

/// What the model is told when what it would write doesn't fit.
fn unfit(why: Unfit) -> String {
    format!("Nothing was written: {why}.")
}

/// Write an allowed call in the caller's transaction, after checking it
/// again there, with what a comment asks (`ids` names what that writes).
/// The cards it starts are started by `starter`, made for the run.
pub fn apply(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    w: &BoardWrite,
    secrets: &Redactor,
    starter: Option<&Starter>,
) -> Result<Applied, StoreError> {
    let board = w.board.as_str();
    let to = Against {
        by: &w.by,
        board,
        secrets,
        starter,
        reach: elsewhere::reach(tx.conn(), w)?,
    };
    if matches!(
        w.call,
        BoardCall::Move(_) | BoardCall::Edit(_) | BoardCall::ToProject(_)
    ) {
        return match would(tx.conn(), &w.call, &to)? {
            Ok(now) => changes::apply(tx, w, now, &to),
            Err(why) => Ok(Applied::told(why, false)),
        };
    }
    if let BoardCall::Elsewhere(a) = &w.call {
        // It's there and the run is your request still, or nothing's made.
        if let Err(why) = would(tx.conn(), &w.call, &to)? {
            return Ok(Applied::told(why, false));
        }
        let there = BoardWrite {
            call: a.there(),
            board: a.project.trim().to_string(),
            ..w.clone()
        };
        return apply(tx, ids, &there, secrets, starter);
    }
    let write = match checked(tx.conn(), &w.call, &to)? {
        Ok(write) => write,
        Err(why) => return Ok(Applied::told(why, false)),
    };
    let by = Who::Bot(w.by.clone());
    let written = match write {
        Write::Card {
            title,
            description,
            labels,
            priority,
            ready: Some(assignee),
        } => {
            let card = Ready {
                title: &title,
                description: &description,
                labels: &labels,
                priority,
                assignee,
            };
            return ready(tx, w, &card, starter);
        }
        Write::Card {
            title,
            description,
            labels,
            priority,
            ready: None,
        } => {
            // Backlog and nobody's: no card start to check (spec §10.1).
            // A factory that can't be read says no column's own name: the
            // card is shown in the first that acts as Backlog.
            let own = starter.and_then(|s| s.columns(board).first(Column::Backlog));
            let new = NewCard {
                project: board,
                column: Column::Backlog,
                column_id: own.map(|column| &column.id),
                title: &title,
                description: &description,
                priority,
                labels: &labels,
                assignee: None,
                due: None,
                blocked_by: &[],
                run: Some(&w.run_id),
            };
            let made = refused(cards::create(tx, &new, &by))?;
            made.map(|card| {
                format!(
                    "Made card #{} \"{}\" in {} of {}.",
                    card.number,
                    card.title,
                    own.map_or(Column::Backlog.name(), |column| &column.name),
                    board_name(board)
                )
            })
        }
        Write::Comment { card, text } => Ok(comment(tx, ids, w, to.reach, (card, &text))?),
    };
    Ok(match written {
        Ok(text) => Applied::told(text, true),
        Err(why) => Applied::told(format!("Nothing was written: {why}."), false),
    })
}

/// Write `text` on a card, with whom it asks if the run writes on its own
/// board: your words, carried to any card, ask nobody.
fn comment(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    w: &BoardWrite,
    reach: Reach,
    (card, text): (i64, &str),
) -> Result<String, StoreError> {
    // The bot's own words, whatever they say: nothing here can make them
    // yours. Its run gives them its taint (spec §16.1).
    let message = messages::NewMessage {
        id: &ids.new_uuid().to_string(),
        channel: &Place::Card(card).to_string(),
        author: w.by.as_str(),
        author_kind: "bot",
        trust: Trust::Bot.as_str(),
        text,
        run_id: Some(&w.run_id),
        reply: None,
        visibility: Visibility::All,
        approval: None,
    };
    let said = messages::insert(tx, message)?;
    if reach == Reach::EveryBoard {
        return Ok(format!("Commented on card #{card}. That starts nobody."));
    }
    if let Some(run) = runs::get(tx.conn(), &w.run_id)? {
        requests::ask(tx, ids, &run, &w.asks, &said)?;
    }
    Ok(format!("Commented on card #{card}."))
}

/// A card in Ready, checked, to make.
struct Ready<'a> {
    title: &'a str,
    description: &'a str,
    labels: &'a [String],
    priority: Priority,
    assignee: Slug,
}

/// Make a card in Ready and start it, or neither: only if the run is your
/// own request now, and the card starts what its ask said. A start that's
/// refused takes the card back with it.
fn ready(
    tx: &mut Tx<'_>,
    w: &BoardWrite,
    card: &Ready<'_>,
    starter: Option<&Starter>,
) -> Result<Applied, StoreError> {
    let nothing = |why: String| Ok(Applied::told(format!("{why} Nothing was written."), false));
    let request = match your_request(tx.conn(), &w.run_id, Start::NewCard, None)? {
        Ok(request) => request,
        Err(not) => return Ok(Applied::told(not.told(), false)),
    };
    let Some(starter) = starter else {
        return nothing("Forge can't start cards now.".into());
    };
    let board = w.board.as_str();
    let starts = match starter.starts(board, &card.assignee) {
        Ok(now) if w.would == Would::Start(now.clone()) => now,
        Ok(now) => {
            return nothing(format!(
                "What the card would start changed since it was decided: it would start {now} \
                 now; make the call again."
            ));
        }
        Err(why) => return nothing(format!("The card can't start: {why}.")),
    };
    let assignee = Who::Bot(card.assignee.clone());
    let own = starter.columns(board).first(Column::Ready);
    let new = NewCard {
        project: board,
        column: Column::Ready,
        column_id: own.map(|column| &column.id),
        title: card.title,
        description: card.description,
        priority: card.priority,
        labels: card.labels,
        assignee: Some(&assignee),
        due: None,
        blocked_by: &[],
        run: Some(&w.run_id),
    };
    let made = tx.unless_refused(|tx| {
        let made = match refused(cards::create_ready(tx, &new, &w.by, request))? {
            Ok(made) => made,
            Err(why) => return Ok(Err(why)),
        };
        Ok(refused(starter.after(tx, None, &made))?.map(|runs| (made, runs)))
    })?;
    Ok(match made {
        Ok((made, runs)) => Applied {
            said: format!(
                "Made card #{} \"{}\" in {} of {}, for {}: it starts {starts}.",
                made.number,
                made.title,
                own.map_or(Column::Ready.name(), |column| &column.name),
                board_name(board),
                card.assignee
            ),
            ok: true,
            started: runs,
        },
        Err(why) => Applied::told(format!("Nothing was written: {why}."), false),
    })
}

/// A store's refusal, made before it writes anything, is the model's to
/// hear; any other error is Forge's.
fn refused<T>(written: Result<T, StoreError>) -> Result<Result<T, String>, StoreError> {
    match written {
        Ok(value) => Ok(Ok(value)),
        Err(StoreError::NotFound(why) | StoreError::Conflict(why)) => Ok(Err(why)),
        Err(e) => Err(e),
    }
}

/// A board, as the model and the ask name it.
pub fn board_name(project: &str) -> String {
    format!("project `{project}`'s board")
}

#[cfg(test)]
mod tests {
    use super::yours::cause;
    use super::*;
    use crate::testing::new_run;
    use forge_core::authz::Authorization;
    use forge_core::board::request::Cause;
    use forge_core::run::{RunMode, RunStatus, WorkspaceKind};

    /// A run you started with a message, in no chain, on no card.
    fn yours() -> Run {
        Run {
            id: "r".into(),
            number: 4,
            bot: "lead".into(),
            channel: "all".into(),
            status: RunStatus::Running,
            wait_reason: None,
            authorization: Authorization::YouConfirmed,
            mode: RunMode::Interactive,
            workspace: WorkspaceKind::None,
            root_id: "r".into(),
            parent_id: None,
            depth: 0,
            tainted: false,
            taint_sources: Vec::new(),
            trigger_message: Some("m".into()),
            config_snapshot: String::new(),
            budget_tokens: 0,
            tokens_in: 0,
            tokens_out: 0,
            tokens_cached: 0,
            error: None,
            created_at_ms: 0,
            updated_at_ms: 0,
            finished_at_ms: None,
            project: "app".into(),
            workspace_path: None,
            budget: None,
            running_ms: 0,
            card: None,
            routine: None,
            at_commit: None,
            workflow_run: None,
        }
    }

    fn message(author_kind: &str, trust: &str) -> messages::Message {
        messages::Message {
            seq: 1,
            id: "m".into(),
            channel: "all".into(),
            author: author_kind.into(),
            author_kind: author_kind.into(),
            trust: trust.into(),
            text: "@lead plan it".into(),
            run_id: None,
            reply: None,
            ts_ms: 0,
            visibility: forge_core::chat::Visibility::All,
            approval: None,
            news: None,
            limit_resets_at_ms: None,
            tainted: false,
        }
    }

    /// A store with the lead's chat, a message you typed and one shell output, and
    /// the run `r` your message started.
    async fn store() -> (tempfile::TempDir, forge_store::Store) {
        let dir = tempfile::tempdir().expect("a folder");
        let store = forge_store::Store::open(&dir.path().join("forge.db")).expect("a store");
        store
            .write(0, |tx| {
                forge_store::channels::ensure(tx, "all", "factory")?;
                forge_store::snapshots::put(tx, "snap", "{}")?;
                for (id, kind, trust) in [("m", "you", "you"), ("s", "shell", "external")] {
                    messages::insert(
                        tx,
                        messages::NewMessage {
                            id,
                            channel: "all",
                            author: kind,
                            author_kind: kind,
                            trust,
                            text: "@lead plan it",
                            run_id: None,
                            reply: None,
                            visibility: forge_core::chat::Visibility::All,
                            approval: None,
                        },
                    )?;
                }
                runs::insert(
                    tx,
                    runs::NewRun {
                        authorization: Authorization::YouConfirmed,
                        started_by: runs::StartedBy::Message("m"),
                        ..new_run("r", "lead", "all")
                    },
                )?;
                Ok(())
            })
            .await
            .expect("written");
        (dir, store)
    }

    /// As it's written, the run is read again: one that isn't your own
    /// request now makes nothing, and neither does one with nothing to
    /// start its card. These are behind the gate, which decides the call
    /// again after your answer and refuses it first.
    #[tokio::test]
    async fn a_card_in_ready_is_written_only_for_your_request_as_it_is_now() {
        let refusal = |why: &str| {
            format!(
                "Only a run the person started with their own message starts work on a card: \
                 {why}. Make it in Backlog with create_card. Nothing was written."
            )
        };
        let changes: [(&str, &str, String); 3] = [
            (
                "UPDATE runs SET tainted = 1 WHERE id = 'r'",
                "tainted",
                refusal("this run read untrusted content, which could be what asks for the work"),
            ),
            (
                "UPDATE runs SET trigger_message = 's' WHERE id = 'r'",
                "shell output",
                refusal("no message the person typed started this run"),
            ),
            (
                "SELECT 1",
                "yours, but nothing starts it",
                "Forge can't start cards now. Nothing was written.".into(),
            ),
        ];
        for (change, what, told) in changes {
            let (_dir, store) = store().await;
            let (applied, _) = store
                .write(1, move |tx| {
                    tx.conn().execute_batch(change)?;
                    let w = BoardWrite {
                        call: BoardCall::ReadyCard(ReadyArgs {
                            title: "Export CSV".into(),
                            description: String::new(),
                            labels: Vec::new(),
                            priority: None,
                            assignee: "developer".into(),
                            reason: None,
                        }),
                        by: Slug::new("lead").expect("an id"),
                        run_id: "r".into(),
                        board: "app".into(),
                        asks: Asked::default(),
                        would: Would::Start("a run of developer".into()),
                        approval: None,
                    };
                    let ids = forge_core::ids::UuidV7;
                    apply(tx, &ids, &w, &Redactor::default(), None)
                })
                .await
                .expect("applied");
            assert_eq!(
                (applied.said.as_str(), applied.ok),
                (told.as_str(), false),
                "{what}"
            );
            let made = store
                .read(|c| cards::on_board(c, "app"))
                .await
                .expect("the board");
            assert!(made.is_empty(), "{what}: {made:?}");
        }
    }

    /// So are your words carried elsewhere: once the run isn't your own
    /// request, nothing of them is written, whatever the gate took it for.
    #[tokio::test]
    async fn your_words_reach_another_board_only_in_your_request_as_it_is_now() {
        let calls = [
            BoardCall::Elsewhere(elsewhere::NewArgs {
                project: "app".into(),
                title: "Export CSV".into(),
                description: String::new(),
                labels: Vec::new(),
                priority: None,
                assignee: None,
                reason: None,
            }),
            BoardCall::ToProject(elsewhere::ToProjectArgs {
                card: 1,
                project: "app".into(),
                reason: None,
            }),
            BoardCall::Comment(CommentArgs {
                card: 1,
                text: "Semicolons.".into(),
                reason: None,
            }),
        ];
        for call in calls {
            let (_dir, store) = store().await;
            let what = format!("{call:?}");
            let written = store.write(1, move |tx| {
                let card = NewCard {
                    project: "shop",
                    column: Column::Backlog,
                    column_id: None,
                    title: "Orders",
                    description: "",
                    priority: Priority::Normal,
                    labels: &[],
                    assignee: None,
                    due: None,
                    blocked_by: &[],
                    run: None,
                };
                cards::create(tx, &card, &Who::You)?;
                let not_yours = "UPDATE runs SET trigger_message = 's' WHERE id = 'r'";
                tx.conn().execute_batch(not_yours)?;
                let w = BoardWrite {
                    call,
                    by: Slug::new("lead").expect("an id"),
                    run_id: "r".into(),
                    board: "app".into(),
                    asks: Asked::default(),
                    would: Would::Carry,
                    approval: None,
                };
                let ids = forge_core::ids::UuidV7;
                apply(tx, &ids, &w, &Redactor::default(), None)
            });
            let (applied, _) = written.await.expect("applied");
            assert!(!applied.ok, "{what}: {}", applied.said);
            assert!(applied.said.contains("another"), "{what}: {}", applied.said);
            let app = store.read(|c| cards::on_board(c, "app")).await;
            assert_eq!(app.expect("the board"), [], "{what}");
        }
    }

    /// Each way a run comes to be, as it decides starting a card: only a
    /// message you typed makes it your own request, and anything that
    /// came between, a routine, a workflow, another run or a card,
    /// counts first, whatever message there is (ADR 15).
    #[test]
    fn a_run_is_your_request_only_from_a_message_you_typed_and_nothing_between() {
        let typed = message("you", "you");
        assert_eq!(cause(&yours(), Some(&typed)), Cause::YourMessage);
        let other = [
            (message("shell", "external"), "shell output"),
            (message("you", "external"), "your message, untrusted"),
            (message("bot", "bot"), "a bot's"),
            (message("forge", "factory"), "Forge's"),
        ];
        for (m, what) in other {
            assert_eq!(cause(&yours(), Some(&m)), Cause::NotYourMessage, "{what}");
        }
        assert_eq!(cause(&yours(), None), Cause::NotYourMessage, "no message");
        let between = [
            (
                Run {
                    routine: Some("nightly".into()),
                    ..yours()
                },
                Cause::Routine,
            ),
            (
                Run {
                    workflow_run: Some("w".into()),
                    ..yours()
                },
                Cause::WorkflowStep,
            ),
            (
                Run {
                    parent_id: Some("p".into()),
                    ..yours()
                },
                Cause::Run,
            ),
            (
                Run {
                    card: Some(3),
                    ..yours()
                },
                Cause::Card,
            ),
            (
                Run {
                    routine: Some("nightly".into()),
                    workflow_run: Some("w".into()),
                    parent_id: Some("p".into()),
                    card: Some(3),
                    ..yours()
                },
                Cause::Routine,
            ),
        ];
        for (run, expected) in between {
            assert_eq!(cause(&run, Some(&typed)), expected, "{run:?}");
        }
    }
}
