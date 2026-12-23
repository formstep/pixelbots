//! The board's params and results (spec §10.1): `board.show`,
//! `board.list` and the `card.*` methods.
//!
//! Who made a change is never a param: forged knows it from the caller, so
//! a client can't write as a bot or as you.

use crate::events::EventRecord;
use crate::status::{CardColumn, CardPriority, RunStatus, Trust, WaitReason};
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
    /// The newest run the card started, if any (spec §10.1): while it
    /// goes, the card doesn't start another; once it ends, the card stays
    /// where it is and shows how it ended.
    #[serde(default)]
    pub run: Option<CardRun>,
    /// The cards it waits for that aren't done yet: in Ready, it starts
    /// once they are.
    #[serde(default)]
    pub waits_for: Vec<u64>,
    /// The workflow it starts in Ready, if you named one; else the
    /// factory's workflow for cards, or one run of its bot (spec §10.1).
    #[serde(default)]
    pub workflow: Option<String>,
    /// The newest workflow run it started, if any: while it goes, the card
    /// doesn't start another.
    #[serde(default)]
    pub workflow_run: Option<CardWorkflowRun>,
}

/// A workflow run a card started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardWorkflowRun {
    pub number: u64,
    pub workflow: String,
    pub status: crate::WorkflowStatus,
    /// Paused because you paused it, not because a step asks you.
    #[serde(default)]
    pub you_paused: bool,
}

/// A run a card started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardRun {
    pub number: u64,
    pub bot: String,
    pub status: RunStatus,
    /// Why it waits, when it does.
    #[serde(default)]
    pub wait_reason: Option<WaitReason>,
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
    /// Who wrote its description: the bot, if any of it may be a bot's.
    /// `None` only from a forged before protocol 19, which doesn't say: its
    /// bots change no cards, so it's the card's maker.
    #[serde(default)]
    pub description_by: Option<Actor>,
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

/// `card.comment`'s answer: the comment, and the runs its `@bot`s started
/// (spec §6.2), each in its bot's chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommentResult {
    pub comment: CommentInfo,
    #[serde(default)]
    pub runs: Vec<crate::RunSummary>,
    /// `@mentions` that start nobody: not a bot, or `@all`, which needs a
    /// channel.
    #[serde(default)]
    pub unknown_mentions: Vec<String>,
}

/// A card to make; on the default project's board without `project`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The workflow it starts in Ready: one whose `input` is `card`.
    #[serde(default)]
    pub workflow: Option<Set<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardMoveParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub number: u64,
    pub version: u64,
    pub column: CardColumn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCommentParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub number: u64,
    pub text: String,
}

/// `card.search`: the cards whose title, description, a label or one of
/// whose comments contains `text`, ignoring case; newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardSearchParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// Taken as it's written: `%` or `_` is that character, nothing more.
    pub text: String,
    /// Only that project's board; every board without.
    #[serde(default)]
    pub project: Option<String>,
}

/// One board of `board.list`, and how many cards it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSummary {
    /// The project whose board it is; `None`: the factory's own.
    #[serde(default)]
    pub project: Option<String>,
    /// Whether the project is linked on this Mac (the factory's own board
    /// always is): a project that isn't keeps its cards.
    pub linked: bool,
    pub cards: ColumnCounts,
}

/// How many cards a board holds in each column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnCounts {
    pub backlog: u64,
    pub ready: u64,
    pub in_progress: u64,
    pub review: u64,
    pub done: u64,
}

impl ColumnCounts {
    /// How many cards are in `column`.
    pub fn get(self, column: CardColumn) -> u64 {
        match column {
            CardColumn::Backlog => self.backlog,
            CardColumn::Ready => self.ready,
            CardColumn::InProgress => self.in_progress,
            CardColumn::Review => self.review,
            CardColumn::Done => self.done,
        }
    }

    /// Count `cards` more in `column`.
    pub fn add(&mut self, column: CardColumn, cards: u64) {
        let slot = match column {
            CardColumn::Backlog => &mut self.backlog,
            CardColumn::Ready => &mut self.ready,
            CardColumn::InProgress => &mut self.in_progress,
            CardColumn::Review => &mut self.review,
            CardColumn::Done => &mut self.done,
        };
        *slot = slot.saturating_add(cards);
    }

