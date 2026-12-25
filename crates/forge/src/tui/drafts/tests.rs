//! Where what you began to write waits for you, on the forty cards of the
//! sketch.

use super::*;
use crate::tui::app::{Focus, Msg, Screen};
use crate::tui::composer::Posted;
use crate::tui::keys::tests::{ctrl, press, type_text};
use crate::tui::project::Lit;
use crate::tui::project::tests::{forty, on};
use ratatui::crossterm::event::KeyCode;

/// Everything you've written and not sent, by where it goes.
pub(crate) fn all(app: &App) -> Vec<(String, String, ComposerMode)> {
    let here = (&app.drafts.of, &app.composer);
    let written = app.drafts.kept.iter().chain([here]);
    let written = written.filter(|(_, draft)| !draft.is_empty());
    let mut all: Vec<_> = written
        .map(|(of, draft)| (of.clone(), draft.text().to_string(), draft.mode()))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// `words` written in the prompt of the list's lit row, and back on it.
fn write(app: &mut App, words: &str) {
    press(app, KeyCode::Tab);
    type_text(app, words);
    press(app, KeyCode::Esc);
}

#[test]
fn each_card_and_the_project_keep_what_you_began_there() {
    let mut app = forty();
    write(&mut app, "for shop");
    on(&mut app, 83);
    assert_eq!(app.composer.text(), "", "a card's prompt is its own");
    write(&mut app, "for #83");
    on(&mut app, 84);
    write(&mut app, "for #84");

    on(&mut app, 83);
    assert_eq!(app.composer.text(), "for #83");
    app.light(Lit::Name);
    assert_eq!(app.composer.text(), "for shop");
    app.go_to_chat("csv-export", Focus::Within);
    assert_eq!(app.composer.text(), "");
    app.go_to_chat("shop", Focus::Within);
    on(&mut app, 84);
    assert_eq!(app.composer.text(), "for #84");
}

/// They all write to the lead, so it's one message wherever you go on.
#[test]
fn the_pages_that_write_to_the_lead_share_his() {
    let mut app = forty();
    app.show(Screen::Files, Focus::Within);
    write(&mut app, "split");
    app.show(Screen::Settings, Focus::Within);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, " it");
    app.go_to_chat(LEAD_CHAT, Focus::Typing);
    assert_eq!(app.composer.text(), "split it");
    app.go_to_chat("shop", Focus::Within);
    assert_eq!(app.composer.text(), "", "a project's is its own");
}

/// It's the lead who reads both, but a card's bot reads what's for it.
#[test]
fn from_one_project_to_the_next_a_message_goes_along_but_never_off_a_card() {
    let mut app = forty();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "how far is it?");
    ctrl(&mut app, 'j');
    let at = (app.project_page(), app.focus, app.composer.text());
    assert_eq!(at, (Some("csv-export"), Focus::Typing, "how far is it?"));
    ctrl(&mut app, 'k');
    assert_eq!(app.composer.text(), "how far is it?");
    app.composer.clear();

    on(&mut app, 83);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "for #83");
    ctrl(&mut app, 'j');
    let at = (app.project_page(), app.focus, app.composer.text());
    assert_eq!(at, (Some("csv-export"), Focus::Typing, ""));
    app.go_to_chat("shop", Focus::Within);
    assert_eq!(app.composer.text(), "for #83", "and #83 is lit there still");
}

/// Two messages are never made one, nor is one lost.
#[test]
fn a_draft_that_is_there_already_stays_there() {
    let mut app = forty();
    app.go_to_chat("csv-export", Focus::Typing);
    type_text(&mut app, "for csv-export");
    app.go_to_chat("shop", Focus::Typing);
    type_text(&mut app, "for shop");
    ctrl(&mut app, 'j');
    assert_eq!(app.composer.text(), "for csv-export");
    ctrl(&mut app, 'j');
    assert_eq!(app.composer.text(), "for shop");
}

/// What wasn't posted is in the prompt it was sent from, wherever you went
/// meanwhile, and over nothing you've begun there since.
#[test]
fn a_message_that_wasnt_posted_is_that_places_draft_again() {
    let refused = |app: &mut App| {
        on(app, 83);
        write(app, "Keep the comma");
        let message = app.outgoing().expect("the card's");
        press(app, KeyCode::Tab);
        press(app, KeyCode::Enter);
        assert!(app.composer.is_empty(), "it's on its way");
        message
    };
    let answer = || -> Result<Posted, String> { Err("can't reach forged".into()) };
    let mut app = forty();
    let message = refused(&mut app);
    on(&mut app, 84);
    app.update(Msg::Posted {
        message,
        answer: answer(),
    });
    assert_eq!(app.composer.text(), "", "not on another card");
    on(&mut app, 83);
    assert_eq!(app.composer.text(), "Keep the comma");

    let mut app = forty();
    let message = refused(&mut app);
    write(&mut app, "And the quotes");
    app.update(Msg::Posted {
        message,
        answer: answer(),
    });
    assert_eq!(app.composer.text(), "And the quotes");
}
