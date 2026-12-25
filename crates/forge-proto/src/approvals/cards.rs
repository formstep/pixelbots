//! A change a bot asks to make to a card that's there (spec §8.4, §10.1):
//! moving it to another column, or editing what it says.

use super::AskedWrite;
use crate::board::Actor;
use crate::columns::ColumnInfo;
use crate::status::{CardColumn, CardPriority};
use serde::{Deserialize, Serialize};

/// A card a bot would move (`move_card`), as the card is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveAsk {
    /// The card's number.
    pub card: u64,
    /// Its board: a project's, or the factory's own when `None`.
    #[serde(default)]
    pub project: Option<String>,
    /// Columns of its board, as the ask was made.
    pub from: ColumnInfo,
    pub to: ColumnInfo,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub labels: Vec<String>,
    pub priority: CardPriority,
    #[serde(default)]
    pub assignee: Option<Actor>,
    /// The work it starts, now or once the cards it waits for are done.
    /// Never left out, so a move that starts some never passes for one that
    /// starts none.
    pub starts: Vec<StartAsk>,
    /// The routines it sets off, whether or not the card has a bot.
    #[serde(default)]
    pub sets_off: Vec<SetsOff>,
    /// Whether a run that had read untrusted content wrote some of the
    /// card: shown as `!`.
    #[serde(default)]
    pub tainted: bool,
}

impl MoveAsk {
    /// Whether the move is yours, which a bot makes only for your own
    /// request: into Ready, even of a card with no bot, which starts none
    /// yet, or to Done, even with no card waiting for it. An OK that's kept
    /// keeps `ready_card` then, else `move_card`.
    pub fn is_yours(&self) -> bool {
        let finishes = self.to.acts_as == CardColumn::Done && self.from.acts_as != CardColumn::Done;
        self.to.acts_as == CardColumn::Ready || finishes || !self.starts.is_empty()
    }

    /// Whether its ask says what starts, even if that's nothing.
    pub fn says_what_starts(&self) -> bool {
        self.to.acts_as == CardColumn::Ready || !self.starts.is_empty() || !self.sets_off.is_empty()
    }
}

/// A routine a bot's move would set off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetsOff {
    /// Its name.
    pub routine: String,
    /// What it starts, in words: `writer`, or ``the workflow `heal` ``.
    pub starts: String,
}

/// Work on a card that a bot's move would start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartAsk {
    /// The card that starts, by number: the one moved, or one that waits
    /// for it.
    pub card: u64,
    pub title: String,
    /// The bot it's for.
    pub bot: String,
    /// What starts, in words: `workflow build-feature`, or `a run of
    /// developer`.
    pub starts: String,
    /// The cards it still waits for, by number; none, and it starts at once.
    #[serde(default)]
    pub after: Vec<u64>,
}

/// A card a bot would edit (`edit_card`): what it would change of it, and
/// nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditAsk {
    /// The card's number.
    pub card: u64,
    /// Like [`MoveAsk::project`].
    #[serde(default)]
    pub project: Option<String>,
    /// Its title as it is.
    pub title: String,
    #[serde(default)]
    pub new_title: Option<String>,
    /// What changes in its description, line by line; `proposal.get` has
    /// the whole new text.
    #[serde(default)]
    pub description: Option<AskedWrite>,
    #[serde(default)]
    pub labels: Option<Was<Vec<String>>>,
    #[serde(default)]
    pub priority: Option<Was<CardPriority>>,
    #[serde(default)]
    pub assignee: Option<Was<Option<Actor>>>,
}

/// A field as it is, and as it would be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Was<T> {
    pub was: T,
    pub now: T,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AskTarget;
    use crate::testing::{on_the_wire, refused};
    use serde_json::json;

    #[test]
    fn a_move_says_the_whole_card_and_what_it_starts() {
        let moved = MoveAsk {
            card: 61,
            project: Some("shop".into()),
            from: CardColumn::InProgress.into(),
            to: CardColumn::Done.into(),
            title: "Orders table".into(),
            description: "One row per order.".into(),
            labels: vec!["api".into()],
            priority: CardPriority::High,
            assignee: Some(Actor::You),
            starts: vec![StartAsk {
                card: 62,
                title: "Export CSV".into(),
                bot: "developer".into(),
                starts: "workflow build-feature".into(),
                after: vec![61],
            }],
            sets_off: vec![SetsOff {
                routine: "draft".into(),
                starts: "writer".into(),
            }],
            tainted: true,
        };
        let wire = json!({ "kind": "move",
            "card": 61, "project": "shop", "from": "in_progress", "to": "done",
            "title": "Orders table", "description": "One row per order.", "labels": ["api"],
            "priority": "high", "assignee": "you",
            "starts": [{ "card": 62, "title": "Export CSV", "bot": "developer",
                "starts": "workflow build-feature", "after": [61] }],
            "sets_off": [{ "routine": "draft", "starts": "writer" }],
            "tainted": true });
        on_the_wire(&AskTarget::Move(Box::new(moved)), &wire);
        // Whatever a client can't show, it doesn't pass over.
        let mut more = wire.clone();
        more["blocks"] = json!([63]);
        refused::<AskTarget>(more);
        let mut starts_more = wire.clone();
        starts_more["starts"][0]["merges"] = true.into();
        refused::<AskTarget>(starts_more);
        let mut unsaid = wire;
        let said = unsaid.as_object_mut().expect("a move");
        said.remove("starts").expect("what it starts");
        refused::<AskTarget>(unsaid);
    }

    #[test]
    fn an_edit_says_each_field_as_it_is_and_would_be() {
        let edited = EditAsk {
            card: 61,
            project: None,
            title: "Export CSV".into(),
            new_title: Some("Export orders".into()),
            description: None,
            labels: Some(Was {
                was: Vec::new(),
                now: vec!["api".into()],
            }),
            priority: None,
            assignee: Some(Was {
                was: Some(Actor::Bot("qa".into())),
                now: None,
            }),
        };
        let wire = json!({ "kind": "edit",
            "card": 61, "project": null, "title": "Export CSV", "new_title": "Export orders",
            "description": null, "labels": { "was": [], "now": ["api"] }, "priority": null,
            "assignee": { "was": { "bot": "qa" }, "now": null } });
        on_the_wire(&AskTarget::Edit(Box::new(edited)), &wire);
        let mut more = wire.clone();
        more["due"] = "2027-01-01".into();
        refused::<AskTarget>(more);
        let mut field_more = wire;
        field_more["labels"]["next"] = json!(["ui"]);
        refused::<AskTarget>(field_more);
    }
}