    /// How many cards there are in all.
    pub fn total(self) -> u64 {
        CardColumn::ALL
            .iter()
            .fold(0, |sum, c| sum.saturating_add(self.get(*c)))
    }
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
    fn a_card_from_before_runs_reads_with_none_and_a_run_names_its_status() {
        let card = json!({
            "number": 61, "project": null, "column": "ready", "title": "x",
            "description": "", "priority": "normal", "labels": [], "assignee": null,
            "due": null, "blocked_by": [60], "version": 1, "created_by": "you",
            "created_at_ms": 0, "updated_at_ms": 0,
        });
        let old: CardInfo = serde_json::from_value(card.clone()).expect("a card");
        assert_eq!((old.run, old.waits_for), (None, Vec::new()));
        let mut started = card.clone();
        started["run"] = json!({ "number": 152, "bot": "developer", "status": "running" });
        started["waits_for"] = json!([60]);
        let started: CardInfo = serde_json::from_value(started).expect("a started card");
        assert_eq!(
            started.run,
            Some(CardRun {
                number: 152,
                bot: "developer".into(),
                status: RunStatus::Running,
                wait_reason: None
            })
        );
        for bad in [
            json!({ "number": 152, "bot": "developer", "status": "going" }),
            json!({ "number": -1, "bot": "developer", "status": "running" }),
            json!({ "number": 152, "status": "running" }),
        ] {
            let mut wrong = card.clone();
            wrong["run"] = bad.clone();
            serde_json::from_value::<CardInfo>(wrong).expect_err(&bad.to_string());
        }
    }

    /// A client still opens a card of a forged from before protocol 19
    /// ([`crate::OLDEST_FORGED`]).
    #[test]
    fn an_open_card_says_who_described_it_and_one_from_before_reads_without() {
        let shown = json!({
            "card": {
                "number": 61, "project": null, "column": "ready", "title": "x",
                "description": "", "priority": "normal", "labels": [], "assignee": null,
                "due": null, "blocked_by": [], "version": 2, "created_by": "you",
                "created_at_ms": 0, "updated_at_ms": 0,
            },
            "comments": [], "activity": [],
        });
        let old: CardDetail = serde_json::from_value(shown.clone()).expect("a card from before");
        assert_eq!(old.description_by, None);
        let mut said = shown;
        said["description_by"] = json!({ "bot": "lead" });
        let said: CardDetail = serde_json::from_value(said).expect("a card");
        assert_eq!(said.description_by, Some(Actor::Bot("lead".into())));
    }

    #[test]
    fn a_move_names_a_column_of_the_five() {
        for column in ["doing", "Ready", "in progress", "", "archive"] {
            let bad = json!({ "number": 1, "version": 1, "column": column });
            serde_json::from_value::<CardMoveParams>(bad.clone()).expect_err(&bad.to_string());
        }
        for bad in [
            json!({ "number": 1, "column": "done" }),
            json!({ "number": 1, "version": 1 }),
            json!({ "number": 1, "version": 1, "column": "done", "by": "forge" }),
        ] {
            serde_json::from_value::<CardMoveParams>(bad.clone()).expect_err(&bad.to_string());
        }
        let create = json!({ "title": "x", "column": "doing" });
        serde_json::from_value::<CardCreateParams>(create).expect_err("an unknown column");
    }

    #[test]
    fn a_search_names_its_text_and_nothing_else() {
        let search: CardSearchParams =
            serde_json::from_value(json!({ "text": "50%_off" })).expect("a search");
        assert_eq!((search.factory, search.project), (None, None));
        let full = CardSearchParams {
            factory: Some("acme".into()),
            text: "csv".into(),
            project: Some("shop".into()),
        };
        let wire = serde_json::to_value(&full).expect("json");
        assert_eq!(
            wire,
            json!({ "factory": "acme", "text": "csv", "project": "shop" })
        );
        assert_eq!(
            serde_json::from_value::<CardSearchParams>(wire).expect("read back"),
            full
        );
        for bad in [
            json!({}),
            json!({ "project": "shop" }),
            json!({ "text": 7 }),
            json!({ "text": "csv", "limit": 500 }),
            json!({ "text": "csv", "column": "done" }),
        ] {
            serde_json::from_value::<CardSearchParams>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_board_counts_its_cards_column_by_column() {
        let mut cards = ColumnCounts::default();
        cards.add(CardColumn::InProgress, 2);
        cards.add(CardColumn::Done, 3);
        cards.add(CardColumn::InProgress, 1);
        let board = BoardSummary {
            project: Some("shop".into()),
            linked: false,
            cards,
        };
        let wire = serde_json::to_value(&board).expect("json");
        assert_eq!(
            wire,
            json!({
                "project": "shop", "linked": false,
                "cards": { "backlog": 0, "ready": 0, "in_progress": 3, "review": 0, "done": 3 },
            })
        );
        let back: BoardSummary = serde_json::from_value(wire).expect("read back");
        assert_eq!(back, board);
        let counted: Vec<u64> = CardColumn::ALL.iter().map(|c| cards.get(*c)).collect();
        assert_eq!((counted, cards.total()), (vec![0, 0, 3, 0, 3], 6));
        let partial = json!({ "project": null, "linked": true, "cards": { "backlog": 1 } });
        serde_json::from_value::<BoardSummary>(partial).expect_err("every column is counted");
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
