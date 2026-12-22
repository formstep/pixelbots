//! `e`: what it says will change, what it sends, and what it won't.

use super::super::tests::{answer, call, form, last, on_card, reload};
use super::*;
use crate::tui::app::{Effect, Msg, Screen};
use crate::tui::board::tests::{board, card, running};
use crate::tui::board::{BoardCall, BoardMsg};
use crate::tui::dialog::form::tests::settle;
use crate::tui::dialog::form::{Form, Line, Refused, Stage};
use crate::tui::keys::tests::{ctrl, hint_line, press, type_text};
use crate::tui::view;
use forge_proto::{BoardInfo, RunStatus};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// `e` on #61, which has something in every part but its due date.
pub fn editing() -> App {
    let mut app = on_card(61);
    reload(&mut app, 61, |card| {
        card.description =
            "Paid orders of one day, as CSV.\nSame filters as the orders page.".into();
        card.labels = vec!["api".into(), "export".into()];
        card.blocked_by = vec![60];
        card.version = 4;
    });
    press(&mut app, KeyCode::Char('e'));
    app
}

/// The keys on the part `named`.
fn go_to(app: &mut App, named: &str) {
    let part = form(app).fields.iter().position(|f| f.name == named);
    let part = part.expect("a part of the form");
    while form(app).at.field() != Some(part) {
        press(app, KeyCode::Tab);
    }
}

/// `text` in the part `named` in place of what's there.
fn write(app: &mut App, named: &str, text: &str) {
    go_to(app, named);
    ctrl(app, 'u');
    type_text(app, text);
}

/// `⏎` on the last line, once you've read it.
pub fn send(app: &mut App) -> Vec<Effect> {
    while form(app).at != Line::Send {
        press(app, KeyCode::Tab);
    }
    settle(app);
    press(app, KeyCode::Enter)
}

fn sent(effects: &[Effect]) -> CardEditParams {
    match call(effects) {
        Some(BoardCall::Edit(edit)) => edit.clone(),
        other => panic!("no edit: {other:?}"),
    }
}

fn values(form: &Form) -> Vec<String> {
    form.fields.iter().map(Field::text).collect()
}

#[test]
fn e_opens_on_what_the_card_holds() {
    let app = editing();
    assert_eq!(app.screen, Screen::Board);
    assert_eq!(form(&app).at, Line::Field(0));
    assert_eq!(
        values(form(&app)),
        [
            "Export endpoint GET /orders.csv",
            "Paid orders of one day, as CSV.↵Same filters as the orders page.",
            "normal",
            "api, export",
            "",
            "#60",
        ]
    );
}

/// Nothing changed, nothing is sent: `⏎` closes it. Blanks around a value
/// aren't a change.
#[test]
fn an_edit_that_changes_nothing_closes() {
    let mut app = editing();
    let same = Last::Same("save #61 · nothing changed yet".into());
    assert_eq!(last(&app), same);
    go_to(&mut app, "labels");
    type_text(&mut app, "  ");
    assert_eq!(last(&app), same);
    go_to(&mut app, "priority");
    press(&mut app, KeyCode::Enter);
    assert_eq!(last(&app), same, "picked again");
    assert!(send(&mut app).is_empty());
    assert_eq!((&app.dialog, app.board.awaiting), (&None, None));
}

#[test]
fn the_last_line_names_what_is_saved() {
    let mut app = editing();
    let does = |words: &str| Last::Does(words.into());
    write(&mut app, "blocked by", "");
    assert_eq!(last(&app), does("save #61's blockers"));
    write(&mut app, "due", "2027-01-31");
    assert_eq!(last(&app), does("save #61's due date and blockers"));
    write(&mut app, "title", "Export orders");
    assert_eq!(last(&app), does("save #61's title, due date and blockers"));
    go_to(&mut app, "priority");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(last(&app), does("save 4 changes to #61"));
    write(&mut app, "title", " ");
    assert_eq!(last(&app), Last::Needs("save #61 · needs title".into()));
}

