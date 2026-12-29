//! Work excerpts keep their edge and row limits, without Markdown marks.

use crate::tui::activity::tests::called;
use crate::tui::app::{App, Msg};
use crate::tui::keys::tests::run;
use crate::tui::view::tests::screen;
use crate::tui::work::tests::at_work;
use forge_proto::RunStatus;

/// developer's page, where it said and did something on #41 and on #84.
fn told() -> App {
    let mut app = at_work();
    let of = |number, card, status, said: &str| {
        let mut run = run(number, "shop", status);
        run.bot = "developer".into();
        run.card = Some(card);
        run.said = Some(said.into());
        run
    };
    let long = "The second address is kept now. ".repeat(20);
    app.update(Msg::Runs(vec![
        of(8, 41, RunStatus::Running, &long),
        of(7, 84, RunStatus::Failed, "The sandbox answered 503."),
    ]));
    let id = |number: u64| {
        let run = app.runs.iter().find(|run| run.number == number);
        run.expect("a run").id.clone()
    };
    let (works, failed) = (id(8), id(7));
    for (seq, id, tool, on) in [
        (1, &works, "read_file", "a.rs"),
        (2, &works, "run_command", "cargo test -p shop"),
        (3, &failed, "run_command", "pay --sandbox"),
    ] {
        app.activity.take(&called(seq, seq, id, tool, on));
    }
    app
}

#[test]
fn what_is_at_work_says_what_the_bot_wrote_and_did() {
    let app = told();
    let shown = screen(&app, 120, 44);
    let rows: Vec<&str> = shown.lines().collect();
    let at = |text: &str| {
        let at = rows.iter().position(|row| row.contains(text));
        at.unwrap_or_else(|| panic!("no {text}:\n{shown}"))
    };
    let card = at("#41 A second address");
    assert!(rows[card].ends_with("● working"), "{shown}");
    assert!(rows[card - 1].ends_with("checkout"), "{shown}");
    assert!(rows[card + 1].contains("│ The second address"), "{shown}");
    assert!(rows[card + 3].ends_with('…'), "three rows of it:\n{shown}");
    assert!(rows[card + 4].contains("  · 1 read · 1 command"), "{shown}");
    assert!(rows[card + 5].contains("  $ cargo test -p shop"), "{shown}");
    let failed = at("#84 Retry a failed payment");
    assert!(rows[failed].ends_with("× failed"), "{shown}");
    assert!(rows[failed + 1].contains("│ The sandbox"), "{shown}");
    assert!(rows[failed + 2].contains("  · 1 command"), "{shown}");
    assert!(!shown.contains("pay --sandbox"), "it's over:\n{shown}");
    let ready = at("#88 Tax rates for 2026");
    assert!(rows[ready + 1].contains("#101 Sort customers"), "{shown}");
    assert!(rows[ready + 1].ends_with("backlog"), "{shown}");
}

#[test]
fn work_excerpts_read_words_without_changing_the_reply() {
    let mut app = told();
    let source = "**Fixed** [the race](https://example.com).\n- ~~not shipped~~\n```\nignored\n```";
    app.runs[0].said = Some(source.into());
    let shown = screen(&app, 120, 44);
    assert!(
        shown.contains("│ Fixed the race. ~~not shipped~~"),
        "{shown}"
    );
    assert!(
        !shown.contains("**") && !shown.contains("ignored"),
        "{shown}"
    );
    assert_eq!(app.runs[0].said.as_deref(), Some(source));
}

/// The rest is counted with what's below, and the title gives way.
#[test]
fn a_page_that_doesnt_fit_counts_the_cards_below() {
    let app = told();
    let shown = screen(&app, 60, 20);
    assert!(shown.contains("developer"), "its name:\n{shown}");
    assert!(shown.contains("↓ 8 more"), "all but #41 and #84:\n{shown}");
    for row in shown.lines().filter(|row| row.contains("#41 ")) {
        assert!(row.ends_with("● working"), "{row}");
    }
}

/// A run without a card is known before the cards are, and isn't all.
#[test]
fn with_no_cards_read_the_page_says_so_under_the_runs() {
    let mut app = at_work();
    let mut chat = run(20, "shop", RunStatus::Running);
    chat.bot = "developer".into();
    app.update(Msg::Runs(vec![chat]));
    let why = "Forge stopped, and is";
    assert!(!screen(&app, 120, 44).contains("loading…"));
    app.board.info = None;
    for size in [(60, 20), (80, 24), (120, 44)] {
        let shown = screen(&app, size.0, size.1);
        let rows: Vec<&str> = shown.lines().collect();
        let at = |text: &str| rows.iter().position(|row| row.contains(text));
        let chat = at("chat  ").unwrap_or_else(|| panic!("no run:\n{shown}"));
        assert_eq!(at("loading…"), Some(chat + 2), "{shown}");
        assert!(!shown.contains(" more"), "it's no card:\n{shown}");
    }
    app.update(Msg::Disconnected);
    let shown = screen(&app, 120, 44);
    assert!(shown.contains(why), "{shown}");
}

#[test]
fn a_bot_with_nothing_to_do_says_what_will_stand_here() {
    let mut app = told();
    app.go_to_bot("qa", crate::tui::places::View::Work);
    app.board.info.as_mut().expect("a board").cards.clear();
    let shown = screen(&app, 120, 32);
    assert!(shown.contains("What qa works on stands here."), "{shown}");
    app.board.info = None;
    assert!(screen(&app, 120, 32).contains("loading…"));
    // As a project's board says it: nothing loads until Forge is back.
    app.update(Msg::Disconnected);
    let shown = screen(&app, 120, 32);
    assert!(shown.contains("Forge stopped, and is"), "{shown}");
}
