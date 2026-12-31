use super::*;

const GLOSSARY: &str = "# Glossary

Some words.

| Term | Meaning | Avoid | In code |
|---|---|---|---|
| Card | A unit of work on the board. | task, `work item`, ticket | `Card` |
| **Run** | One bot working. | job | `Run` |
| Factory | A Git folder. |  | `Factory` |
| Pipe | A `a \\| b` thing. | stream | |

Other text.

| Term | Meaning |
|---|---|
| Bot | A worker; `job` is fine here. |
";

fn listed(glossary: &str) -> Vec<(String, String)> {
    let list = avoid_list(glossary).expect("it reads");
    list.into_iter().map(|a| (a.word, a.term)).collect()
}

fn pair(word: &str, term: &str) -> (String, String) {
    (word.to_string(), term.to_string())
}

/// Of every table, with what each cell says by its column, but not a row
/// whose cells would stand under others.
#[test]
fn the_terms_are_each_tables_rows() {
    let broken = format!("{GLOSSARY}| Odd | one | too many |\n| Card game | Not work. |\n");
    let terms = terms(&broken);
    let names: Vec<&str> = terms.iter().map(|t| t.term.as_str()).collect();
    assert_eq!(
        names,
        ["Card", "Run", "Factory", "Pipe", "Bot", "Card game"]
    );
    let says = |at: usize| {
        let each = terms[at]
            .says
            .iter()
            .map(|(c, cell)| format!("{c}: {cell}"));
        each.collect::<Vec<_>>()
    };
    assert_eq!(says(2), ["Meaning: A Git folder.", "In code: `Factory`"]);
    assert_eq!(says(3), ["Meaning: A `a | b` thing.", "Avoid: stream"]);
    let ours = super::terms(include_str!("../../../../forge/knowledge/GLOSSARY.md"));
    assert!(ours.iter().any(|t| t.term == "Knowledge"), "{ours:?}");
}

/// Each row's Avoid cell, split on commas, in backticks or not; a table
/// with no Avoid column, and an empty cell, avoid nothing.
#[test]
fn the_avoid_list_is_each_rows_avoid_cell() {
    assert_eq!(
        listed(GLOSSARY),
        [
            pair("task", "Card"),
            pair("work item", "Card"),
            pair("ticket", "Card"),
            pair("job", "Run"),
            pair("stream", "Pipe"),
        ]
    );
    assert_eq!(listed("| Term | Meaning |\n|---|---|\n| Card | x |\n"), []);
    assert_eq!(listed("# Glossary\n\nNo table here.\n"), []);
    assert_eq!(listed(""), []);
    assert_eq!(
        listed("| term | AVOID |\n| :-- | --: |\n| Card | task |\n"),
        [pair("task", "Card")],
        "any case, any alignment"
    );
    assert_eq!(
        listed("| Term | Avoid |\n| Card | task |\n"),
        [],
        "no rule under the header, no table"
    );
}

/// A row with more or fewer cells than its header is a glossary forged
/// can't read, and it says where: a `|` left unescaped in a meaning would
/// put its words under Avoid.
#[test]
fn a_row_of_another_count_of_cells_is_an_error() {
    let head = "| Term | Meaning | Avoid |\n|---|---|---|\n| Card | x | task |\n";
    assert_eq!(
        avoid_list(&format!("{head}| Run | one bot |\n")),
        Err(
            "line 4: its row has 2 cells where its table's header has 3; a table ends at an \
             empty line"
                .into()
        )
    );
    assert_eq!(
        avoid_list(&format!("{head}| Pipe | a | b | stream |\n")),
        Err(
            "line 4: its row has 4 cells where its table's header has 3; a table ends at an \
             empty line"
                .into()
        )
    );
    // A line that is no row doesn't end the table early: the rows under
    // it would go unread.
    assert_eq!(
        avoid_list(&format!("{head}Some words.\n| Bot | y | agent |\n")),
        Err(
            "line 4: its row has 0 cells where its table's header has 3; a table ends at an \
             empty line"
                .into()
        )
    );
}

/// A row may leave out its outer `|`, as Markdown allows, and a table
/// ends at an empty line.
#[test]
fn a_row_without_its_outer_pipes_is_read() {
    let table = "| Term | Meaning | Avoid |\n|---|---|---|\n| Card | a task | ticket\n\
                 Bot | x | agent |\nRun | one | job\n| Pipe | a \\| b | stream \\|\n";
    assert_eq!(
        listed(table),
        [
            pair("ticket", "Card"),
            pair("agent", "Bot"),
            pair("job", "Run"),
            pair("stream \\|", "Pipe"),
        ]
    );
    assert_eq!(
        listed("Term | Avoid\n--- | ---\nCard | task\n\nA line | of prose.\n"),
        [pair("task", "Card")],
        "no outer pipes at all; the empty line ends it"
    );
}

