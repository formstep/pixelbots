//! Whether a run is your own request (ADR 15), read from the store as it is
//! now: what decides whether its bot starts work on a card, proposes a
//! project or carries your words to another board.

use forge_core::approval::{ApprovalStatus, Ask, AskTarget, MoveAsk};
use forge_core::board::request::{Cause, NotYours, Requester, Start, YourRequest};
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, approvals, messages, runs};

/// The ask a move had, which may hold your yes to it.
#[derive(Debug, Clone, Copy)]
pub struct AskedYou<'a> {
    pub approval: i64,
    pub moving: &'a MoveAsk,
}

impl AskedYou<'_> {
    /// Whether you said yes to this very move of the run `run_id`: not to
    /// another call of it, nor to a move that did something else.
    fn said_yes(self, conn: &Connection, run_id: &str) -> Result<bool, StoreError> {
        let Some(asked) = approvals::get(conn, self.approval)? else {
            return Ok(false);
        };
        let this = match &asked.ask {
            Ask::Permission(p) => {
                matches!(&p.target, AskTarget::Move(shown) if **shown == *self.moving)
            }
            _ => false,
        };
        Ok(this
            && asked.status == ApprovalStatus::Approved
            && asked.run_id.as_deref() == Some(run_id))
    }
}

/// Whether the stored run `run_id` is your own request (ADR 15), as it is
/// now in the store: what decides whether its bot may `start` work on a
/// card. `asked` is the ask of the move that would, if it had one.
pub fn your_request(
    conn: &Connection,
    run_id: &str,
    start: Start,
    asked: Option<AskedYou<'_>>,
) -> Result<Result<YourRequest, NotYours>, StoreError> {
    let Some(run) = runs::get(conn, run_id)? else {
        return Err(StoreError::NotFound(format!("there's no run {run_id}")));
    };
    let approved = match asked {
        Some(asked) => asked.said_yes(conn, run_id)?,
        None => false,
    };
    let requester = Requester {
        approved,
        ..requester(conn, &run)?
    };
    Ok(YourRequest::of(&requester, start))
}

/// What about `run` decides whether its bot starts work on a card, as it
/// is now.
pub fn requester(conn: &Connection, run: &Run) -> Result<Requester, StoreError> {
    let trigger = match run.trigger_message.as_deref() {
        Some(id) => messages::get(conn, id)?,
        None => None,
    };
    Ok(Requester {
        authorization: run.authorization,
        mode: run.mode,
        cause: cause(run, trigger.as_ref()),
        tainted: run.tainted,
        approved: false,
    })
}

/// How `run` came to be, from the first that holds; `trigger` is the
/// message that started it, if there is one.
pub(super) fn cause(run: &Run, trigger: Option<&messages::Message>) -> Cause {
    if run.routine.is_some() {
        Cause::Routine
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
