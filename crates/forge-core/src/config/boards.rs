//! `boards.toml`, which a factory has no more (ADR 46): a board's columns
//! are its project's. One that's left is refused with the commands that
//! give each board its columns again.

use super::Issue;
use super::read::read_text;
use crate::board::Column;
use crate::board::columns::{BoardColumn, ColumnId, Columns};
use crate::ids::Slug;
use serde::Deserialize;
use std::path::Path;

pub(super) const FILE: &str = "boards.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoardsToml {
    #[serde(default, rename = "board")]
    boards: Vec<BoardToml>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoardToml {
    /// The factory's own board, which is the main project's now, if absent.
    project: Option<Slug>,
    columns: Vec<ColumnToml>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnToml {
    name: String,
    #[serde(rename = "as")]
    acts_as: Column,
    id: Option<ColumnId>,
}

/// What's wrong with the factory at `root` if it still has a `boards.toml`,
/// on disk, whatever version of it was trusted. `main` is the main
/// project; `None` if the factory isn't registered yet.
pub fn left_boards(root: &Path, main: Option<&Slug>) -> Option<Issue> {
    let path = root.join(FILE);
    path.symlink_metadata().ok()?;
    let said = read_text(&path, super::MAX_GUARDED).map_err(|e| e.to_string());
    let next = match said.and_then(|text| commands(&text, main)) {
        Ok(commands) if commands.is_empty() => "delete the file".into(),
        Ok(commands) if main.is_some() => format!(
            "give it back with {}, then delete the file",
            commands.join(" and ")
        ),
        // A factory forged doesn't serve has no projects to change yet.
        Ok(commands) => format!(
            "delete the file, and once the factory is registered, give it back with {}",
            commands.join(" and ")
        ),
        Err(why) => format!(
            "this one can't be read ({why}); say each board's columns with `pixelbots project \
             change --help`, then delete the file"
        ),
    };
    Some(Issue {
        file: FILE.into(),
        message: format!("isn't read any more: a board's columns are its project's; {next}"),
    })
}

/// The command that gives each board in `text` its columns.
fn commands(text: &str, main: Option<&Slug>) -> Result<Vec<String>, String> {
    let file: BoardsToml = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let own_of_main = |board: &BoardToml| main.is_some() && board.project.as_ref() == main;
    let main_has_one = file.boards.iter().any(own_of_main);
    let mut commands = Vec::new();
    for board in file.boards {
        // The factory's own board is no board now. Its cards are the main
        // project's, whose board keeps its own columns if it had some.
        if board.project.is_none() && main_has_one {
            continue;
        }
        let project = board.project.as_ref().or(main);
        let project = project.map_or("<main project>", Slug::as_str);
        let columns: Result<Vec<_>, _> = board
            .columns
            .into_iter()
            .map(|c| BoardColumn::new(&c.name, c.id, c.acts_as))
            .collect();
        let columns = Columns::try_from(columns?).map_err(|why| format!("`{project}`: {why}"))?;
        let quoted = columns.to_string().replace('\'', r"'\''");
        commands.push(format!(
            "`pixelbots project change {project} --columns '{quoted}'`"
        ));
    }
    Ok(commands)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Found, Verified, guarded_files, load_factory, load_factory_with};

    const REST: &str = r#"
        { name = "Draft it", as = "ready" },
        { name = "To send", as = "in_progress" },
        { name = "Customer", as = "done" },
        { name = "Client's no", as = "done", id = "closed" },
    ]"#;
    const COLUMNS: &str = r"Found=backlog,Draft it=ready,To send=in_progress,Customer=done,Client'\''s no=done:closed";

    fn board(project: &str) -> String {
        format!(
            "[[board]]\n{project}\ncolumns = [\n{{ name = \"Found\", as = \"backlog\" }},{REST}\n"
        )
    }

    /// What's said of a factory with `text` as its `boards.toml`.
    fn said(text: &str, main: Option<&str>) -> String {
        let dir = tempfile::tempdir().expect("a folder");
        std::fs::write(dir.path().join(FILE), text).expect("written");
        let main = main.map(|main| Slug::new(main).expect("a slug"));
        let issue = left_boards(dir.path(), main.as_ref()).expect("it's refused");
        assert_eq!(issue.file, FILE);
        issue.message
    }

    #[test]
    fn each_board_is_given_its_columns_by_a_command() {
        let both = format!("{}{}", board(""), board("project = \"shop\""));
        let command =
            |project: &str| format!("`pixelbots project change {project} --columns '{COLUMNS}'`");
        assert_eq!(
            said(&both, Some("app")),
            format!(
                "isn't read any more: a board's columns are its project's; give it back with \
                 {} and {}, then delete the file",
                command("app"),
                command("shop")
            )
        );
        // The main project's board had columns of its own already.
        let one = said(&both, Some("shop"));
        assert!(one.contains(&command("shop")), "{one}");
        assert_eq!(one.matches("--columns").count(), 1, "{one}");
        assert!(said("", None).ends_with("its project's; delete the file"));
    }

    #[test]
    fn one_of_a_factory_not_registered_yet_is_deleted_first() {
        let said = said(&board(""), None);
        let next = format!(
            "its project's; delete the file, and once the factory is registered, give it back \
             with `pixelbots project change <main project> --columns '{COLUMNS}'`"
        );
        assert!(said.ends_with(&next), "{said}");
    }

    #[test]
    fn one_that_cant_be_read_is_refused_without_a_command() {
        let few = "[[board]]\ncolumns = [{ name = \"Found\", as = \"backlog\" }]\n";
        for (text, why) in [
            ("[[boards]]\n", "unknown field `boards`"),
            (few, "needs exactly one column that acts as `ready`"),
        ] {
            let said = said(text, Some("app"));
            assert!(said.contains(why), "{said}");
            assert!(!said.contains("--columns"), "{said}");
        }
    }

    /// On disk is enough, though nobody trusted it, and gone from disk is
    /// gone, though somebody did.
    #[test]
    fn a_factory_is_refused_while_the_file_is_there() {
        let dir = forge_testkit::temp_factory();
        let mut verified: Verified = guarded_files(dir.path())
            .into_iter()
            .filter_map(|(rel, found)| match found {
                Found::Bytes(bytes) => Some((rel, bytes)),
                Found::TooBig(_) => None,
            })
            .collect();
        load_factory_with(dir.path(), &verified).expect("it loads");
        forge_testkit::write(dir.path(), FILE, &board(""));
        let refused = [
            load_factory(dir.path()),
            load_factory_with(dir.path(), &verified),
        ];
        for refused in refused.map(|loaded| loaded.expect_err("refused")) {
            assert_eq!(refused.len(), 1, "{refused:?}");
            assert_eq!(refused[0].file, FILE);
        }
        verified.insert(FILE.into(), board("").into_bytes());
        std::fs::remove_file(dir.path().join(FILE)).expect("deleted");
        load_factory_with(dir.path(), &verified).expect("it loads again");
    }
}