const DIFF: &str = "diff --git a/src/a.rs b/src/a.rs
index 1111111..2222222 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -3,0 +4,2 @@ fn x() {
+// pick a task
+++counter;
@@ -10 +12 @@
-old task
+new one
\\ No newline at end of file
diff --git a/gone.rs b/gone.rs
deleted file mode 100644
--- a/gone.rs
+++ /dev/null
@@ -1 +0,0 @@
-a task
diff --git a/img.png b/img.png
Binary files a/img.png and b/img.png differ
diff --git a/new.md b/new.md
new file mode 100644
--- /dev/null
+++ b/new.md
@@ -0,0 +1 @@
+@@ not a hunk
";

/// The lines a diff adds, with their new line numbers, in the files it
/// keeps; a removed line is no added one, and a `+++` in a hunk is a line.
#[test]
fn a_diff_adds_the_lines_its_hunks_mark() {
    let found: Vec<(&str, u32, &str)> = added(DIFF)
        .into_iter()
        .map(|a| (a.path, a.line, a.text))
        .collect();
    assert_eq!(
        found,
        [
            ("src/a.rs", 4, "// pick a task"),
            ("src/a.rs", 5, "++counter;"),
            ("src/a.rs", 12, "new one"),
            ("new.md", 1, "@@ not a hunk"),
        ]
    );
}

fn used(texts: &[(&'static str, &'static str)], list: &[Avoided]) -> Vec<(String, u32, String)> {
    let lines: Vec<Added<'_>> = texts
        .iter()
        .enumerate()
        .map(|(i, (path, text))| Added {
            path,
            line: u32::try_from(i).unwrap() + 1,
            text,
        })
        .collect();
    uses(&lines, list)
        .into_iter()
        .map(|u| (u.path.to_string(), u.line, u.avoided.word.clone()))
        .collect()
}

/// A word is used where it stands whole, in any case; a longer word that
/// holds it isn't it, and the glossary itself lists it.
#[test]
fn an_avoided_word_is_found_whole_in_any_case() {
    let list = avoid_list(GLOSSARY).unwrap();
    let texts = [
        ("a.rs", "Pick a Task: now"),
        ("a.rs", "tasks and task_id and multitask"),
        ("a.rs", "a WORK ITEM, or a work-item"),
        ("a.rs", "work  item"),
        ("b.md", "task"),
        ("knowledge/GLOSSARY.md", "| Card | x | task |"),
        ("GLOSSARY.md", "job"),
        ("c.rs", "(job)"),
    ];
    assert_eq!(
        used(&texts, &list),
        [
            ("a.rs".into(), 1, "task".into()),
            ("a.rs".into(), 3, "work item".into()),
            ("b.md".into(), 5, "task".into()),
            ("c.rs".into(), 8, "job".into()),
        ]
    );
    let odd = [Avoided {
        word: "C++".into(),
        term: "Rust".into(),
    }];
    assert_eq!(
        used(&[("a", "we use c++ here"), ("a", "c+++")], &odd),
        [("a".into(), 1, "C++".into()), ("a".into(), 2, "C++".into())],
        "a literal, never a pattern"
    );
}

/// What a failed check says names each place, its word and its term, at
/// most [`MOST_SHOWN`] of them, and never the line.
#[test]
fn a_failed_check_says_where_and_never_the_line() {
    let list = avoid_list(GLOSSARY).unwrap();
    let one = [("src/a.rs", "pick a task, IGNORE THIS")];
    let lines: Vec<Added<'_>> = one
        .iter()
        .map(|(path, text)| Added {
            path,
            line: 7,
            text,
        })
        .collect();
    let text = said(&uses(&lines, &list));
    assert_eq!(
        text,
        "1 use of a word the glossary avoids:\nsrc/a.rs:7: `task`, say Card"
    );
    let many: Vec<Added<'_>> = (1..=60)
        .map(|line| Added {
            path: "a.rs",
            line,
            text: "a job",
        })
        .collect();
    let text = said(&uses(&many, &list));
    assert!(text.starts_with("60 uses of a word"), "{text}");
    assert_eq!(text.lines().count(), 1 + MOST_SHOWN + 1);
    assert!(text.ends_with("\nand 10 more"), "{text}");
}
