//! A board's columns (spec §4.4, ADR 39): what each is called, and which
//! of the five [`Column`]s it acts as.
//!
//! Every rule reads only what a column acts as; a name or an id decides
//! nothing. [`Spot`] is where a card is, and [`Columns::shown`] the column
//! of its board it's then shown in.

mod line;

use super::Column;
use crate::Slug;
use crate::text::{Lines, unseen};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::LazyLock;

/// The most columns a board has: as many as show side by side on a common
/// terminal, 120 cells wide.
pub const MOST_COLUMNS: usize = 5;

/// The longest name of a column, in characters.
pub const LONGEST_NAME: usize = 16;

/// A column's id on its board: a [`Slug`], or one of the five words, which
/// `in_progress` is without being a slug.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ColumnId(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` can't be a column's id: use lowercase letters, digits and `-`, starting with a letter, \
     at most 63 characters"
)]
pub struct InvalidColumnId(pub String);

impl ColumnId {
    pub fn new(id: impl Into<String>) -> Result<Self, InvalidColumnId> {
        let id = id.into();
        if Column::parse(&id).is_some() || Slug::new(id.as_str()).is_ok() {
            Ok(Self(id))
        } else {
            Err(InvalidColumnId(id))
        }
    }

    /// The id a column called `name` gets: its words in lowercase with `-`
    /// between them, and `in_progress` for `In progress`. `None` where that
    /// isn't an id, or would leave a letter out: such a column needs its own.
    pub fn of_name(name: &str) -> Option<Self> {
        if name.chars().any(|c| c.is_alphanumeric() && !c.is_ascii()) {
            return None;
        }
        let name = name.to_ascii_lowercase();
        let words: Vec<&str> = name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        match Column::parse(&words.join("_")) {
            Some(column) => Some(column.into()),
            None => Self::new(words.join("-")).ok(),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Which of the five words it is, if it's one.
    pub fn word(&self) -> Option<Column> {
        Column::parse(&self.0)
    }
}

impl From<Column> for ColumnId {
    fn from(column: Column) -> Self {
        Self(column.as_str().into())
    }
}

impl TryFrom<String> for ColumnId {
    type Error = InvalidColumnId;
    fn try_from(id: String) -> Result<Self, Self::Error> {
        Self::new(id)
    }
}

impl From<ColumnId> for String {
    fn from(id: ColumnId) -> Self {
        id.0
    }
}

impl fmt::Display for ColumnId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One column of a board.
///
/// Written down, one of the five that a board has without columns of its
/// own is its word, `"ready"`, as an ask from before boards named theirs
/// has it; any other is all of it, `{"id", "name", "as"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Written", into = "Written")]
pub struct BoardColumn {
    /// What a card, `move_card` and a routine name it by.
    pub id: ColumnId,
    pub name: String,
    /// All that a rule reads.
    pub acts_as: Column,
}

impl BoardColumn {
    /// The column called `name`, with `id` or the one its name gives. Why
    /// it can't be one, otherwise.
    pub fn new(name: &str, id: Option<ColumnId>, acts_as: Column) -> Result<Self, String> {
        if name.trim().is_empty() {
            return Err("a column has no name".into());
        }
        if name.trim() != name || unseen(name, Lines::One).is_some() {
            return Err(format!(
                "the name {name:?} must be one line of plain text, with no space around it"
            ));
        }
        if name.chars().count() > LONGEST_NAME {
            return Err(format!(
                "the name `{name}` is longer than {LONGEST_NAME} characters"
            ));
        }
        let Some(id) = id.or_else(|| ColumnId::of_name(name)) else {
            return Err(format!(
                "`{name}` needs an id of its own, as in `{name}={acts_as}:its-id`: lowercase \
                 letters, digits and `-`, starting with a letter"
            ));
        };
        if let Some(word) = id.word()
            && word != acts_as
        {
            return Err(format!(
                "`{name}` has the id `{id}`, which always acts as `{word}`; give it another id"
            ));
        }
        if let Some(word) = ColumnId::of_name(name).and_then(|id| id.word())
            && word != acts_as
        {
            return Err(format!(
                "`{name}` is what a column that acts as `{word}` is called; give this one another \
                 name"
            ));
        }
        Ok(Self {
            id,
            name: name.into(),
            acts_as,
        })
    }
}

impl From<Column> for BoardColumn {
    fn from(column: Column) -> Self {
        Self {
            id: column.into(),
            name: column.name().into(),
            acts_as: column,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Written {
    Word(Column),
    Own(Own),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Own {
    id: ColumnId,
    name: String,
    #[serde(rename = "as")]
    acts_as: Column,
}

impl From<BoardColumn> for Written {
    fn from(column: BoardColumn) -> Self {
        if column == BoardColumn::from(column.acts_as) {
            return Self::Word(column.acts_as);
        }
        Self::Own(Own {
            id: column.id,
            name: column.name,
            acts_as: column.acts_as,
        })
    }
}

impl TryFrom<Written> for BoardColumn {
    type Error = String;
    fn try_from(column: Written) -> Result<Self, Self::Error> {
        match column {
            Written::Word(word) => Ok(word.into()),
            Written::Own(own) => Self::new(&own.name, Some(own.id), own.acts_as),
        }
    }
}

/// Where a card is: what its column acts as, and which column of its board
/// it was put in.
///
/// The five words are the ids of a board that doesn't name its own columns,
/// so a card in one of them has no [`id`](Self::id): one from before its
/// board had columns of its own reads the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    acts_as: Column,
    id: Option<ColumnId>,
}

impl Spot {
    pub fn new(acts_as: Column, id: Option<ColumnId>) -> Self {
        Self {
            acts_as,
            id: id.filter(|id| id.word() != Some(acts_as)),
        }
    }

    pub fn acts_as(&self) -> Column {
        self.acts_as
    }

    pub fn id(&self) -> Option<&ColumnId> {
        self.id.as_ref()
    }

    /// The column it names, whether its board still has it or not.
    fn named(&self) -> &str {
        self.id
            .as_ref()
            .map_or(self.acts_as.as_str(), ColumnId::as_str)
    }
}

impl From<Column> for Spot {
    fn from(column: Column) -> Self {
        Self::new(column, None)
    }
}

impl From<&BoardColumn> for Spot {
    fn from(column: &BoardColumn) -> Self {
        Self::new(column.acts_as, Some(column.id.clone()))
    }
}

/// A board's columns, left to right: at least one each as `backlog`,
/// `in_progress` and `done`, one as `ready`, no name or id twice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<BoardColumn>")]
pub struct Columns(Vec<BoardColumn>);

static FIVE: LazyLock<Columns> =
    LazyLock::new(|| Columns(Column::ALL.iter().map(|&column| column.into()).collect()));

impl Columns {
    /// The columns of a board that doesn't name its own.
    pub fn five() -> &'static Self {
        &FIVE
    }

    /// `columns` as a board's, or everything that keeps them from being one.
    pub fn new(columns: Vec<BoardColumn>) -> Result<Self, Vec<String>> {
        let mut wrong = Vec::new();
        if columns.len() > MOST_COLUMNS {
            wrong.push(format!(
                "has {} columns; the most is {MOST_COLUMNS}",
                columns.len()
            ));
        }
        for needed in [Column::Backlog, Column::InProgress, Column::Done] {
            if !columns.iter().any(|c| c.acts_as == needed) {
                wrong.push(format!("needs a column that acts as `{needed}`"));
            }
        }
        let ready = columns
            .iter()
            .filter(|c| c.acts_as == Column::Ready)
            .count();
        if ready != 1 {
            wrong.push(format!(
                "needs exactly one column that acts as `ready`, not {ready}"
            ));
        }
        for (at, column) in columns.iter().enumerate() {
            let before = &columns[..at];
            let called = |c: &BoardColumn| c.name.to_lowercase() == column.name.to_lowercase();
            if before.iter().any(called) {
                wrong.push(format!("has two columns called `{}`", column.name));
            } else if before.iter().any(|c| c.id == column.id) {
                wrong.push(format!("has two columns with the id `{}`", column.id));
            }
        }
        if wrong.is_empty() {
            Ok(Self(columns))
        } else {
            Err(wrong)
        }
    }

    pub fn iter(&self) -> std::slice::Iter<'_, BoardColumn> {
        self.0.iter()
    }

    pub fn get(&self, id: &str) -> Option<&BoardColumn> {
        self.iter().find(|c| c.id.as_str() == id)
    }

    /// Where Forge itself puts a card that should be in `acts_as`: the
    /// first such column. Only `review` may have none.
    pub fn first(&self, acts_as: Column) -> Option<&BoardColumn> {
        self.iter().find(|c| c.acts_as == acts_as)
    }

    /// The column a card at `place` is shown in: its own, or if the board
    /// has it no more, or it now acts as something else, the first one that
    /// acts as its own did. With no `review` left, the first `in_progress`
    /// one. The card stays as it is, so it's back when its column is.
    pub fn shown(&self, place: &Spot) -> &BoardColumn {
        self.get(place.named())
            .filter(|c| c.acts_as == place.acts_as)
            .or_else(|| self.first(place.acts_as))
            .or_else(|| self.first(Column::InProgress))
            .expect("a board has a column as in_progress")
    }

    /// The ids, as a refusal or a tool names them: `found, draft-it, sent`.
    pub fn ids(&self) -> String {
        let ids: Vec<&str> = self.iter().map(|c| c.id.as_str()).collect();
        ids.join(", ")
    }
}

impl TryFrom<Vec<BoardColumn>> for Columns {
    /// Everything that keeps them from being a board's.
    type Error = String;
    fn try_from(columns: Vec<BoardColumn>) -> Result<Self, Self::Error> {
        Self::new(columns).map_err(|wrong| format!("the board {}", wrong.join("; it ")))
    }
}

impl<'a> IntoIterator for &'a Columns {
    type Item = &'a BoardColumn;
    type IntoIter = std::slice::Iter<'a, BoardColumn>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn one_of_the_five_is_written_as_its_word_and_any_other_whole() {
        let ready = BoardColumn::from(Column::Ready);
        let own = BoardColumn::new("Draft it", None, Column::Ready).expect("a column");
        let renamed = BoardColumn::new("Draft it", Some(Column::Ready.into()), Column::Ready);
        for (column, written) in [
            (ready, json!("ready")),
            (
                own,
                json!({ "id": "draft-it", "name": "Draft it", "as": "ready" }),
            ),
            (
                renamed.expect("a column"),
                json!({ "id": "ready", "name": "Draft it", "as": "ready" }),
            ),
        ] {
            assert_eq!(serde_json::to_value(&column).expect("written"), written);
            let read: BoardColumn = serde_json::from_value(written).expect("read");
            assert_eq!(read, column);
        }
        for bad in [
            json!("draft-it"),
            json!({ "id": "draft-it", "name": "Draft it" }),
            json!({ "id": "draft-it", "name": "Draft it", "as": "ready", "starts": [] }),
            json!({ "id": "draft-it", "name": "Draft\nit", "as": "ready" }),
            // A word always acts as itself.
            json!({ "id": "done", "name": "Draft it", "as": "ready" }),
        ] {
            serde_json::from_value::<BoardColumn>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    fn column(name: &str, acts_as: Column) -> BoardColumn {
        BoardColumn::new(name, None, acts_as).expect(name)
    }

    fn id(id: &str) -> ColumnId {
        ColumnId::new(id).expect(id)
    }

    /// A board of prospects, `fourth` the one it can choose the kind of.
    fn prospects(fourth: BoardColumn) -> Vec<BoardColumn> {
        vec![
            column("Found", Column::Backlog),
            column("Draft it", Column::Ready),
            column("To send", Column::InProgress),
            fourth,
            BoardColumn::new("Declined", Some(id("closed")), Column::Done).expect("a column"),
        ]
    }

    fn sent() -> BoardColumn {
        column("Sent", Column::Review)
    }

    #[test]
    fn a_column_goes_by_its_name_as_a_slug_or_by_its_own_id() {
        for (name, expected) in [
            ("Found", Some("found")),
            ("Follow up", Some("follow-up")),
            ("Won / lost", Some("won-lost")),
            ("Backlog", Some("backlog")),
            ("In progress", Some("in_progress")),
            ("In-Progress", Some("in_progress")),
            // Leaving a letter out would make another word of it.
            ("Müşteri", None),
            ("顧客", None),
            ("2nd call", None),
            ("!?", None),
        ] {
            let given = ColumnId::of_name(name);
            assert_eq!(given.as_ref().map(ColumnId::as_str), expected, "{name}");
        }
        for wrong in ["", "Sent", "follow up", "in-", "in_review", "../x"] {
            assert!(ColumnId::new(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_column_that_couldnt_be_told_apart_or_drawn_is_refused_with_why() {
        for (name, own, acts_as, why) in [
            ("", None, Column::Done, "has no name"),
            ("  ", None, Column::Done, "has no name"),
            (" Sent", None, Column::Review, "no space around it"),
            ("Se\nnt", None, Column::Review, "one line of plain text"),
            (
                "Se\u{202E}nt",
                None,
                Column::Review,
                "one line of plain text",
            ),
            (
                "Waiting for a yes",
                None,
                Column::Review,
                "longer than 16 characters",
            ),
            ("顧客", None, Column::Done, "needs an id of its own"),
            // One of the five words is that column wherever it's read, so
            // it can't act as another: a bot would name `review` and put a
            // card in what starts its bot.
            ("Review", None, Column::Ready, "always acts as `review`"),
            (
                "Sent",
                Some("done"),
                Column::Review,
                "always acts as `done`",
            ),
            // An ask names the column, so its name can't say it's another.
            (
                "Done",
                Some("finish"),
                Column::Ready,
                "what a column that acts as `done` is called",
            ),
        ] {
            let refused = BoardColumn::new(name, own.map(id), acts_as).expect_err(name);
            assert!(refused.contains(why), "{name:?}: {refused}");
        }
        // 16 characters fit, and so does any script with an id of its own.
        assert_eq!(
            column("Waiting for them", Column::Review).id,
            id("waiting-for-them")
        );
        let customer = BoardColumn::new("顧客", Some(id("customer")), Column::Done);
        assert_eq!(customer.expect("a column").name, "顧客");
    }

    #[test]
    fn a_board_misses_nothing_forge_writes_to_and_has_one_way_to_start_a_bot() {
        let board = Columns::new(prospects(sent())).expect("a board");
        assert_eq!(board.ids(), "found, draft-it, to-send, sent, closed");
        let without = |gone: Column| {
            let mut columns = prospects(sent());
            columns.retain(|c| c.acts_as != gone);
            columns
        };
        let with = |more: &[(&str, Column)]| {
            let mut columns = prospects(sent());
            columns.extend(more.iter().map(|(name, acts_as)| column(name, *acts_as)));
            columns
        };
        for (columns, why) in [
            (vec![], "needs a column that acts as `backlog`"),
            (
                without(Column::Backlog),
                "needs a column that acts as `backlog`",
            ),
            (
                without(Column::InProgress),
                "needs a column that acts as `in_progress`",
            ),
            (without(Column::Done), "needs a column that acts as `done`"),
            (without(Column::Ready), "acts as `ready`, not 0"),
            (with(&[("Again", Column::Ready)]), "acts as `ready`, not 2"),
            (
                with(&[("Follow up", Column::Review)]),
                "has 6 columns; the most is 5",
            ),
            (
                with(&[("sent", Column::Review)]),
                "two columns called `sent`",
            ),
            (
                with(&[("Closed", Column::Done)]),
                "two columns with the id `closed`",
            ),
        ] {
            let refused = Columns::new(columns).expect_err(why).join("; ");
            assert!(refused.contains(why), "{refused}");
        }
        // Review is the one Forge can do without.
        let no_review = Columns::new(without(Column::Review)).expect("a board");
        assert_eq!(no_review.first(Column::Review), None);
        let five = Columns::five();
        let listed = Columns::new(five.iter().cloned().collect());
        assert_eq!(listed.as_ref(), Ok(five), "the five could be listed");
    }

    /// As the store and the wire keep them.
    #[test]
    fn columns_that_were_written_down_are_checked_as_they_are_read() {
        let board = Columns::new(prospects(sent())).expect("a board");
        for columns in [&board, Columns::five()] {
            let written = serde_json::to_value(columns).expect("written");
            let read: Columns = serde_json::from_value(written).expect("read");
            assert_eq!(&read, columns);
        }
        let refused = serde_json::from_value::<Columns>(json!(["ready", "done"]));
        let why = refused.expect_err("no backlog").to_string();
        for missing in ["`backlog`", "`in_progress`"] {
            assert!(why.contains(&format!("acts as {missing}")), "{why}");
        }
    }

    #[test]
    fn a_card_is_shown_in_its_column_or_the_first_that_acts_the_same() {
        let customer = column("Customer", Column::Done);
        let columns = Columns::new(prospects(customer)).expect("a board");
        let shown = |acts_as, id: Option<&str>| {
            let place = Spot::new(acts_as, id.map(|id| ColumnId::new(id).expect(id)));
            columns.shown(&place).id.as_str().to_string()
        };
        assert_eq!(shown(Column::Done, Some("closed")), "closed");
        // Its column is gone, or was one of the five.
        assert_eq!(shown(Column::Done, Some("won")), "customer");
        assert_eq!(shown(Column::Done, None), "customer");
        // None acts as review, which is the most like being worked on.
        assert_eq!(shown(Column::Review, Some("sent")), "to-send");
        // Its column now acts as something else: the card doesn't.
        assert_eq!(shown(Column::InProgress, Some("draft-it")), "to-send");
        assert_eq!(shown(Column::Backlog, Some("draft-it")), "found");

        let five = Columns::five();
        for &column in Column::ALL {
            assert_eq!(five.shown(&column.into()).id, column.into());
            // Its board named its own columns once, and no longer does.
            let once = Spot::new(column, Some(id("once")));
            assert_eq!(five.shown(&once).acts_as, column);
        }
    }

    /// Whatever a change to the file does, a card is never shown where it
    /// would start its bot, or where it would be done, unless it's there.
    #[test]
    fn no_change_to_the_columns_shows_a_card_as_ready_or_done_that_isnt() {
        let customer = column("Customer", Column::Done);
        for columns in [prospects(sent()), prospects(customer)] {
            let columns = Columns::new(columns).expect("a board");
            for &acts_as in Column::ALL {
                for id in ["draft-it", "customer", "sent", "gone", "ready", "done"] {
                    let place = Spot::new(acts_as, Some(ColumnId::new(id).expect(id)));
                    let shown = columns.shown(&place).acts_as;
                    let moved_on = acts_as == Column::Review && shown == Column::InProgress;
                    assert!(shown == acts_as || moved_on, "{acts_as} {id}: {shown}");
                }
            }
        }
        let five = Columns::five().shown(&Spot::new(Column::Review, None));
        assert_eq!(five.acts_as, Column::Review);
    }

    #[test]
    fn one_of_the_five_words_is_no_id_of_its_own() {
        assert_eq!(
            Spot::new(Column::Done, Some(Column::Done.into())),
            Column::Done.into()
        );
        let sent = Spot::from(&column("Sent", Column::Review));
        assert_eq!(sent.id().map(ColumnId::as_str), Some("sent"));
        assert_ne!(sent, Column::Review.into());
    }
}