#[test]
fn e_sends_only_what_you_changed() {
    let mut app = editing();
    write(&mut app, "title", "Export orders as CSV");
    go_to(&mut app, "priority");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let words = "save #61's title and priority";
    assert_eq!(last(&app), Last::Does(words.into()));
    // Changed by someone else meanwhile, the version you saw is sent.
    reload(&mut app, 61, |card| card.version = 5);
    let edit = sent(&send(&mut app));
    let only = CardEditParams {
        title: Some("Export orders as CSV".into()),
        priority: Some(CardPriority::High),
        ..unchanged(61, 4)
    };
    assert_eq!(edit, only);
    let saving = "saving #61's title and priority…";
    assert_eq!(last(&app), Last::Sent(saving.into()));

    // Refused, it's all still there, and the keys stay where they were.
    let why = "card #61 changed since you opened it (version 4, now 5); open it again";
    answer(&mut app, Err(why));
    let now = form(&app);
    assert_eq!((&now.at, &now.stage), (&Line::Send, &Stage::Asking));
    assert_eq!(now.refused, Some(Refused::All(why.into())));
    assert_eq!(values(now)[0], "Export orders as CSV");
    assert_eq!(app.board.notice, None, "said once");
}

#[test]
fn each_part_is_sent_as_forged_takes_it() {
    let mut app = editing();
    write(&mut app, "labels", "api, , csv,");
    write(&mut app, "due", "2026-12-31");
    write(&mut app, "blocked by", "58 , #60");
    let edit = sent(&send(&mut app));
    assert_eq!(edit.labels, Some(vec!["api".into(), "csv".into()]));
    assert_eq!(edit.due, Some(Set::To("2026-12-31".into())));
    assert_eq!(edit.blocked_by, Some(vec![58, 60]));
    assert_eq!((edit.title, edit.description), (None, None));

    // Emptied, they're taken away.
    let mut app = editing();
    app.dialog = None;
    reload(&mut app, 61, |card| card.due = Some("2026-12-31".into()));
    press(&mut app, KeyCode::Char('e'));
    for part in ["description", "labels", "due", "blocked by"] {
        write(&mut app, part, "");
    }
    let edit = sent(&send(&mut app));
    assert_eq!(edit.description.as_deref(), Some(""));
    assert_eq!((edit.labels, edit.due), (Some(vec![]), Some(Set::Clear)));
    assert_eq!(edit.blocked_by, Some(vec![]));
}

/// What the form can see is wrong isn't sent, and the keys go to it.
#[test]
fn what_wont_do_is_said_with_the_keys_on_it() {
    let mut app = editing();
    write(&mut app, "blocked by", "#58, next");
    assert!(send(&mut app).is_empty());
    let why = "`next` isn't a card number; write them as #61, #62";
    let refused = |app: &App| (form(app).at.clone(), form(app).refused.clone());
    let there = |at, why: &str| (Line::Field(at), Some(Refused::Field(at, why.into())));
    assert_eq!(refused(&app), there(5, why));
    assert_eq!(app.board.awaiting, None);

    write(&mut app, "title", "");
    assert!(send(&mut app).is_empty());
    assert_eq!(refused(&app), there(0, "it can't stay empty"));
    // It stays true until you write there.
    type_text(&mut app, "E");
    assert_eq!(form(&app).refused, None);
}

/// Waiting for other cards starts a card in Ready once they're all done, so
/// the last line says it, as forged would see it.
#[test]
fn new_blockers_that_are_done_say_they_start_it() {
    let words = |change: &dyn Fn(&mut CardInfo), now: &str| {
        let mut app = on_card(63);
        reload(&mut app, 63, change);
        press(&mut app, KeyCode::Char('e'));
        write(&mut app, "blocked by", now);
        last(&app).words().to_string()
    };
    let as_it_is: &dyn Fn(&mut CardInfo) = &|_| {};
    let starts = "save #63's blockers · starts its bot or workflow";
    let saves = "save #63's blockers";
    assert_eq!(words(as_it_is, "#58"), starts, "#58 is done");
    assert_eq!(words(as_it_is, ""), starts, "nothing to wait for");
    assert_eq!(words(as_it_is, "#58, #61"), saves, "#61 isn't done");
    assert_eq!(words(as_it_is, "#58, #999"), saves, "not on the board");
    assert_eq!(words(as_it_is, "#58, x"), saves, "not a number");
    let of: &dyn Fn(&mut CardInfo) = &|card| card.assignee = Some(Actor::You);
    assert_eq!(words(of, "#58"), saves, "yours");
    let of: &dyn Fn(&mut CardInfo) = &|card| card.assignee = None;
    assert_eq!(words(of, "#58"), saves, "nobody's");
    let of: &dyn Fn(&mut CardInfo) = &|card| card.column = CardColumn::Backlog;
    assert_eq!(words(of, "#58"), saves, "not in ready");
    let of: &dyn Fn(&mut CardInfo) = &|card| {
        *card = CardInfo {
            blocked_by: vec![61],
            ..running(card.clone(), 153, RunStatus::Running)
        };
    };
    assert_eq!(words(of, "#58"), saves, "its run still goes");
    // The same cards in another order are no other cards.
    let of: &dyn Fn(&mut CardInfo) = &|card| card.blocked_by = vec![58, 57];
    let mut app = on_card(63);
    let mut now = app.board.info.clone().expect("a board");
    now.cards.push(card(57, CardColumn::Done, "CSV quoting"));
    app.update(Msg::Board(BoardMsg::Loaded(now)));
    reload(&mut app, 63, of);
    press(&mut app, KeyCode::Char('e'));
    write(&mut app, "blocked by", "#57, #58");
    assert_eq!(last(&app).words(), saves);
}

