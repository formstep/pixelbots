//! `comment_on_card` (spec §8.1, §10.1): a message on a card, in the bot's
//! own words, whatever they say, and trusted as a bot's. On its run's board
//! it asks the bots it mentions for work, as in a chat; what carries your
//! words to any card starts nobody ([`Reach::EveryBoard`]).

use super::changes::Against;
use super::elsewhere::Reach;
use super::{Applied, BoardWrite, Would, card_of, unfit};
use crate::requests;
use forge_core::board;
use forge_core::chat::{Place, Trust, Visibility};
use forge_core::ids::IdGen;
use forge_store::{Connection, StoreError, Tx, messages, runs};
use serde::Deserialize;
use serde_json::{Value, json};

/// `comment_on_card`: a message on a card, by its number.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentArgs {
    pub card: u64,
    pub text: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// What the model is told about `comment_on_card`, and its arguments.
pub(super) fn spec(reason: &Value) -> (&'static str, Value) {
    (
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
    )
}

/// What a comment would do. The inner error is what the model is told.
pub(super) fn would(
    conn: &Connection,
    a: &CommentArgs,
    to: &Against<'_>,
) -> Result<Result<Would, String>, StoreError> {
    let checked = checked(conn, a, to)?;
    Ok(checked.map(|_| match to.reach {
        Reach::EveryBoard => Would::Carry,
        Reach::OwnBoard => Would::Write,
    }))
}

/// The card it's on and its text, without secrets, if that fits and the run
/// reaches the card.
fn checked(
    conn: &Connection,
    a: &CommentArgs,
    to: &Against<'_>,
) -> Result<Result<(i64, String), String>, StoreError> {
    let text = match board::comment(&to.secrets.redact(&a.text)) {
        Ok(text) => text,
        Err(why) => return Ok(Err(unfit(why))),
    };
    let card = card_of(conn, a.card, to.board, to.reach)?;
    Ok(card.map(|card| (card.number, text)))
}

/// Write a comment, with whom it asks if the run writes on its own board:
/// your words, carried to any card, ask nobody.
pub(super) fn apply(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    w: &BoardWrite,
    a: &CommentArgs,
    to: &Against<'_>,
) -> Result<Applied, StoreError> {
    let (card, text) = match checked(tx.conn(), a, to)? {
        Ok(checked) => checked,
        Err(why) => return Ok(Applied::told(why, false)),
    };
    // The bot's own words, whatever they say: nothing here can make them
    // yours. Its run gives them its taint (spec §16.1).
    let message = messages::NewMessage {
        id: &ids.new_uuid().to_string(),
        channel: &Place::Card(card).to_string(),
        author: w.by.as_str(),
        author_kind: "bot",
        trust: Trust::Bot.as_str(),
        text: &text,
        run_id: Some(&w.run_id),
        reply: None,
        visibility: Visibility::All,
        approval: None,
    };
    let said = messages::insert(tx, message)?;
    if to.reach == Reach::EveryBoard {
        let told = format!("Commented on card #{card}. That starts nobody.");
        return Ok(Applied::told(told, true));
    }
    if let Some(run) = runs::get(tx.conn(), &w.run_id)? {
        requests::ask(tx, ids, &run, &w.asks, &said)?;
    }
    Ok(Applied::told(format!("Commented on card #{card}."), true))
}
