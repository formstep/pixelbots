//! The board's params and results (spec §10.1): `board.show`,
//! `board.list` and the `card.*` methods.
//!
//! Who made a change is never a param: forged knows it from the caller, so
//! a client can't write as a bot or as you.

use crate::approvals::FilesChanged;
use crate::arrivals::CardComing;
use crate::columns::{BoardColumn, ColumnInfo};
use crate::events::EventRecord;
use crate::status::{CardColumn, CardPriority, RunStatus, Standing, WaitReason};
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

fn normal() -> CardPriority {
    CardPriority::Normal
}

/// What names every project at once, where one could be named: no project
/// is called so.
pub const ALL: &str = "all";

/// A project's board; the main project's without `project`. [`ALL`] is one
/// board with every project's cards.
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
    /// The project whose board it is, or [`ALL`].
    pub project: String,
    /// Its columns, left to right; the five for [`ALL`], each with what it
    /// starts in every project.
    pub columns: Vec<BoardColumn>,
    /// Column by column, each in its order. On the board of [`ALL`] a
    /// card's `place` is the one of the five that its own column acts as,
    /// with what its own starts.
    pub cards: Vec<CardInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardInfo {
    pub number: u64,
    pub project: String,
    /// What the column it's in acts as, which says what it does there.
    pub column: CardColumn,
    /// The column of its board it's shown in ([`CardInfo::place`]). `None`:
    /// the one of the five that `column` is.
    #[serde(default)]
    pub place: Option<BoardColumn>,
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
    /// How it stands, if there's more to say than its column does. It's its
    /// workflow run's or its newest run's where one of them stands so, or
    /// else an older run's that asks you.
    #[serde(default)]
    pub standing: Option<Standing>,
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
    /// Its work comes in now, on your yes: the card stays where it is until
    /// that's in, and starts nothing.
    #[serde(default)]
    pub coming: Option<CardComing>,
    /// It's in Ready and can't start: your checkout, this folder, is on no
    /// branch. It starts once it's on one.
    #[serde(default)]
    pub on_no_branch: Option<String>,
}

impl CardInfo {
    /// The column of its board it's shown in: its own, or the one that
    /// stands in for it once the board has it no more.
    pub fn place(&self) -> BoardColumn {
        self.place.clone().unwrap_or_else(|| self.column.into())
    }

    /// The id of that column.
    pub fn column_id(&self) -> &str {
        let place = self.place.as_ref();
        place.map_or(self.column.as_str(), |place| &place.column.id)
    }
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
    pub standing: Standing,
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
    pub standing: Standing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub number: u64,
}

/// A card with its activity, oldest first. What's written on it is read as
/// a project's messages are, with `channel.history` of `#62`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardDetail {
    pub card: CardInfo,
    /// Who wrote its description: the bot, if any of it may be a bot's.
    pub description_by: Actor,
    /// A run that had read untrusted content by then wrote its title or its
    /// description (spec §16.1). It stays so whoever changes them since.
    #[serde(default)]
    pub tainted: bool,
    /// The columns of its board, whose ids its activity names.
    #[serde(default)]
    pub columns: Vec<ColumnInfo>,
    pub activity: Vec<EventRecord>,
    /// Where its work is; `None` before it begins.
    #[serde(default)]
    pub works: Option<CardWorks>,
}

/// Where a card's work is. On the wire: `{"copy": …}` or `{"checkout": …}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardWorks {
    /// It hasn't begun, and gets a copy as it does.
    GetsCopy(CopyToCome),
    /// In a copy of the repository that's the card's own.
    Copy(CardCopy),
    /// In your checkout.
    Checkout {
        folder: String,
        /// Why it has no copy, in Forge's words: `it uses Git LFS`.
        why: String,
    },
}

/// The copy a card gets as it starts, as it would be now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyToCome {
    /// The branch it begins at and goes back to: `main`.
    pub onto: String,
    /// How many files you have changed and not committed: they won't be in
    /// it.
    #[serde(default)]
    pub left_out: u32,
    /// The names of what Git ignores that it's given all the same.
    #[serde(default)]
    pub brings: Vec<String>,
}

