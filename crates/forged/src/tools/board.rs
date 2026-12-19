//! The board tools (spec §8.1, §10.1): a bot makes a card or comments on
//! one, as itself, on its run's board: its project's, or the factory's own
//! when the run has none.
//!
//! A bot's card is made in Backlog with nobody assigned, so it never starts
//! anything; a bot can't assign, move or edit a card. The one exception
//! (§9.3, ADR 15): with its own `ready_card` rule, a bot whose run is your
//! own request makes a card in Ready for a bot, which starts as one you
//! moved there would, in that run's chain. Its comment is trusted as a
//! bot's, never as yours (§16.1). What it writes fits the limits yours does (`forge_core::board`)
//! and is cleared of secrets first, as its ask showed it (§16.2).
//! Its rule (`[permissions.board]`) is decided by the run's gate; this
//! module checks a call against the board and writes it.

use crate::board::Starter;
use crate::requests::{self, Said};
use forge_core::Slug;
use forge_core::board::{
    self, BoardAction, Cause, Column, Priority, Requester, Unfit, Who, YourRequest,
};
use forge_core::chat::Asked;
use forge_core::ids::IdGen;
use forge_core::redact::Redactor;
use forge_store::cards::{self, NewCard};
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, messages, runs};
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
    ReadyCard(ReadyArgs),
    Comment(CommentArgs),
}

impl BoardCall {
    /// The permission it needs.
    pub fn action(&self) -> BoardAction {
        match self {
            Self::CreateCard(_) => BoardAction::CreateCard,
            Self::ReadyCard(_) => BoardAction::ReadyCard,
            Self::Comment(_) => BoardAction::Comment,
        }
    }

