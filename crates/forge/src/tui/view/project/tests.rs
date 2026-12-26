//! What a project's list says of its cards beside their titles: marks, and
//! what's out of view (docs/design/project-page-screens.md, part 1). Whole
//! screens are `view::drawn::project`'s.

use super::*;
use crate::tui::app::Msg;
use crate::tui::board::tests::{card, running};
use crate::tui::keys::asks::tests::{ask, show};
use crate::tui::project::tests::{SMALL, SMALLEST, cards_of, column, forty, on, resize};
use crate::tui::view::tests::{bot, buffer};
use forge_proto::{BotInfo, RunStatus};
use ratatui::buffer::Cell;

/// The cells of the list's rows in `app` at 80×24.
fn rows(app: &App) -> Vec<Vec<Cell>> {
    let (width, height) = SMALL;
    let drawn = buffer(app, &Theme::color(), width, height);
    let rows = drawn.content().chunks(usize::from(width));
    rows.map(|row| row[..26].to_vec()).collect()
}

fn text(row: &[Cell]) -> String {
    let text: String = row.iter().map(Cell::symbol).collect();
    text.trim_end().into()
}

fn row_of(app: &App, words: &str) -> Vec<Cell> {
    let found = rows(app).into_iter().find(|row| text(row).contains(words));
    found.unwrap_or_else(|| panic!("no {words:?} in the list"))
}

/// `shop` with these cards alone.
fn with(cards: Vec<CardInfo>) -> App {
    let mut app = forty();
    resize(&mut app, SMALL);
    cards_of(&mut app, "shop", cards);
    app
}

#[test]
fn what_goes_on_with_a_card_stands_at_its_edge_by_shape_and_colour() {
    use CardColumn::{Backlog, InProgress, Ready};
    let t = Theme::color();
    let works = |number, status| running(card(number, InProgress, "Work"), number, status);
    let mut held = card(7, Ready, "On no branch");
    held.on_no_branch = Some("~/git/shop".into());
    let mut waits = card(8, Ready, "After another");
    (waits.blocked_by, waits.waits_for) = (vec![1], vec![1]);
    let app = with(vec![
        card(9, Backlog, "Nothing yet"),
        held,
        waits,
        works(1, RunStatus::Running),
        works(2, RunStatus::Waiting),
        works(3, RunStatus::Failed),
        works(4, RunStatus::Interrupted),
        works(5, RunStatus::Completed),
    ]);
    for (number, mark, style) in [
        (1, "●", t.good),
        (2, "◆", t.accent),
        (3, "×", t.bad),
        (4, "■", t.bad),
        (5, "◆", t.accent),
        (7, "!", t.bad),
        (8, " ", t.text),
        (9, " ", t.text),
    ] {
        let row = row_of(&app, &format!("#{number} "));
        let cell = &row[24];
        assert_eq!(cell.symbol(), mark, "#{number}");
        if mark != " " {
            assert_eq!(Some(cell.fg), style.fg, "#{number}");
        }
    }
}

/// A bot is on one card at a time, whatever cards it has.
#[test]
fn a_spark_turns_only_on_the_card_its_bot_is_on() {
    let mut app = with(vec![
        running(
            card(1, CardColumn::InProgress, "This"),
            7,
            RunStatus::Running,
        ),
        card(2, CardColumn::Ready, "That"),
    ]);
    app.update(Msg::Bots(vec![BotInfo {
        card: Some(1),
        ..bot("developer", BotStatus::Running, Some(7))
    }]));
    app.frame = 0;
    let sparks =
        |app: &App| [1, 2].map(|n| row_of(app, &format!("#{n} "))[22].symbol().to_string());
    let still = sparks(&app);
    app.frame = 1;
    let turned = sparks(&app);
    assert_ne!(turned[0], still[0]);
    assert_eq!(turned[1], still[1]);
}