/// A card's copy of the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardCopy {
    /// Its branch, which stays when the copy goes: `forge/card-80`.
    pub branch: String,
    /// The branch it began at: `main`.
    pub onto: String,
    /// Its folder; `None` while it's removed. It's made again from its
    /// branch when work goes on.
    #[serde(default)]
    pub folder: Option<String>,
    /// How much its branch had changed when a run last ended there; `None`
    /// if it isn't known.
    #[serde(default)]
    pub changed: Option<FilesChanged>,
    /// How many files you had changed and not committed when it was made:
    /// they aren't in it.
    #[serde(default)]
    pub left_out: u32,
    /// The first few of them, by their paths in the repository.
    #[serde(default)]
    pub left_out_names: Vec<String>,
    /// Why what the last run left there isn't committed, if it isn't.
    #[serde(default)]
    pub not_committed: Option<String>,
    /// The names of what Git ignores that it was given all the same.
    #[serde(default)]
    pub brings: Vec<String>,
    /// Its work is in the branch it began at.
    #[serde(default)]
    pub is_in: bool,
    /// The commit it came in as; `None` too if the branch had it already.
    #[serde(default)]
    pub merged: Option<String>,
    /// A pull request brings it in, and Forge merges nothing.
    #[serde(default)]
    pub by_pull_request: bool,
}

/// A card to make; on the main project's board without `project`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCreateParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    /// The column's id; without, the board's first that acts as backlog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<String>,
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
    /// The id of a column of the card's board.
    pub column: String,
}

/// `card.search`: the cards whose title, description, a label or what you or
/// a bot said on them contains `text`, ignoring case; newest first.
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

/// One board of `board.list`, and the cards it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSummary {
    /// The project whose board it is.
    pub project: String,
    /// How many cards each of its columns holds, left to right.
    pub cards: Vec<ColumnCount>,
    /// The numbers of its cards, so one named in a chat is found on
    /// whichever board it is.
    pub numbers: Vec<u64>,
}

impl BoardSummary {
    /// How many cards there are in all.
    pub fn total(&self) -> u64 {
        let each = self.cards.iter();
        each.fold(0, |sum, count| sum.saturating_add(count.cards))
    }
}