/// `alt+⏎` starts a line in the description and nowhere else, and a paste
/// keeps its lines only there.
#[test]
fn only_a_description_takes_lines() {
    let alt_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
    let mut app = editing();
    assert!(!hint_line(&app).contains("alt+⏎"), "{}", hint_line(&app));
    write(&mut app, "title", "Export");
    assert!(app.key(alt_enter).is_empty());
    assert_eq!(form(&app).at, Line::Field(0), "it goes nowhere");
    app.paste(" as\nCSV\r\n");
    assert_eq!(form(&app).fields[0].text(), "Export as CSV");

    write(&mut app, "description", "One");
    assert!(hint_line(&app).contains("alt+⏎ new line"));
    app.key(alt_enter);
    type_text(&mut app, "two");
    app.paste("\r\n\tthree\nfour\n\n");
    let written = form(&app).fields[1].text();
    assert_eq!(written, "One↵two↵ three↵four", "the last breaks go");
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));
    assert_eq!(form(&app).fields[1].text(), written);
    let edit = sent(&send(&mut app));
    let lines = "One\ntwo\n three\nfour";
    assert_eq!(edit.description.as_deref(), Some(lines));
    assert_eq!(edit.title.as_deref(), Some("Export as CSV"));
}

/// In a field of more than one row, the arrows move by those before they
/// leave it; `tab` leaves at once.
#[test]
fn up_and_down_move_by_a_fields_rows_first() {
    let mut app = editing();
    press(&mut app, KeyCode::Down);
    // The cursor is at its end, on the second of its two rows.
    assert_eq!(form(&app).at, Line::Field(1));
    press(&mut app, KeyCode::Up);
    assert_eq!(form(&app).at, Line::Field(1));
    type_text(&mut app, "!");
    let written = form(&app).fields[1].text();
    let row = written.find('!').expect("written");
    let width = view::form_width(&app, form(&app));
    assert!(row < width, "on the first row: {written}");
    press(&mut app, KeyCode::Up);
    assert_eq!(form(&app).at, Line::Field(0));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(form(&app).at, Line::Field(1));
    press(&mut app, KeyCode::Down);
    assert_eq!(form(&app).at, Line::Choice(2, "low".into()));
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::BackTab);
    assert_eq!(form(&app).at, Line::Field(0));
}

/// A bot may have written the card: what's in it can't draw over the box.
#[test]
fn a_cards_text_is_cleaned_before_you_edit_it() {
    let mut app = on_card(63);
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        cards: vec![CardInfo {
            description: "a\u{1b}[2Jb\r\n\u{202e}c ".into(),
            labels: vec!["x\u{1b}[31m".into()],
            ..card(63, CardColumn::Ready, "Do\u{7}cs")
        }],
        ..board()
    })));
    press(&mut app, KeyCode::Char('e'));
    let values = values(form(&app));
    assert!(
        values.iter().all(|v| !v.contains(char::is_control)),
        "{values:?}"
    );
    assert_eq!(values[0], "Docs");
    let same = "save #63 · nothing changed yet";
    assert_eq!(last(&app), Last::Same(same.into()));
}

/// Moving by rows is every form's, with the names above its parts too.
#[test]
fn a_long_field_of_a_commands_form_moves_by_rows() {
    let mut app = on_card(63);
    app.screen = Screen::Chat;
    assert!(crate::tui::commands::run(&mut app, "new-card").is_empty());
    type_text(&mut app, &"orders ".repeat(20));
    let at = form(&app).at.clone();
    press(&mut app, KeyCode::Up);
    assert_eq!(form(&app).at, at);
    let row = |app: &App| match &form(app).fields[0].filled {
        crate::tui::dialog::form::Filled::Written(writing) => writing.around().0.len(),
        crate::tui::dialog::form::Filled::Picked(_) => panic!("a list"),
    };
    let end = row(&app);
    press(&mut app, KeyCode::Down);
    assert!(row(&app) > end);
    press(&mut app, KeyCode::Down);
    assert_ne!(form(&app).at, at, "from its last row");
}
