//! A board's columns (spec §4.4, §10.1): which each is, what it's called and
//! which of the five [`CardColumn`]s it acts as.

use crate::status::CardColumn;
use serde::{Deserialize, Serialize};

/// A column of a board. Everything Forge does with a card goes by what its
/// column acts as; the id is what `card.move` takes, and the name is shown.
///
/// On the wire one of the five that a board has without columns of its own
/// is its word, `"ready"`; any other is
/// `{"id": "draft-it", "name": "Draft it", "as": "ready"}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "OnTheWire", into = "OnTheWire")]
pub struct ColumnInfo {
    pub id: String,
    pub name: String,
    pub acts_as: CardColumn,
}

impl From<CardColumn> for ColumnInfo {
    fn from(column: CardColumn) -> Self {
        let name = match column {
            CardColumn::Backlog => "Backlog",
            CardColumn::Ready => "Ready",
            CardColumn::InProgress => "In progress",
            CardColumn::Review => "Review",
            CardColumn::Done => "Done",
        };
        Self {
            id: column.as_str().into(),
            name: name.into(),
            acts_as: column,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum OnTheWire {
    Word(CardColumn),
    Own(Own),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Own {
    id: String,
    name: String,
    #[serde(rename = "as")]
    acts_as: CardColumn,
}

impl From<OnTheWire> for ColumnInfo {
    fn from(column: OnTheWire) -> Self {
        match column {
            OnTheWire::Word(word) => word.into(),
            OnTheWire::Own(own) => Self {
                id: own.id,
                name: own.name,
                acts_as: own.acts_as,
            },
        }
    }
}

impl From<ColumnInfo> for OnTheWire {
    fn from(column: ColumnInfo) -> Self {
        if column == ColumnInfo::from(column.acts_as) {
            return Self::Word(column.acts_as);
        }
        Self::Own(Own {
            id: column.id,
            name: column.name,
            acts_as: column.acts_as,
        })
    }
}

/// A column as its board shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardColumn {
    pub column: ColumnInfo,
    /// What a card that comes into it starts.
    pub starts: Vec<Starts>,
    /// The routines that wait for a card here and are off, by name: they
    /// start nothing until you switch them on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}

/// What a card that comes into a column starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Starts {
    /// The bot it's assigned to; one without waits for you to assign it.
    ItsBot,
    /// This bot, by a routine that's on.
    Bot(String),
    /// This workflow, by a routine that's on.
    Workflow(String),
}

/// The column of a board that doesn't name its own.
impl From<CardColumn> for BoardColumn {
    fn from(column: CardColumn) -> Self {
        let starts = match column {
            CardColumn::Ready => vec![Starts::ItsBot],
            CardColumn::Backlog
            | CardColumn::InProgress
            | CardColumn::Review
            | CardColumn::Done => Vec::new(),
        };
        Self {
            column: column.into(),
            starts,
            off: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use serde_json::json;

    #[test]
    fn a_column_says_what_it_starts() {
        let ready = BoardColumn {
            starts: vec![
                Starts::ItsBot,
                Starts::Bot("writer".into()),
                Starts::Workflow("feature".into()),
            ],
            off: vec!["draft-prospects".into()],
            ..CardColumn::Ready.into()
        };
        on_the_wire(
            &ready,
            &json!({
                "column": "ready",
                "starts": ["its_bot", { "bot": "writer" }, { "workflow": "feature" }],
                "off": ["draft-prospects"],
            }),
        );
        for bad in [
            json!({ "column": "ready" }),
            json!({ "column": "ready", "starts": ["writer"] }),
        ] {
            refused::<BoardColumn>(bad);
        }
    }

    #[test]
    fn one_of_the_five_is_its_word_and_any_other_says_all_of_itself() {
        on_the_wire(
            &ColumnInfo::from(CardColumn::InProgress),
            &json!("in_progress"),
        );
        let own = |id: &str, name: &str, acts_as| ColumnInfo {
            id: id.into(),
            name: name.into(),
            acts_as,
        };
        on_the_wire(
            &own("draft-it", "Draft it", CardColumn::Ready),
            &json!({ "id": "draft-it", "name": "Draft it", "as": "ready" }),
        );
        // Called something else, or acting as something else.
        on_the_wire(
            &own("ready", "Draft it", CardColumn::Ready),
            &json!({ "id": "ready", "name": "Draft it", "as": "ready" }),
        );
        for bad in [
            json!("draft-it"),
            json!({ "id": "draft-it", "name": "Draft it" }),
            json!({ "id": "draft-it", "name": "Draft it", "as": "draft-it" }),
            json!({ "id": "x", "name": "X", "as": "ready", "starts": "all" }),
        ] {
            refused::<ColumnInfo>(bad);
        }
    }
}
