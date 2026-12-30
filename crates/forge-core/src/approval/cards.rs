//! A change a bot would make to a card that's there (spec §8.4, §10.1), as
//! its ask shows it: a move, or an edit of what it says.
//!
//! What you OK is what the ask shows. Each of these holds all of it, with
//! the version of the card it was read from, so a change that would do
//! anything else by the time you answer is told by comparing the two.

use super::AskedWrite;
use crate::Slug;
use crate::board::columns::BoardColumn;
use crate::board::{self, BoardAction, Column, Priority, Who};
use serde::{Deserialize, Serialize};

/// A card as it is while a bot asks to change it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardAsked {
    pub number: i64,
    /// The version it was read at: never shown to a bot, nor to you.
    pub version: i64,
    /// The project whose board it's on.
    pub project: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    pub priority: Priority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<Who>,
    /// Written, at least in part, by a run that had read untrusted content
    /// (spec §16.1), what's said on it too where what starts reads that: a
    /// run it starts counts as having read it too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tainted: bool,
}

/// A card a bot would move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveAsk {
    pub card: CardAsked,
    /// The columns of its board as they are while it asks.
    pub from: BoardColumn,
    pub to: BoardColumn,
    /// The project whose board `to` is on, if it isn't the card's: it then
    /// goes there, to a column that acts as `from` does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<Slug>,
    /// The work it starts, now or once the cards it waits for are done.
    /// Always stored, also when it's none: a move that doesn't say isn't
    /// taken for one that starts nothing.
    pub starts: Vec<StartAsk>,
    /// The routines it sets off, whether or not the card has a bot. They
    /// decide no rule: you wrote them, and a bot's move sets them off as
    /// yours does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets_off: Vec<SetsOff>,
}

impl MoveAsk {
    /// Whether the move is yours, which a bot makes only for your own
    /// request (ADR 15, ADR 46): into the column that acts as Ready, even
    /// of a card with no bot, which starts none yet, or to Done, even with
    /// no card waiting for it.
    pub fn is_yours(&self) -> bool {
        self.to.acts_as == Column::Ready || self.finishes() || !self.starts.is_empty()
    }

    /// Whether it says that the card is done, which it wasn't.
    fn finishes(&self) -> bool {
        board::finishes(Some(self.from.acts_as), self.to.acts_as)
    }

    /// Whether its ask says what starts, even if that's nothing.
    pub fn says_what_starts(&self) -> bool {
        self.to.acts_as == Column::Ready || !self.starts.is_empty() || !self.sets_off.is_empty()
    }

    /// The rule that decides it: `ready_card` if it's yours, else
    /// `move_card`.
    pub fn action(&self) -> BoardAction {
        if self.is_yours() {
            BoardAction::ReadyCard
        } else {
            BoardAction::MoveCard
        }
    }

    /// Whether an ask of before ADR 46 stored it under `rule`: a move to
    /// Done that nothing waited for was `move_card`'s. It's read as what
    /// decides it now.
    pub(super) fn was_under(&self, rule: BoardAction) -> bool {
        rule == BoardAction::MoveCard && self.finishes() && self.starts.is_empty()
    }
}

/// A routine a bot's move would set off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetsOff {
    pub routine: Slug,
    /// What it starts, in words: `writer`, or ``the workflow `heal` ``.
    pub starts: String,
}

/// Work on a card that a bot's move would start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartAsk {
    /// The card that starts: the one moved, or one that waits for it.
    pub card: i64,
    pub title: String,
    /// The bot it's for.
    pub bot: Slug,
    /// What starts, in words: `workflow build-feature`, or `a run of
    /// developer`.
    pub starts: String,
    /// The cards it still waits for; none, and it starts at once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<i64>,
}

impl StartAsk {
    /// ` once #3 is done`, to follow what starts; nothing if it starts at
    /// once.
    pub fn once(&self) -> String {
        let after: Vec<String> = self.after.iter().map(|n| format!("#{n}")).collect();
        match after.as_slice() {
            [] => String::new(),
            [one] => format!(" once {one} is done"),
            all => format!(" once {} are done", all.join(" and ")),
        }
    }
}

/// A card a bot would edit: only what it would change of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditAsk {
    pub number: i64,
    /// The version it was read at, as in [`CardAsked`].
    pub version: i64,
    pub project: String,
    /// Its title as it is.
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<AskedWrite>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Was<Vec<String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Was<Priority>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<Was<Option<Who>>>,
}

