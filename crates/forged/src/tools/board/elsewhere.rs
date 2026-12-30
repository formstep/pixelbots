//! What a bot does on the boards of other projects than its run's (spec
//! §10.1, ADR 50): it carries your words there. `create_card_in_project`
//! makes a card on any project's board, `move_card_to_project` takes one to
//! another, and `comment_on_card` reaches any card.
//!
//! Only for a bot whose `bot.toml` says `projects = "ask"`, in a run your
//! own typed message started ([`Reach`]). That comes on top of what decides
//! the same on its own board: the rule for making, moving or writing on
//! cards, and your request for starting one. What it writes on a card so
//! starts nobody, whoever it names.

use super::changes::{Against, asked_of};
use super::{BoardCall, BoardWrite, CardArgs, ReadyArgs, Would, card_of, requester};
use forge_core::Slug;
use forge_core::approval::MoveAsk;
use forge_core::board::Priority;
use forge_core::redact::Redactor;
use forge_store::projects::{self, Projects};
use forge_store::{Connection, StoreError, card_copies, cards, runs};
use serde::Deserialize;
use serde_json::{Value, json};

/// Whose cards a run's calls reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Those on its own project's board.
    OwnBoard,
    /// Every project's: it carries your words.
    EveryBoard,
}

/// What a call that names another project is told without your request.
pub const NOT_ASKED: &str = "Only a run the person started with their own message works on another \
    project's board. Say in your reply what you'd do there. Nothing was written.";

/// What a bot without the rule is told of such a call.
pub const NO_RULE: &str =
    "No rule lets this bot work on the boards of other projects. Nothing was written.";

/// `create_card_in_project`: a card on the board of any project, in Ready
/// for `assignee`, or in Backlog for nobody.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewArgs {
    pub project: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub priority: Option<Priority>,
    /// The bot it's for, by id.
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

impl NewArgs {
    /// What it acts on, in a few words: `Export CSV in shop`.
    pub fn target(&self) -> String {
        in_project(self.title.trim(), &self.project)
    }

    /// The same call on that project's own board.
    pub fn there(&self) -> BoardCall {
        let card = CardArgs {
            title: self.title.clone(),
            description: self.description.clone(),
            labels: self.labels.clone(),
            priority: self.priority,
            reason: self.reason.clone(),
        };
        match &self.assignee {
            None => BoardCall::CreateCard(card),
            Some(assignee) => BoardCall::ReadyCard(ReadyArgs {
                title: card.title,
                description: card.description,
                labels: card.labels,
                priority: card.priority,
                assignee: assignee.clone(),
                reason: card.reason,
            }),
        }
    }
}

/// What a call acts `on`, with the project it's done in, as the bot named
/// it.
pub fn in_project(on: &str, project: &str) -> String {
    format!("{on} in {}", project.trim())
}

/// `move_card_to_project`: a card to another project's board.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToProjectArgs {
    pub card: u64,
    pub project: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// What the model is told about `create_card_in_project`.
pub fn new_spec() -> (&'static str, Value) {
    (
        "Make a card on the board of any project, made by you, for what the person asked of you \
         in this conversation. With `assignee` it's in Ready and starts that bot's work at once, \
         as if the person had moved it there; without, it's in Backlog, assigned to nobody, and \
         starts nothing.",
        json!({
            "type": "object",
            "properties": {
                "project": { "type": "string", "description": "The project's name" },
                "title": { "type": "string", "description": "One line, at most 200 characters" },
                "description": { "type": "string" },
                "labels": { "type": "array", "items": { "type": "string" } },
                "priority": { "type": "string", "enum": ["low", "normal", "high", "urgent"] },
                "assignee": { "type": "string", "description": "The id of the bot that starts on it now; left out, the card is an idea in Backlog" },
                "reason": { "type": "string", "description": "Why, shown to the person if it needs permission" }
            },
            "required": ["project", "title"],
            "additionalProperties": false
        }),
    )
}

