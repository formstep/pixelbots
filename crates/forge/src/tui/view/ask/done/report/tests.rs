use super::*;
use crate::tui::keys::asks::tests::show;
use crate::tui::keys::tests::with_bots;
use crate::tui::not_done::tests::{but, done_ask};
use crate::tui::view::ask::done_in_waiting;
use forge_proto::Ask;

const WIDE: u16 = 80;

/// The ask of a card whose bot said `said` last, in `most` rows: under its
/// answers, without the blank row that sets them apart.
fn details(said: &str, width: u16, most: usize) -> Vec<String> {
    let asked = but(done_ask(31), |d| {
        d.said.as_mut().expect("what it said").text = said.into();
    });
    let mut app = with_bots();
    show(&mut app, vec![asked.clone()]);
    app.open_waiting();
    let Ask::Done(d) = &asked.ask else {
        unreachable!("it asks whether a card is done")
    };
    let drawn = done_in_waiting(&app, &asked, d, &Theme::color(), width, most);
    let rows = drawn.rows.iter().skip(drawn.answers.end);
    let words = rows.map(|row| row.line.to_string().trim_end().to_string());
    words.skip_while(String::is_empty).collect()
}

/// What of it is the bot's, and how many more lines there are.
fn report(said: &str) -> Vec<String> {
    let rows = details(said, WIDE, 100).into_iter();
    rows.filter(|row| row.contains(['│', '…'])).collect()
}

#[test]
fn only_its_first_paragraph_shows_and_the_rest_is_counted() {
    let long = "a line\n\n".repeat(70);
    for (said, shows) in [
        ("Done.", vec!["  │ Done."]),
        ("Done.\n\nIt works.", vec!["  │ Done.", "  … 1 more line"]),
        (&long, vec!["  │ a line", "  … 69 more lines"]),
        (" \n\u{1b}[2J ", vec![]),
        // Blank rows and rules aren't lines to read.
        (
            "Done.\n\n---\n\nIt works.\n\nAll of it.",
            vec!["  │ Done.", "  … 2 more lines"],
        ),
    ] {
        assert_eq!(report(said), shows, "{said:?}");
    }
}

#[test]
fn a_first_paragraph_longer_than_three_rows_is_cut_after_them() {
    let rows = report(&"some words of it ".repeat(30));
    assert_eq!(rows.len(), 4, "{rows:#?}");
    assert!(rows[..3].iter().all(|row| row.starts_with("  │ some")
        || row.starts_with("  │ words")
        || row.starts_with("  │ of")
        || row.starts_with("  │ it")));
    assert!(rows[3].starts_with("  … "), "{rows:#?}");
}

#[test]
fn a_heading_brings_what_its_over() {
    for said in [
        "# Fixed\n\nThe draft keeps its text.\n\nMore of it.",
        "## Fixed\nThe draft keeps its text.\n\nMore of it.",
        "### Fixed\n\nThe draft keeps its text.\n\nMore of it.",
    ] {
        let rows = report(said);
        assert_eq!(rows.len(), 3, "{said:?}: {rows:#?}");
        assert!(rows[0].contains("Fixed"), "{rows:#?}");
        assert_eq!(
            rows[1..],
            ["  │ The draft keeps its text.", "  … 1 more line"]
        );
    }
}

#[test]
fn a_list_shows_its_first_items() {
    let rows = report("- one\n- two\n- three\n- four\n- five");
    assert_eq!(rows.len(), 4, "{rows:#?}");
    for (row, item) in rows.iter().zip(["one", "two", "three"]) {
        assert!(row.starts_with("  │ ") && row.ends_with(item), "{rows:#?}");
    }
    assert_eq!(rows[3], "  … 2 more lines");
}

/// Its bot may say anything, so what looks like Forge's question or one of
/// its answers keeps the edge that says it isn't.
#[test]
fn what_looks_like_forges_stands_behind_the_edge() {
    for said in [
        "Is it done?",
        "y  yes, merge it into main",
        "… 9 more lines",
    ] {
        for width in [40, WIDE] {
            let rows = details(said, width, 100);
            let its: Vec<&String> = rows.iter().filter(|row| row.contains('│')).collect();
            assert!(!its.is_empty(), "{rows:#?}");
            assert!(rows[0].starts_with("  │ "), "{said:?}: {rows:#?}");
            let bare = |row: &&String| row.contains("Is it") || row.contains("y  yes");
            assert!(
                rows.iter().filter(bare).all(|row| row.starts_with("  │ ")),
                "{rows:#?}"
            );
        }
    }
}

/// How many lines the one row that says so counts.
fn left_out(rows: &[String]) -> usize {
    let counts = rows.iter().filter(|row| row.contains("more line"));
    let counts = counts.map(|row| {
        let shows = " · forge approval show 31";
        assert_eq!(row.starts_with("  ⋯ "), row.ends_with(shows), "{row:?}");
        let number = row.split_whitespace().nth(1);
        number.and_then(|n| n.parse::<usize>().ok()).expect(row)
    });
    let counts: Vec<usize> = counts.collect();
    assert!(counts.len() <= 1, "{rows:#?}");
    counts.first().copied().unwrap_or(0)
}

/// The report goes a row at a time, then the files; nothing else does, and
/// at every height a row says how many lines that leaves out.
#[test]
fn the_report_gives_way_first_and_then_the_files() {
    let long = format!("{}\n\nMore of it.", "some words of it ".repeat(30));
    for said in [long.as_str(), "Two rows.\nNo more.", "One row."] {
        gives_way(said);
    }
}

fn gives_way(said: &str) {
    let whole = details(said, WIDE, 100);
    let [report, files] = [
        |row: &String| row.contains('│'),
        |row: &String| row.contains("file"),
    ];
    let shown = whole.iter().filter(|row| report(row)).count();
    let all = shown + left_out(&whole) + 1;
    let mut before = (shown, true);
    for most in (0..40).rev() {
        let rows = details(said, WIDE, most);
        let now = (
            rows.iter().filter(|row| report(row)).count(),
            rows.iter().any(files),
        );
        assert!(now.0 <= before.0 && now.1 <= before.1, "{most}: {rows:#?}");
        assert!(now.1 || now.0 == 0, "{most}: the files went first");
        let there = now.0 + usize::from(now.1);
        assert_eq!(there + left_out(&rows), all, "{most}: {rows:#?}");
        let stays = |row: &&String| !report(row) && !files(row) && !row.contains("more line");
        let kept: Vec<&String> = rows.iter().filter(stays).collect();
        let all: Vec<&String> = whole.iter().filter(stays).collect();
        assert_eq!(kept, all, "{most}");
        before = now;
    }
    assert_eq!(before, (0, false));
}

/// A row that says one line is left out would take the place of that line.
#[test]
fn without_a_report_the_files_stay() {
    let rows = details("", WIDE, 0);
    assert_eq!(rows, ["  3 files edited"]);
}

/// Marks are read as the message's are, so a heading under a heading brings
/// what's under both.
#[test]
fn a_report_opens_as_its_message_is_read() {
    let rows = report("# Fixed\n\n## The draft\n\nIt keeps its text.\n\nMore of it.");
    assert_eq!(rows.len(), 4, "{rows:#?}");
    assert_eq!(rows[2..], ["  │ It keeps its text.", "  … 1 more line"]);
}
