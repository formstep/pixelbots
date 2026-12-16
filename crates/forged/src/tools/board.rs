//! The board tools (spec §8.1, §10.1): a bot makes a card or comments on
//! one, as itself, on its run's board: its project's, or the factory's own
//! when the run has none.
//!
//! A bot's card is made in Backlog with nobody assigned, so it never starts
//! anything (until workflows only you put a card in Ready; §9.3's
//! product-owner exception waits for M5); a bot can't assign, move or edit
//! a card. Its comment is trusted as a bot's, never as yours
//! (§16.1). What it writes fits the limits yours does (`forge_core::board`)
//! and is cleared of secrets first, as its ask showed it (§16.2).
//! Its rule (`[permissions.board]`) is decided by the run's gate; this
//! module checks a call against the board and writes it.

use crate::requests::{self, Said};
use forge_core::Slug;
use forge_core::board::{self, BoardAction, Column, Priority, Unfit, Who};
use forge_core::chat::{Asked, Trust};
use forge_core::ids::IdGen;
use forge_core::redact::Redactor;
use forge_store::cards::{self, NewCard};
use forge_store::{Connection, StoreError, Tx, runs};
use serde::Deserialize;
use serde_json::{Value, json};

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

/// `comment_on_card`: a comment on a card, by its number.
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
    Comment(CommentArgs),
}

impl BoardCall {
    /// The permission it needs.
    pub fn action(&self) -> BoardAction {
        match self {
            Self::CreateCard(_) => BoardAction::CreateCard,
            Self::Comment(_) => BoardAction::Comment,
        }
    }

    /// Why the bot says it needs it.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::CreateCard(a) => a.reason.as_deref(),
            Self::Comment(a) => a.reason.as_deref(),
        }
    }

    /// What it acts on, in a few words: the card's title, or `#12`.
    pub fn target(&self) -> String {
        match self {
            Self::CreateCard(a) => a.title.trim().to_string(),
            Self::Comment(a) => format!("#{}", a.card),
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
    /// The run's project, whose board it writes on; `None` is the
    /// factory's own.
    pub board: Option<String>,
    /// Who a comment asks with its mentions: asked only once it's written.
    pub asks: Asked,
}

/// What a checked call writes.
enum Write {
    Card {
        title: String,
        description: String,
        labels: Vec<String>,
        priority: Priority,
    },
    Comment {
        card: i64,
        text: String,
    },
}

/// What the model is told about the tool for `action`, and its arguments.
pub fn spec(action: BoardAction) -> (&'static str, Value) {
    let reason = json!({ "type": "string", "description": "Why, shown to the person if it needs permission" });
    match action {
        BoardAction::CreateCard => (
            "Make a card on this run's board (its project's, or the factory's own): in Backlog, \
             with nobody assigned, made by you. For work found that should be done later; you \
             can't assign, move or edit cards.",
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
    }
}

/// Check a call against the board it would write on, changing nothing:
/// what it says, without secrets, fits, and a comment's card is on that
/// board. The inner error is what the model is told.
pub fn check(
    conn: &Connection,
    call: &BoardCall,
    board: Option<&str>,
    secrets: &Redactor,
) -> Result<Result<(), String>, StoreError> {
    Ok(checked(conn, call, board, secrets)?.map(drop))
}

/// What a call would write, checked as [`check`] says.
fn checked(
    conn: &Connection,
    call: &BoardCall,
    board: Option<&str>,
    secrets: &Redactor,
) -> Result<Result<Write, String>, StoreError> {
    match call {
        BoardCall::CreateCard(a) => Ok(card(a, secrets)),
        BoardCall::Comment(a) => {
            let text = match board::comment(&secrets.redact(&a.text)) {
                Ok(text) => text,
                Err(why) => return Ok(Err(unfit(why))),
            };
            let n = i64::try_from(a.card).unwrap_or(i64::MAX);
            let Some(card) = cards::get(conn, n)? else {
                return Ok(Err(format!(
                    "There's no card #{}; nothing was written.",
                    a.card
                )));
            };
            if card.project.as_deref() != board {
                return Ok(Err(format!(
                    "Card #{} is on another board; you comment only on cards of {}. Nothing \
                     was written.",
                    a.card,
                    board_name(board)
                )));
            }
            Ok(Ok(Write::Comment { card: n, text }))
        }
    }
}

/// The card a call would make, without secrets, if what it says fits.
fn card(a: &CardArgs, secrets: &Redactor) -> Result<Write, String> {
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
    })
}

/// What the model is told when what it would write doesn't fit.
fn unfit(why: Unfit) -> String {
    format!("Nothing was written: {why}.")
}

/// Write an allowed call in the caller's transaction, after checking it
/// again there, with what a comment asks (`ids` names what that writes):
/// what the model is told, and whether it was written.
pub fn apply(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    w: &BoardWrite,
    secrets: &Redactor,
) -> Result<(String, bool), StoreError> {
    let board = w.board.as_deref();
    let write = match checked(tx.conn(), &w.call, board, secrets)? {
        Ok(write) => write,
        Err(why) => return Ok((why, false)),
    };
    let by = Who::Bot(w.by.clone());
    let written = match write {
        Write::Card {
            title,
            description,
            labels,
            priority,
        } => {
            // Backlog and nobody's: no card start to check (spec §10.1).
            let new = NewCard {
                project: board,
                column: Column::Backlog,
                title: &title,
                description: &description,
                priority,
                labels: &labels,
                assignee: None,
                due: None,
                blocked_by: &[],
            };
            let made = refused(cards::create(tx, &new, &by))?;
            if let Ok(card) = &made
                && runs::get(tx.conn(), &w.run_id)?.is_none_or(|r| r.tainted)
            {
                cards::taint(tx, card.number)?;
            }
            made.map(|card| {
                format!(
                    "Made card #{} \"{}\" in Backlog of {}.",
                    card.number,
                    card.title,
                    board_name(board)
                )
            })
        }
        Write::Comment { card, text } => {
            let written = refused(cards::comment(tx, card, &by, &text, Trust::Bot))?;
            if written.is_ok()
                && let Some(run) = runs::get(tx.conn(), &w.run_id)?
            {
                requests::ask(tx, ids, &run, &w.asks, &text, Said::OnCard(card))?;
            }
            written.map(|_| format!("Commented on card #{card}."))
        }
    };
    Ok(match written {
        Ok(text) => (text, true),
        Err(why) => (format!("Nothing was written: {why}."), false),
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
pub fn board_name(board: Option<&str>) -> String {
    match board {
        Some(project) => format!("project `{project}`'s board"),
        None => "the factory's board".to_string(),
    }
}