/// What the model is told about `move_card_to_project`.
pub fn move_spec() -> (&'static str, Value) {
    (
        "Move a card to another project's board, as you: card 12 is `#12`. It stays as far as it \
         was, so it starts nothing. One in Ready, one that waits for another or is waited for, \
         and one with work going on stay where they are.",
        json!({
            "type": "object",
            "properties": {
                "card": { "type": "integer", "minimum": 1, "description": "The card's number" },
                "project": { "type": "string", "description": "The name of the project it goes to" },
                "reason": { "type": "string", "description": "Why, shown to the person if it needs permission" }
            },
            "required": ["card", "project"],
            "additionalProperties": false
        }),
    )
}

/// The boards `w` reaches as it's written. What leaves its run's board, by
/// the board it writes on or by carrying your words, takes your own request,
/// as the store has it now; without, the inner error is what the model is
/// told.
pub(super) fn reach(
    conn: &Connection,
    w: &BoardWrite,
) -> Result<Result<Reach, String>, StoreError> {
    let run = runs::get(conn, &w.run_id)?;
    let run = run.ok_or_else(|| StoreError::NotFound(format!("there's no run {}", w.run_id)))?;
    let leaves = w.board != run.project
        || w.would == Would::Carry
        || matches!(w.call, BoardCall::ToProject(_));
    Ok(if !leaves {
        Ok(Reach::OwnBoard)
    } else if requester(conn, &run)?.you_asked() {
        Ok(Reach::EveryBoard)
    } else {
        Err(NOT_ASKED.into())
    })
}

/// The project called `name`; or what the model is told if there's none.
pub fn project(all: &Projects, name: &str, secrets: &Redactor) -> Result<Slug, String> {
    let found = all.get(name.trim()).map(|project| project.name.clone());
    found.ok_or_else(|| {
        let name = secrets.redact(name.trim());
        format!("There's no project `{name}`. Nothing was written.")
    })
}

/// What taking a card to another project would do now. The inner error is
/// what the model is told.
pub(super) fn would_leave(
    conn: &Connection,
    a: &ToProjectArgs,
    to: &Against<'_>,
) -> Result<Result<Would, String>, StoreError> {
    if to.reach == Reach::OwnBoard {
        return Ok(Err(NOT_ASKED.into()));
    }
    let all = projects::all(conn)?;
    let into = match project(&all, &a.project, to.secrets) {
        Ok(into) => into,
        Err(why) => return Ok(Err(why)),
    };
    let card = match card_of(conn, a.card, to.board, to.reach)? {
        Ok(card) => card,
        Err(why) => return Ok(Err(why)),
    };
    let number = card.number;
    if card.project == into.as_str() {
        return Ok(Ok(Would::Nothing(format!(
            "Card #{number} is in the project `{into}` already; nothing was written."
        ))));
    }
    let folder = |name: &str| all.get(name).and_then(|project| project.folder.clone());
    let copy = card_copies::of_card(conn, number)?.filter(|copy| copy.there || copy.has_work());
    let stays = if let Some(why) = cards::stays(conn, &card)? {
        Some(why)
    } else if let Some(going) = cards::going(conn, &card)? {
        Some(format!("card #{number} is being worked on: {going}"))
    } else if copy.is_some() && folder(&card.project) != folder(into.as_str()) {
        Some(format!(
            "card #{number} has work on a branch of its project's folder, and `{into}` works in \
             another"
        ))
    } else {
        None
    };
    if let Some(why) = stays {
        return Ok(Err(format!("{}. Nothing was written.", capital(&why))));
    }
    let starter = match to.starter() {
        Ok(starter) => starter,
        Err(why) => return Ok(Err(why)),
    };
    let from = starter.columns(&card.project).shown(&card.spot()).clone();
    let Some(column) = starter.columns(into.as_str()).first(card.column) else {
        return Ok(Err(format!(
            "The board of `{into}` has no column for a card in {}. Nothing was written.",
            card.column.name()
        )));
    };
    Ok(Ok(Would::Move(Box::new(MoveAsk {
        from,
        to: column.clone(),
        into: Some(into),
        starts: Vec::new(),
        sets_off: Vec::new(),
        card: asked_of(card, to),
    }))))
}

/// `text` with its first letter large, to begin a sentence.
fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}