    /// Why the bot says it needs it.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::CreateCard(a) => a.reason.as_deref(),
            Self::ReadyCard(a) => a.reason.as_deref(),
            Self::Comment(a) => a.reason.as_deref(),
        }
    }

    /// What it acts on, in a few words: the card's title, or `#12`.
    pub fn target(&self) -> String {
        match self {
            Self::CreateCard(a) => a.title.trim().to_string(),
            Self::ReadyCard(a) => a.title.trim().to_string(),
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
    /// What a card in Ready starts, as decided and asked: it's made only
    /// if it starts that still.
    pub starts: Option<String>,
}

/// What writing a board call did: what the model is told, whether it was
/// written, and the runs a card it made in Ready started, to drive once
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

/// What the model is told about the tool for `action`, and its arguments.
pub fn spec(action: BoardAction) -> (&'static str, Value) {
    let reason = json!({ "type": "string", "description": "Why, shown to the person if it needs permission" });
    match action {
        BoardAction::ProposeBrief => super::briefs::spec(),
        BoardAction::ProposeGlossaryTerm => super::knowledge::terms::spec(),
        BoardAction::ProposeAdr => super::knowledge::decisions::spec(),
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
        BoardAction::ReadyCard => (
            "Make a card in Ready on this run's board (its project's, or the factory's own), \
             for a bot, made by you: it starts work at once, the board's workflow for cards or \
             a run of that bot, as if the person had moved it there. Only for work the person \
             asked of you in this conversation; for anything else, create_card.",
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
    fn as_card(&self) -> CardArgs {
        CardArgs {
            title: self.title.clone(),
            description: self.description.clone(),
            labels: self.labels.clone(),
            priority: self.priority,
            reason: self.reason.clone(),
        }
    }
}

/// Whether the stored run `run_id` is your own request (ADR 15), as it is
/// now in the store: what decides whether its bot makes a card in Ready.
/// The inner error is what the model is told.
pub fn your_request(
    conn: &Connection,
    run_id: &str,
) -> Result<Result<YourRequest, String>, StoreError> {
    let Some(run) = runs::get(conn, run_id)? else {
        return Err(StoreError::NotFound(format!("there's no run {run_id}")));
    };
    Ok(YourRequest::of(&requester(conn, &run)?))
}

/// What about `run` decides whether its bot makes a card in Ready, as it
/// is now.
fn requester(conn: &Connection, run: &Run) -> Result<Requester, StoreError> {
    let trigger = match run.trigger_message.as_deref() {
        Some(id) => messages::get(conn, id)?,
        None => None,
    };
    Ok(Requester {
        authorization: run.authorization,
        mode: run.mode,
        cause: cause(run, trigger.as_ref()),
        tainted: run.tainted,
    })
}

/// How `run` came to be, from the first that holds; `trigger` is the
/// message that started it, if there is one.
fn cause(run: &Run, trigger: Option<&messages::Message>) -> Cause {
    if run.automation.is_some() {
        Cause::Automation
    } else if run.workflow_run.is_some() {
        Cause::WorkflowStep
    } else if run.parent_id.is_some() {
        Cause::Run
    } else if run.card.is_some() {
        Cause::Card
    // Typed by you: not shell output, not a bot's.
    } else if trigger.is_some_and(|m| m.author_kind == "you" && m.trust == "you") {
        Cause::YourMessage
    } else {
        Cause::NotYourMessage
    }
}

/// What the model is told when what it would write doesn't fit.
fn unfit(why: Unfit) -> String {
    format!("Nothing was written: {why}.")
}

/// Write an allowed call in the caller's transaction, after checking it
/// again there, with what a comment asks (`ids` names what that writes).
/// A card in Ready is started by `starter`, made for the run.
pub fn apply(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    w: &BoardWrite,
    secrets: &Redactor,
    starter: Option<&Starter>,
) -> Result<Applied, StoreError> {
    let board = w.board.as_deref();
    let write = match checked(tx.conn(), &w.call, board, secrets)? {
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
                run: Some(&w.run_id),
            };
            let made = refused(cards::create(tx, &new, &by))?;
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
            let written = refused(cards::comment(tx, card, &by, &text, Some(&w.run_id)))?;
            if written.is_ok()
                && let Some(run) = runs::get(tx.conn(), &w.run_id)?
            {
                requests::ask(tx, ids, &run, &w.asks, &text, Said::OnCard(card))?;
            }
            written.map(|_| format!("Commented on card #{card}."))
        }
    };
    Ok(match written {
        Ok(text) => Applied::told(text, true),
        Err(why) => Applied::told(format!("Nothing was written: {why}."), false),
    })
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
    let request = match your_request(tx.conn(), &w.run_id)? {
        Ok(request) => request,
        Err(why) => return Ok(Applied::told(why, false)),
    };
    let Some(starter) = starter else {
        return nothing("Forge can't start cards now.".into());
    };
    let board = w.board.as_deref();
    match starter.starts(board, &card.assignee) {
        Ok(now) if Some(&now) == w.starts.as_ref() => {}
        Ok(now) => {
            return nothing(format!(
                "What the card would start changed since it was decided: it would start {now} \
                 now; call create_ready_card again."
            ));
        }
        Err(why) => return nothing(format!("The card can't start: {why}.")),
    }
    let assignee = Who::Bot(card.assignee.clone());
    let new = NewCard {
        project: board,
        column: Column::Ready,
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
                "Made card #{} \"{}\" in Ready of {}, for {}: it starts {}.",
                made.number,
                made.title,
                board_name(board),
                card.assignee,
                w.starts.as_deref().unwrap_or("its work")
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
pub fn board_name(board: Option<&str>) -> String {
    match board {
        Some(project) => format!("project `{project}`'s board"),
        None => "the factory's board".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::authz::Authorization;
    use forge_core::run::{RunMode, RunStatus, WorkspaceKind};

    /// A run you started with a message, in no chain, on no card.
    fn yours() -> Run {
        Run {
            id: "r".into(),
            number: 4,
            bot: "product-owner".into(),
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
            project: None,
            workspace_path: None,
            budget: None,
            running_ms: 0,
            card: None,
            automation: None,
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
            text: "@product-owner plan it".into(),
            run_id: None,
            reply: None,
            ts_ms: 0,
            visibility: forge_core::chat::Visibility::All,
            approval: None,
            tainted: false,
        }
    }

    /// A store with `#all`, a message you typed and one shell output, and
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
                            text: "@product-owner plan it",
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
                        id: "r",
                        bot: "product-owner",
                        channel: "all",
                        authorization: Authorization::YouConfirmed,
                        mode: RunMode::Interactive,
                        workspace: WorkspaceKind::None,
                        parent: None,
                        trigger_message: Some("m"),
                        config_snapshot: "snap",
                        budget_tokens: 1000,
                        project: None,
                        workspace_path: None,
                        budget: None,
                        card: None,
                        automation: None,
                        at_commit: None,
                        workflow: None,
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
                "Only a run you started with your own message makes a card in Ready, which \
                 starts work: {why}. Make it in Backlog with create_card. Nothing was written."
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
                refusal("no message you typed started this run"),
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
                        by: Slug::new("product-owner").expect("an id"),
                        run_id: "r".into(),
                        board: None,
                        asks: Asked::default(),
                        starts: Some("a run of developer".into()),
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
                .read(|c| cards::on_board(c, None))
                .await
                .expect("the board");
            assert!(made.is_empty(), "{what}: {made:?}");
        }
    }

    /// Each way a run comes to be, as it decides a card in Ready: only a
    /// message you typed makes it your own request, and anything that
    /// came between, an automation, a workflow, another run or a card,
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
                    automation: Some("nightly".into()),
                    ..yours()
                },
                Cause::Automation,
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
                    automation: Some("nightly".into()),
                    workflow_run: Some("w".into()),
                    parent_id: Some("p".into()),
                    card: Some(3),
                    ..yours()
                },
                Cause::Automation,
            ),
        ];
        for (run, expected) in between {
            assert_eq!(cause(&run, Some(&typed)), expected, "{run:?}");
        }
    }
}
