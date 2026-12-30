//! What `⏎` opens on a page, and what the page says came of it.

use super::*;
use crate::tui::app::{Focus, Msg};
use crate::tui::keys::tests::{hint_line, press, with_bots};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::{knowledge, of_the_project};
use crate::tui::mouse::tests::click_on;
use crate::tui::project_files::tests as files;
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
fn opened(app: &mut App, answer: Result<Opened, &str>) {
    let lit = opens(app).lit;
    let answer = answer.map_err(String::from);
    app.update(Msg::Opened { lit, answer });
}

const GONE: &str = "it isn't there any more";
const A_COPY: Result<Opened, &str> = Ok(Opened::Copy(Copied::ProjectFile));

#[test]
fn enter_opens_the_lit_document_where_its_listed() {
    for (id, home, path, name) in [
        (1, Home::Factory, "knowledge/GLOSSARY.md", "GLOSSARY.md"),
        (
            2,
            Home::Factory,
            "knowledge/adr/0001-sqlite.md",
            "0001-sqlite.md",
        ),
        (4, Home::MainProject, "PRODUCT.md", "PRODUCT.md"),
    ] {
        let mut app = on_document(id);
        assert!(hint_line(&app).starts_with("↑/↓ document · ⏎ open · "));
        let of = |text: Option<&str>| Opening {
            lit: Lit {
                row: Row::Document(id),
                name: name.into(),
            },
            from: Source::Document {
                home,
                path: path.into(),
                text: text.map(String::from),
            },
        };
        assert_eq!(opens(&mut app), of(None));
        // A copy gets the text forged cleared of its secrets.
        let text = Ok("Use [redacted].".into());
        app.update(Msg::Knowledge(KnowledgeMsg::Shown { id, text }));
        assert_eq!(opens(&mut app), of(Some("Use [redacted].")));
        let text = Err("it isn't text".into());
        app.update(Msg::Knowledge(KnowledgeMsg::Shown { id, text }));
        assert_eq!(opens(&mut app), of(None));
    }
    let mut app = on_document(1);
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(Vec::new())));
    assert_eq!(press(&mut app, KeyCode::Enter), [], "nothing is lit");
    assert!(!hint_line(&app).contains('⏎'));
}

#[test]
fn what_came_of_a_document_is_said_on_its_page() {
    let mut app = on_document(1);
    opened(&mut app, Ok(Opened::Itself));
    assert_eq!(app.page_said(), None, "the editor shows it");
    for (answer, says) in [
        (Err(GONE), "── × not opened: it isn't there any more ──"),
        (
            Ok(Opened::Copy(Copied::NotMarkdown)),
            "── opened a copy to read · the file isn't plain Markdown ──",
        ),
    ] {
        opened(&mut app, answer);
        let shot = screen(&app, 80, 24);
        assert!(shot.contains(says), "{shot}");
    }
}

/// forged clears a text of its secrets, and the copy has that one, never
/// what the database holds.
#[test]
fn enter_opens_a_copy_of_the_text_a_projects_file_shows() {
    let mut app = files::opened(3);
    files::sends(&mut app, "Use [redacted].");
    let copy = Opening {
        lit: Lit {
            row: Row::File(7),
            name: "websites.md".into(),
        },
        from: Source::File {
            text: "Use [redacted].".into(),
        },
    };
    assert_eq!(opens(&mut app), copy);
    // A newer version is on its way: the copy is what you read.
    let mut listed = files::four();
    listed[0].newest.version = 10;
    files::listed(&mut app, listed);
    assert_eq!(opens(&mut app), copy);
}

#[test]
fn a_file_without_its_text_opens_nothing() {
    let mut app = files::opened(3);
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Enter), [], "it loads");
    files::unread(&mut app, "the database is busy");
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert!(!hint_line(&app).contains('⏎'));
}

#[test]
fn what_came_of_a_projects_file_is_said_on_its_page() {
    let mut app = files::opened(60);
    let full = "No space left on device";
    for (answer, says) in [
        (
            A_COPY,
            "── opened a copy to read · a bot changes the file ──",
        ),
        (Err(full), "── × not opened: No space left on device ──"),
    ] {
        opened(&mut app, answer);
        let shot = screen(&app, 80, 24);
        assert!(shot.contains(says), "{shot}");
    }
}

/// Also one that isn't the list's own, as `pgdn`.
#[test]
fn its_said_until_the_next_key() {
    for mut app in [on_document(1), files::opened(60)] {
        for key in [
            KeyCode::PageDown,
            KeyCode::PageUp,
            KeyCode::Home,
            KeyCode::Char('x'),
            KeyCode::Tab,
        ] {
            opened(&mut app, Err(GONE));
            assert!(app.page_said().is_some());
            press(&mut app, key);
            assert_eq!(app.page_said(), None, "{:?}, {key}", app.screen);
        }
    }
}

/// It names no file, so it would be about the wrong one.
#[test]
fn its_said_of_no_other_row() {
    let mut app = files::opened(60);
    opened(&mut app, A_COPY);
    click_on(&mut app, "plan.md");
    assert_eq!(app.page_said(), None);

    let mut app = on_document(1);
    opened(&mut app, Err(GONE));
    // It's gone from the list too, and the next one is lit.
    let listed = knowledge().split_off(1);
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
    assert_eq!(app.page_said(), None);
}

/// The answer may come once you're elsewhere.
#[test]
fn a_failure_isnt_said_under_another_document_nor_lost() {
    let mut app = on_document(1);
    let lit = opens(&mut app).lit;
    app.pick_document(2);
    let answer = Err(GONE.to_string());
    app.update(Msg::Opened { lit, answer });
    assert_eq!(app.page_said(), None);
    let noted = app.entries().last().map(|e| e.text.clone());
    let why = "can't open GLOSSARY.md: it isn't there any more";
    assert_eq!(noted.as_deref(), Some(why));
}
