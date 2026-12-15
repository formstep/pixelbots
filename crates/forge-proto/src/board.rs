//! The board's params and results (spec §10.1): `board.show` and the
//! `card.*` methods.
//!
//! Who made a change is never a param: forged knows it from the caller, so
//! a client can't write as a bot or as you.

use crate::methods::EventRecord;
use crate::status::{CardColumn, CardPriority, Trust};
use serde::{Deserialize, Serialize};

/// Who did something on the board, or is responsible for a card. On the
/// wire: `"you"`, `"forge"` or `{"bot": "qa"}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    You,
    Forge,
    Bot(String),
}

impl Actor {
    /// As the board shows it: `you`, the bot's id or `forge`.
    pub fn name(&self) -> &str {
        match self {
            Self::You => "you",
            Self::Forge => "forge",
            Self::Bot(id) => id,
        }
    }
}

/// A new value for a field that may be empty: `"clear"` or `{"to": …}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Set<T> {
    Clear,
    To(T),
}

fn backlog() -> CardColumn {
    CardColumn::Backlog
}

fn normal() -> CardPriority {
    CardPriority::Normal
}

/// A project's board; the default project's without `project`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoardParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardInfo {
    /// The project whose board it is; `None`: the factory's own.
    pub project: Option<String>,
    /// Column by column, each in its order.
    pub cards: Vec<CardInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardInfo {
    pub number: u64,
    pub project: Option<String>,
    pub column: CardColumn,
    pub title: String,
    pub description: String,
    pub priority: CardPriority,
    pub labels: Vec<String>,
    pub assignee: Option<Actor>,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    pub blocked_by: Vec<u64>,
    /// Name it when changing the card; a card changed since is refused.
    pub version: u64,
    pub created_by: Actor,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub number: u64,
}

/// A card with its comments and its activity, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardDetail {
    pub card: CardInfo,
    pub comments: Vec<CommentInfo>,
    pub activity: Vec<EventRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommentInfo {
    pub id: u64,
    pub author: Actor,
    pub text: String,
    pub trust: Trust,
    pub created_at_ms: i64,
}

/// A card to make; on the default project's board without `project`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCreateParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default = "backlog")]
    pub column: CardColumn,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "normal")]
    pub priority: CardPriority,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub assignee: Option<Actor>,
    /// `YYYY-MM-DD`.
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub blocked_by: Vec<u64>,
}

/// A change to a card made from `version`; a field left out stays as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardEditParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub number: u64,
    pub version: u64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub priority: Option<CardPriority>,
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    #[serde(default)]
    pub assignee: Option<Set<Actor>>,
    #[serde(default)]
    pub due: Option<Set<String>>,
    #[serde(default)]
    pub blocked_by: Option<Vec<u64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardMoveParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub number: u64,
    pub version: u64,
    pub column: CardColumn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCommentParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub number: u64,
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn actors_and_new_values_read_one_way() {
        let edit: CardEditParams = serde_json::from_value(json!({
            "number": 61, "version": 2,
            "assignee": { "to": { "bot": "qa" } },
            "due": "clear",
        }))
        .expect("an edit");
        assert_eq!(edit.assignee, Some(Set::To(Actor::Bot("qa".into()))));
        assert_eq!(edit.due, Some(Set::Clear));
        assert_eq!(edit.title, None);
        assert_eq!(
            serde_json::to_value(Actor::You).expect("json"),
            json!("you")
        );
        for bad in [
            json!({ "number": 61, "version": 2, "assignee": "qa" }),
            json!({ "number": 61, "version": 2, "assignee": { "to": "qa" } }),
            json!({ "number": 61, "version": 2, "due": null, "by": "you" }),
            json!({ "number": 61, "assignee": "clear" }),
            json!({ "number": -1, "version": 2 }),
        ] {
            serde_json::from_value::<CardEditParams>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn nobody_writes_as_someone_else() {
        for bad in [
            json!({ "title": "x", "created_by": "you" }),
            json!({ "title": "x", "by": { "bot": "qa" } }),
        ] {
            serde_json::from_value::<CardCreateParams>(bad.clone()).expect_err(&bad.to_string());
        }
        for bad in [
            json!({ "number": 1, "text": "x", "author": "you" }),
            json!({ "number": 1, "text": "x", "trust": "you" }),
        ] {
            serde_json::from_value::<CardCommentParams>(bad.clone()).expect_err(&bad.to_string());
        }
    }
}