/// Up to the edge you can see which row the right side belongs to, and
/// `›` says that the arrows move it.
#[test]
fn the_lit_row_is_filled_and_marked_only_while_the_keys_are_there() {
    let mut app = forty();
    resize(&mut app, SMALL);
    on(&mut app, 83);
    let picked = Theme::color().picked.bg.expect("a color");
    let filled = |app: &App| {
        let lit = |row: &Vec<Cell>| row.iter().all(|cell| cell.bg == picked);
        let rows = rows(app);
        let filled = rows.iter().filter(|row| lit(row)).map(|row| text(row));
        filled.collect::<Vec<_>>()
    };
    assert_eq!(filled(&app), [" › #83 Semicolons, n… ✢ ●"]);
    for focus in [Focus::Reading, Focus::Typing] {
        app.focus = focus;
        assert_eq!(filled(&app), ["   #83 Semicolons, n… ✢ ●"], "{focus:?}");
    }
}

/// What's behind a row that counts it isn't counted again.
#[test]
fn the_last_row_counts_what_is_out_of_view_and_says_if_it_asks_you() {
    let mut app = forty();
    resize(&mut app, SMALL);
    let last = |app: &App| text(&rows(app)[19]);
    assert_eq!(last(&app), "   ↓ 21 more");
    app.open_rest(column("backlog"));
    app.light(Lit::Name);
    assert_eq!(last(&app), "   ↓ 26 more   asks you");
    let accent = Theme::color().accent.fg.expect("a color");
    let row = rows(&app)[19].clone();
    assert!(row[14..22].iter().all(|cell| cell.fg == accent));
    app.light(Lit::Card(85));
    assert!(last(&app).starts_with("   ↑ "), "{}", last(&app));
    assert!(last(&app).contains(" · ↓ "), "{}", last(&app));
}

/// Beside the list an answer's key does nothing yet, and looks it.
#[test]
fn an_asks_keys_are_bold_only_once_they_answer() {
    let mut app = forty();
    resize(&mut app, SMALL);
    on(&mut app, 83);
    show(&mut app, vec![ask(7, "#83", "cargo test", &["cargo test"])]);
    let keys = |app: &App| {
        let t = Theme::color();
        let drawn = buffer(app, &t, 80, 24);
        let rows: Vec<&[Cell]> = drawn.content().chunks(80).collect();
        let row = rows.iter().find(|row| text(row).contains("2  allow for"));
        let row = row.expect("the recommended answer");
        let key = row
            .iter()
            .rfind(|cell| cell.symbol() == "2")
            .expect("its key");
        let bold = key.modifier.contains(ratatui::style::Modifier::BOLD);
        (Some(key.fg) == t.accent.fg, bold)
    };
    assert_eq!(keys(&app), (false, false));
    app.focus = Focus::Reading;
    assert_eq!(keys(&app), (true, true));
    app.focus = Focus::Typing;
    assert_eq!(keys(&app), (false, false));
}

/// Under 64 columns one of the two has the page: the one with the keys.
#[test]
fn in_the_smallest_window_the_list_or_the_right_side_shows() {
    let mut app = forty();
    resize(&mut app, SMALLEST);
    on(&mut app, 83);
    let shows = |app: &App| {
        let text = crate::tui::view::tests::screen(app, SMALLEST.0, SMALLEST.1);
        [
            text.contains(" › #83 Semicolons, not commas"),
            text.contains("I'll start with the writer."),
        ]
    };
    assert_eq!(shows(&app), [true, false]);
    for focus in [Focus::Reading, Focus::Typing] {
        app.focus = focus;
        assert_eq!(shows(&app), [false, true], "{focus:?}");
    }
}

/// A project's name says as much as fits and never scrolls away.
#[test]
fn the_name_stands_over_the_list_wherever_its_turned() {
    let mut app = forty();
    resize(&mut app, SMALL);
    app.open_rest(column("done"));
    app.light(Lit::Card(1));
    assert_eq!(text(&rows(&app)[2]), "   shop");
    assert!(text(&rows(&app)[18]).contains("› #1 Long done"));
}