/// How many cards a column holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnCount {
    pub column: ColumnInfo,
    pub cards: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read};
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
            "number": 61, "project": "shop", "column": "ready", "title": "x",
            "description": "", "priority": "normal", "labels": [], "assignee": null,
            "due": null, "blocked_by": [60], "version": 1, "created_by": "you",
            "created_at_ms": 0, "updated_at_ms": 0,
        });
        let old: CardInfo = serde_json::from_value(card.clone()).expect("a card");
        assert_eq!((old.run, old.waits_for), (None, Vec::new()));
        assert_eq!(old.standing, None);
        let mut started = card.clone();
        started["run"] = json!({ "number": 152, "bot": "developer", "status": "running",
            "standing": "working" });
        started["waits_for"] = json!([60]);
        let started: CardInfo = serde_json::from_value(started).expect("a started card");
        assert_eq!(
            started.run,
            Some(CardRun {
                number: 152,
                bot: "developer".into(),
                status: RunStatus::Running,
                wait_reason: None,
                standing: Standing::Working,
            })
        );
        for bad in [
            json!({ "number": 152, "bot": "developer", "status": "going",
                "standing": "working" }),
            json!({ "number": -1, "bot": "developer", "status": "running",
                "standing": "working" }),
            json!({ "number": 152, "status": "running", "standing": "working" }),
            json!({ "number": 152, "bot": "developer", "status": "running" }),
        ] {
            let mut wrong = card.clone();
            wrong["run"] = bad.clone();
            serde_json::from_value::<CardInfo>(wrong).expect_err(&bad.to_string());
        }
    }

    /// The mark goes by this one name: under another it would read as clean,
    /// as a forged from before it does.
    #[test]
    fn an_open_card_says_whether_a_tainted_run_wrote_it() {
        let card = json!({
            "number": 61, "project": "shop", "column": "ready", "place": null, "title": "x",
            "description": "y", "priority": "normal", "labels": [], "assignee": null,
            "due": null, "blocked_by": [], "version": 2, "created_by": "you",
            "created_at_ms": 0, "updated_at_ms": 0, "standing": null, "run": null,
            "waits_for": [], "workflow": null, "workflow_run": null, "coming": null,
            "on_no_branch": null,
        });
        let detail = CardDetail {
            card: read(card.clone()),
            description_by: Actor::Bot("lead".into()),
            tainted: true,
            columns: Vec::new(),
            activity: Vec::new(),
            works: None,
        };
        let mut wire = json!({
            "card": card, "description_by": { "bot": "lead" }, "tainted": true,
            "columns": [], "activity": [], "works": null,
        });
        on_the_wire(&detail, &wire);
        wire.as_object_mut().expect("its fields").remove("tainted");
        let before = CardDetail {
            tainted: false,
            ..detail
        };
        assert_eq!(read::<CardDetail>(wire), before);
    }

    #[test]
    fn where_a_card_works_reads_one_way() {
        let copy = CardWorks::Copy(CardCopy {
            branch: "forge/card-80".into(),
            onto: "main".into(),
            folder: Some("/data/card-80".into()),
            changed: Some(FilesChanged {
                files: 3,
                added: 156,
                removed: 5,
            }),
            left_out: 1,
            left_out_names: vec!["a.rs".into()],
            not_committed: None,
            brings: vec![".env".into()],
            is_in: true,
            merged: Some("3f6f845".into()),
            by_pull_request: false,
        });
        let to_come = CardWorks::GetsCopy(CopyToCome {
            onto: "main".into(),
            left_out: 2,
            brings: Vec::new(),
        });
        on_the_wire(
            &to_come,
            &json!({ "gets_copy": { "onto": "main", "left_out": 2, "brings": [] } }),
        );
        on_the_wire(
            &copy,
            &json!({ "copy": { "branch": "forge/card-80", "onto": "main",
                "folder": "/data/card-80",
                "changed": { "files": 3, "added": 156, "removed": 5 },
                "left_out": 1, "left_out_names": ["a.rs"], "not_committed": null,
                "brings": [".env"], "is_in": true, "merged": "3f6f845",
                "by_pull_request": false } }),
        );
        let checkout = CardWorks::Checkout {
            folder: "/shop".into(),
            why: "it uses Git LFS".into(),
        };
        on_the_wire(
            &checkout,
            &json!({ "checkout": { "folder": "/shop", "why": "it uses Git LFS" } }),
        );
    }

    /// Which columns there are is the board's to say, so forged refuses an
    /// unknown one.
    #[test]
    fn a_move_names_a_card_its_version_and_a_column() {
        for bad in [
            json!({ "number": 1, "column": "done" }),
            json!({ "number": 1, "version": 1 }),
            json!({ "number": 1, "version": 1, "column": null }),
            json!({ "number": 1, "version": 1, "column": "done", "by": "forge" }),
        ] {
            serde_json::from_value::<CardMoveParams>(bad.clone()).expect_err(&bad.to_string());
        }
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
        let count = |column: ColumnInfo, cards| ColumnCount { column, cards };
        let sent = ColumnInfo {
            id: "sent".into(),
            name: "Sent".into(),
            acts_as: CardColumn::Review,
        };
        let board = BoardSummary {
            project: "shop".into(),
            cards: vec![count(CardColumn::Ready.into(), 3), count(sent, 2)],
            numbers: vec![4, 7, 8, 9, 12],
        };
        assert_eq!(board.total(), 5);
        on_the_wire(
            &board,
            &json!({
                "project": "shop",
                "cards": [
                    { "column": "ready", "cards": 3 },
                    { "column": { "id": "sent", "name": "Sent", "as": "review" }, "cards": 2 },
                ],
                "numbers": [4, 7, 8, 9, 12],
            }),
        );
    }
}
