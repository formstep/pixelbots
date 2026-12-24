//! `boards.toml`: the boards that name their own columns (spec §4.4, ADR
//! 39), and the checks loading makes on them. What the columns of one must
//! be is [`Columns`]'s to say.

use super::load::Issues;
use super::schema::BoardsToml;
use crate::board::columns::{BoardColumn, Columns};
use crate::ids::Slug;
use serde::Serialize;

const FILE: &str = "boards.toml";

/// A board with columns of its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Board {
    /// The factory's own board if none.
    pub project: Option<Slug>,
    pub columns: Columns,
}

impl Board {
    /// The columns of `project`'s board, or of the factory's own if none:
    /// those `boards` lists for it, or the five.
    pub(super) fn columns_of<'a>(boards: &'a [Self], project: Option<&str>) -> &'a Columns {
        boards
            .iter()
            .find(|board| board.project.as_ref().map(Slug::as_str) == project)
            .map_or(Columns::five(), |board| &board.columns)
    }
}

/// The boards `file` lists; one with any issue isn't one (its issues are
/// recorded).
pub(super) fn check_boards(file: BoardsToml, issues: &mut Issues) -> Vec<Board> {
    let mut boards = Vec::<Board>::new();
    let mut seen = Vec::<Option<Slug>>::new();
    for board in file.boards {
        let project = board.project;
        let called = project.as_ref().map_or_else(
            || "the factory's own board".to_string(),
            |project| format!("the board of `{project}`"),
        );
        if seen.contains(&project) {
            issues.push(FILE, format!("{called} is listed twice"));
            continue;
        }
        seen.push(project.clone());
        let mut columns = Vec::new();
        let listed = board.columns.len();
        for column in board.columns {
            match BoardColumn::new(&column.name, column.id, column.acts_as) {
                Ok(column) => columns.push(column),
                Err(why) => issues.push(FILE, format!("{called}: {why}")),
            }
        }
        // A column that was refused would also be missed below.
        if columns.len() < listed {
            continue;
        }
        match Columns::new(columns) {
            Ok(columns) => boards.push(Board { project, columns }),
            Err(wrong) => {
                for why in wrong {
                    issues.push(FILE, format!("{called} {why}"));
                }
            }
        }
    }
    boards
}

#[cfg(test)]
mod tests {
    use crate::board::Column;
    use crate::board::columns::Columns;
    use crate::config::{Factory, load_factory};

    /// The factory with `text` as its `boards.toml`.
    fn loaded(text: &str) -> Result<Factory, Vec<String>> {
        let dir = forge_testkit::temp_factory();
        forge_testkit::write(dir.path(), "boards.toml", text);
        load_factory(dir.path()).map_err(|issues| {
            assert!(issues.iter().all(|i| i.file == "boards.toml"), "{issues:?}");
            issues.into_iter().map(|i| i.message).collect()
        })
    }

    const REST: &str = r#"
        { name = "Draft it", as = "ready" },
        { name = "To send", as = "in_progress" },
        { name = "Customer", as = "done" },
        { name = "Declined", as = "done", id = "closed" },
    ]"#;

    fn board(project: &str) -> String {
        format!(
            "[[board]]\n{project}\ncolumns = [\n{{ name = \"Found\", as = \"backlog\" }},{REST}\n"
        )
    }

    #[test]
    fn a_board_has_the_columns_it_lists_and_any_other_the_five() {
        let shop = board("project = \"shop\"");
        let factory = loaded(&shop).expect("it loads");
        let ids = factory.columns(Some("shop")).ids();
        assert_eq!(ids, "found, draft-it, to-send, customer, closed");
        for other in [None, Some("app")] {
            assert_eq!(factory.columns(other), Columns::five(), "{other:?}");
        }
        let both = loaded(&format!("{}{shop}", board(""))).expect("it loads");
        let own = both.columns(None).get("closed").expect("a column");
        assert_eq!((own.name.as_str(), own.acts_as), ("Declined", Column::Done));
        assert_eq!(loaded("").expect("it loads").boards, []);
    }

    #[test]
    fn a_file_that_isnt_a_board_is_refused_with_why() {
        let with = |first: &str| format!("[[board]]\ncolumns = [\n{first}{REST}\n");
        for (text, why) in [
            (
                with("{ name = \"Found\", as = \"waiting\" },"),
                "unknown variant `waiting`, expected one of `backlog`",
            ),
            (with("{ name = \"Found\" },"), "missing field `as`"),
            (with("{ as = \"backlog\" },"), "missing field `name`"),
            (
                with("{ name = \"Found\", as = \"backlog\", starts = \"writer\" },"),
                "unknown field `starts`",
            ),
            (
                with("{ name = \"Found\", as = \"backlog\", id = \"Found it\" },"),
                "`Found it` can't be a column's id",
            ),
            ("[[board]]\n".into(), "missing field `columns`"),
            (
                "[[board]]\nproject = \"The shop\"\ncolumns = []\n".into(),
                "`The shop` is not a valid id",
            ),
            (
                "[[boards]]\ncolumns = []\n".into(),
                "unknown field `boards`",
            ),
            (
                with("{ name = \"\", as = \"backlog\" },"),
                "the factory's own board: a column has no name",
            ),
            (
                with(""),
                "the factory's own board needs a column with `as = \"backlog\"`",
            ),
            (
                format!("{0}{0}", board("project = \"shop\"")),
                "the board of `shop` is listed twice",
            ),
            (
                format!("{0}{0}", board("")),
                "the factory's own board is listed twice",
            ),
        ] {
            let refused = loaded(&text).expect_err(why);
            assert_eq!(refused.len(), 1, "said once: {refused:?}");
            assert!(refused[0].contains(why), "{why}: {refused:?}");
        }
    }
}