impl EditAsk {
    /// The fields it changes, in words; none, and it changes nothing: every
    /// field it was given is so already.
    pub fn fields(&self) -> Vec<&'static str> {
        let all = [
            ("title", self.new_title.is_some()),
            ("description", self.description.is_some()),
            ("labels", self.labels.is_some()),
            ("priority", self.priority.is_some()),
            ("assignee", self.assignee.is_some()),
        ];
        let changed = all.into_iter().filter(|(_, changed)| *changed);
        changed.map(|(field, _)| field).collect()
    }

    /// Whether it changes what the card is about: what a card in Ready
    /// starts (spec §9.3).
    pub fn defines_work(&self) -> bool {
        self.new_title.is_some() || self.description.is_some() || self.assignee.is_some()
    }
}

/// A field's value as it is, and as it would be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Was<T> {
    pub was: T,
    pub now: T,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval::{AskTarget, Keep, PermissionAsk};
    use crate::diff::Change;
    use crate::redact::Redactor;
    use serde_json::{Value, json};

    fn bot(id: &str) -> Slug {
        Slug::new(id).expect("an id")
    }

    fn asked(tool: &str, target: AskTarget) -> PermissionAsk {
        let action = target.board_action().expect("a board action");
        PermissionAsk {
            tool: tool.into(),
            target,
            reason: Some("you asked for it".into()),
            keep: Keep::Rules(vec![format!("board.{action}")]),
        }
    }

    fn card() -> CardAsked {
        CardAsked {
            number: 4,
            version: 2,
            project: "app".into(),
            title: "Export CSV".into(),
            description: "GET /orders.csv".into(),
            labels: vec!["api".into()],
            priority: Priority::High,
            assignee: Some(Who::Bot(bot("developer"))),
            tainted: false,
        }
    }

    fn moving(to: impl Into<BoardColumn>, starts: Vec<StartAsk>) -> PermissionAsk {
        let ask = MoveAsk {
            card: card(),
            from: Column::Backlog.into(),
            to: to.into(),
            into: None,
            starts,
            sets_off: Vec::new(),
        };
        asked("move_card", AskTarget::Move(Box::new(ask)))
    }

    /// To the board of `pairing`, in the column it's in.
    fn moving_away() -> PermissionAsk {
        let mut ask = moving(Column::Backlog, Vec::new());
        if let AskTarget::Move(asked) = &mut ask.target {
            asked.into = Some(bot("pairing"));
        }
        ask
    }

    fn own(name: &str, acts_as: Column) -> BoardColumn {
        BoardColumn::new(name, None, acts_as).expect("a column")
    }

    fn editing() -> PermissionAsk {
        let ask = EditAsk {
            number: 4,
            version: 2,
            project: "app".into(),
            title: "Export CSV".into(),
            new_title: Some("Export orders as CSV".into()),
            description: Some(AskedWrite {
                new: true,
                change: Change::between("", "GET /orders.csv", &Redactor::default()),
                text: "GET /orders.csv".into(),
            }),
            labels: Some(Was {
                was: Vec::new(),
                now: vec!["api".into()],
            }),
            priority: Some(Was {
                was: Priority::Normal,
                now: Priority::High,
            }),
            assignee: Some(Was {
                was: Some(Who::You),
                now: None,
            }),
        };
        asked("edit_card", AskTarget::Edit(Box::new(ask)))
    }

    fn reads(stored: &Value) -> Result<PermissionAsk, String> {
        serde_json::from_value(stored.clone()).map_err(|e| e.to_string())
    }

    #[test]
    fn a_cards_move_and_edit_are_stored_whole_under_the_rule_that_decides_them() {
        let start = StartAsk {
            card: 4,
            title: "Export CSV".into(),
            bot: bot("developer"),
            starts: "a run of developer".into(),
            after: vec![3],
        };
        for (ask, rule) in [
            (moving(Column::Review, Vec::new()), "move_card"),
            (moving_away(), "move_card"),
            // That it's done is your word, whether or not a card waits.
            (moving(Column::Done, Vec::new()), "ready_card"),
            (moving(Column::Done, vec![start.clone()]), "ready_card"),
            (moving(Column::Ready, vec![start]), "ready_card"),
            // Into Ready with nobody to start: still `ready_card`'s.
            (moving(Column::Ready, Vec::new()), "ready_card"),
            // What a column acts as decides, not what it's called.
            (
                moving(own("Draft it", Column::Ready), Vec::new()),
                "ready_card",
            ),
            (
                moving(own("Ready soon", Column::Backlog), Vec::new()),
                "move_card",
            ),
            (editing(), "edit_card"),
        ] {
            let stored = serde_json::to_value(&ask).expect("stored");
            assert_eq!(stored["board"], rule, "{stored}");
            assert_eq!(reads(&stored).as_ref(), Ok(&ask), "{stored}");
        }
    }

    /// One that doesn't read would keep every other ask from being listed.
    /// It's under the rule that decides it now, so an answer to it lets
    /// nothing through that a new one wouldn't.
    #[test]
    fn a_move_to_done_asked_about_before_it_was_yours_reads_as_yours() {
        let ask = moving(Column::Done, Vec::new());
        let mut stored = serde_json::to_value(&ask).expect("stored");
        stored["board"] = json!("move_card");
        let read = reads(&stored).expect("an older ask");
        assert_eq!(read, ask);
        assert_eq!(read.target.board_action(), Some(BoardAction::ReadyCard));
        // One that starts a card was never `move_card`'s.
        let start = StartAsk {
            card: 5,
            title: "Import CSV".into(),
            bot: bot("developer"),
            starts: "a run of developer".into(),
            after: Vec::new(),
        };
        let mut starts = serde_json::to_value(moving(Column::Done, vec![start])).expect("stored");
        starts["board"] = json!("move_card");
        reads(&starts).expect_err("it starts work");
    }

    /// Under another rule, half said, or beside what another ask has, it's
    /// no ask at all.
    #[test]
    fn a_cards_stored_move_or_edit_reads_back_only_whole() {
        let moved = serde_json::to_value(moving(Column::Review, Vec::new())).expect("stored");
        let ready = serde_json::to_value(moving(Column::Ready, Vec::new())).expect("stored");
        let edited = serde_json::to_value(editing()).expect("stored");
        let with = |stored: &Value, field: &str, value: Value| {
            let mut stored = stored.clone();
            stored[field] = value;
            stored
        };
        let mut bad = vec![
            with(&moved, "board", json!("ready_card")),
            with(&moved, "board", json!("edit_card")),
            with(&moved, "board", Value::Null),
            with(&moved, "editing", edited["editing"].clone()),
            with(&edited, "board", json!("move_card")),
            json!({ "tool": "t", "board": "move_card", "rules": ["x"] }),
            json!({ "tool": "t", "board": "move_card", "card": 4, "rules": ["x"] }),
            json!({ "tool": "t", "board": "edit_card", "card": 4, "text": "x",
                "rules": ["x"] }),
        ];
        // A move into Ready under the rule for one that starts no work,
        // whatever that column is called.
        bad.push(with(&ready, "board", json!("move_card")));
        let named = moving(own("Draft it", Column::Ready), Vec::new());
        let named = serde_json::to_value(named).expect("stored");
        bad.push(with(&named, "board", json!("move_card")));
        // A column that isn't said whole, or that acts as another word than
        // its id is.
        for to in [
            json!("draft-it"),
            json!({ "id": "ready", "name": "Later", "as": "backlog" }),
        ] {
            let mut unsaid = moved.clone();
            unsaid["moving"]["to"] = to;
            bad.push(unsaid);
        }
        // A move that doesn't say what it starts, into Ready or not.
        for stored in [&moved, &ready] {
            let mut unsaid = stored.clone();
            let moving = unsaid["moving"].as_object_mut().expect("a move");
            moving.remove("starts").expect("what it starts");
            bad.push(unsaid);
        }
        // One that doesn't say whose card it is.
        let (mut moving, mut editing) = (moved.clone(), edited.clone());
        moving["moving"]["card"]["project"].take();
        editing["editing"]["project"].take();
        bad.extend([moving, editing]);
        let mut unknown = moved.clone();
        unknown["moving"]["due"] = json!("2026-12-24");
        bad.push(unknown);
        for stored in [&moved, &edited] {
            for (field, value) in [
                ("command", json!("ls")),
                ("path", json!("a")),
                ("title", json!("a")),
                ("description", json!("a")),
                ("card", json!(4)),
                ("text", json!("a")),
                ("server", json!("github")),
                ("cwd", json!("/p")),
                ("only_once", json!("why")),
            ] {
                bad.push(with(stored, field, value));
            }
        }
        for bad in bad {
            reads(&bad).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn only_a_title_a_description_or_an_assignee_changes_what_a_card_is_about() {
        let AskTarget::Edit(whole) = editing().target else {
            panic!("an edit");
        };
        assert!(whole.defines_work() && !whole.fields().is_empty());
        let rest = EditAsk {
            new_title: None,
            description: None,
            assignee: None,
            ..*whole
        };
        assert!(!rest.defines_work() && !rest.fields().is_empty());
        let nothing = EditAsk {
            labels: None,
            priority: None,
            ..rest
        };
        assert!(!nothing.defines_work() && nothing.fields().is_empty());
    }
}
