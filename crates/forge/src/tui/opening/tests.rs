//! What `⏎` opens on a page, and what the page says came of it.

use super::*;
use crate::tui::app::{Focus, Msg};
use crate::tui::keys::tests::{hint_line, press, with_bots};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::{knowledge, of_the_project};
use crate::tui::view::tests::screen;
use ratatui::crossterm::event::KeyCode;

/// Knowledge with document `id` lit, whose text hasn't come.
fn on_document(id: u64) -> App {
    let mut app = with_bots();
    app.show(Screen::Knowledge, Focus::Within);
    let mut listed = knowledge();
    listed.extend(of_the_project("shop"));
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
    app.pick_document(id);
    app
}

/// What `⏎` opens.
fn opens(app: &mut App) -> Opening {
    match press(app, KeyCode::Enter).as_slice() {
        [Effect::Open(opening)] => opening.clone(),
        other => panic!("{other:?}"),
    }
}

/// `⏎`, and then `answer` comes.
fn opened(app: &mut App, answer: Result<(), &str>) {
    let opening = opens(app);
    let answer = answer.map_err(String::from);
    app.update(Msg::Opened { opening, answer });
}

const GONE: &str = "it isn't there anymore";

#[test]
fn enter_opens_the_lit_document_where_its_listed() {
    for (id, home, path) in [
        (1, Home::Factory, "knowledge/GLOSSARY.md"),
        (2, Home::Factory, "knowledge/adr/0001-sqlite.md"),
        (4, Home::MainProject, "PRODUCT.md"),
    ] {
        let mut app = on_document(id);
        assert!(hint_line(&app).starts_with("↑/↓ document · ⏎ open · "));
        let path = path.into();
        assert_eq!(opens(&mut app), Opening::Document { id, home, path });
    }
    let mut app = on_document(1);
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(Vec::new())));
    assert_eq!(press(&mut app, KeyCode::Enter), [], "nothing is lit");
    assert!(!hint_line(&app).contains('⏎'));
}

#[test]
fn a_document_that_doesnt_open_says_why_until_the_next_key() {
    let mut app = on_document(1);
    opened(&mut app, Ok(()));
    assert_eq!(app.page_said(), None, "the editor shows it");
    opened(&mut app, Err(GONE));
    let shot = screen(&app, 80, 24);
    let why = "× can't open GLOSSARY.md: it isn't there anymore";
    assert!(shot.contains(why), "{shot}");
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.page_said(), None);
    opened(&mut app, Err(GONE));
    app.pick_document(2);
    assert_eq!(app.page_said(), None, "it was about another");
}

/// forged clears a text of its secrets, and the copy has that one, never
/// what the database holds.
#[test]
fn enter_opens_a_copy_of_the_text_a_projects_file_shows() {
    use crate::tui::project_files::tests::{four, listed, opened, sends};
    let mut app = opened(3);
    sends(&mut app, "Use [redacted].");
    let copy = Opening::Copy {
        number: 7,
        name: "websites.md".into(),
        text: "Use [redacted].".into(),
    };
    assert_eq!(opens(&mut app), copy);
    // A newer version is on its way: the copy is what you read.
    let mut files = four();
    files[0].newest.version = 10;
    listed(&mut app, files);
    assert_eq!(opens(&mut app), copy);
}

#[test]
fn a_file_without_its_text_opens_nothing() {
    use crate::tui::project_files::tests::{opened, unread};
    let mut app = opened(3);
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Enter), [], "it loads");
    unread(&mut app, "the database is busy");
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert!(!hint_line(&app).contains('⏎'));
}

#[test]
fn that_its_a_copy_is_said_until_the_next_key_or_another_file() {
    let says = "── opened a copy to read · a bot changes the file ──";
    let mut app = crate::tui::project_files::tests::opened(60);
    for goes_on in [
        (|app| drop(press(app, KeyCode::Home))) as fn(&mut App),
        |app| drop(app.light_file(5)),
    ] {
        opened(&mut app, Ok(()));
        let shot = screen(&app, 80, 24);
        assert!(shot.contains(says), "{shot}");
        goes_on(&mut app);
        assert_eq!(app.page_said(), None);
    }
    crate::tui::project_files::tests::sends(&mut app, "The plan.");
    opened(&mut app, Err("No space left on device"));
    let shot = screen(&app, 80, 24);
    let why = "× can't open plan.md: No space left on device";
    assert!(shot.contains(why), "{shot}");
}

/// The answer may come once you're elsewhere.
#[test]
fn a_failure_isnt_said_under_another_document_nor_lost() {
    let mut app = on_document(1);
    let opening = opens(&mut app);
    app.pick_document(2);
    let answer = Err(GONE.to_string());
    app.update(Msg::Opened { opening, answer });
    assert_eq!(app.page_said(), None);
    let noted = app.entries().last().map(|e| e.text.clone());
    let why = "can't open GLOSSARY.md: it isn't there anymore";
    assert_eq!(noted.as_deref(), Some(why));
}
