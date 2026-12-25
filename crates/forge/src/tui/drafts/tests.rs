//! Where what you began to write waits for you, on the forty cards of the
//! sketch.

use super::*;
use crate::tui::app::{Focus, Msg, Screen};
use crate::tui::composer::Outgoing;
use crate::tui::keys::tests::{ctrl, press, type_text};
use crate::tui::page_prompt::Said;
use crate::tui::project::Lit;
use crate::tui::project::tests::{SMALL, SMALLEST, forty, on, resize};
use crate::tui::view::tests::screen;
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
pub(crate) fn write(app: &mut App, words: &str) {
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

/// Sent from the prompt of `place`, and on its way.
fn sent(app: &mut App, place: Lit, words: &str) -> Outgoing {
    app.light(place);
    sent_from_here(app, words)
}

/// Sent from the prompt that's here, and on its way.
pub(crate) fn sent_from_here(app: &mut App, words: &str) -> Outgoing {
    press(app, KeyCode::Tab);
    type_text(app, words);
    let message = app.outgoing().expect("a message");
    press(app, KeyCode::Enter);
    app.composer.clear();
    press(app, KeyCode::Esc);
    message
}

pub(crate) fn refused(app: &mut App, message: Outgoing) {
    app.update(Msg::Posted {
        message,
        answer: Err("can't reach forged.".into()),
    });
}

/// What this TUI itself says among the messages of `place`.
fn notes(app: &mut App, place: Lit) -> Vec<String> {
    app.light(place);
    let entries = app.entries().iter().map(|e| e.text.clone());
    entries.collect()
}

/// What wasn't posted is in the prompt it was sent from, wherever you went
/// meanwhile, which says why if you're still there.
#[test]
fn a_message_that_wasnt_posted_is_that_places_draft_again() {
    for place in [Lit::Name, Lit::Card(83)] {
        let mut app = forty();
        let message = sent(&mut app, place.clone(), "Keep the comma");
        refused(&mut app, message.clone());
        assert_eq!(app.composer.text(), "Keep the comma", "{place:?}");
        let why = Said::Refused("can't reach forged.".into());
        assert_eq!(app.page_said(), Some(&why), "{place:?}");
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("── × can't reach forged"), "{shown}");
        assert_eq!(notes(&mut app, place.clone()), [""; 0], "said once");

        let mut app = forty();
        let message = sent(&mut app, place.clone(), "Keep the comma");
        app.light(Lit::Card(84));
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "for #84");
        refused(&mut app, message);
        assert_eq!(app.composer.text(), "for #84", "{place:?}");
        assert_eq!(app.page_said(), None, "{place:?}: it isn't about #84");
        press(&mut app, KeyCode::Esc);
        let says = ["forge: can't reach forged."];
        assert_eq!(notes(&mut app, place.clone()), says, "{place:?}");
        assert_eq!(app.composer.text(), "Keep the comma", "{place:?}");
    }
}

/// Over nothing you've begun there since, and it isn't lost.
#[test]
fn a_message_that_finds_another_draft_in_its_place_is_said_whole() {
    for place in [Lit::Name, Lit::Card(83)] {
        for elsewhere in [false, true] {
            let mut app = forty();
            let message = sent(&mut app, place.clone(), "Keep the comma");
            write(&mut app, "And the quotes");
            if elsewhere {
                app.light(Lit::Card(84));
            }
            refused(&mut app, message);
            assert_eq!(app.page_said(), None, "{place:?}");
            let says = ["forge: can't reach forged. You wrote: Keep the comma"];
            assert_eq!(notes(&mut app, place.clone()), says, "{place:?}");
            assert_eq!(app.composer.text(), "And the quotes", "{place:?}");
        }
    }
}

/// Beside the messages the first one's note speaks for itself: the rule goes
/// on about the draft it stands over.
#[test]
fn when_two_messages_arent_posted_the_rule_keeps_to_the_one_in_the_prompt() {
    let mut app = forty();
    let first = sent(&mut app, Lit::Name, "Keep the comma");
    let second = sent(&mut app, Lit::Name, "And the quotes");
    refused(&mut app, second);
    refused(&mut app, first);
    assert_eq!(app.composer.text(), "And the quotes");
    let why = Said::Refused("can't reach forged.".into());
    assert_eq!(app.page_said(), Some(&why));
    let says = ["forge: can't reach forged. You wrote: Keep the comma"];
    assert_eq!(notes(&mut app, Lit::Name), says);
}

/// Under 64 columns the list covers what that place says, so the prompt
/// says where it is, until the place itself is on screen.
#[test]
fn a_message_that_finds_another_draft_under_the_list_is_said_on_the_rule() {
    for (place, at) in [(Lit::Name, "in #shop"), (Lit::Card(83), "on #83")] {
        let mut app = forty();
        resize(&mut app, SMALLEST);
        let message = sent(&mut app, place.clone(), "Keep the comma");
        write(&mut app, "And the quotes");
        refused(&mut app, message.clone());
        let shown = screen(&app, SMALLEST.0, SMALLEST.1);
        let rule = format!("── × not sent, it's {at}: can't reach forged ─");
        assert!(shown.contains(&rule), "{shown}");
        assert_eq!(app.composer.text(), "And the quotes", "{at}");

        resize(&mut app, SMALL);
        assert_eq!(app.page_said(), None, "{at}: it's said beside the list");
        resize(&mut app, SMALLEST);
        assert_eq!(app.page_said(), None, "{at}: and has been");
        let says = ["forge: can't reach forged. You wrote: Keep the comma"];
        assert_eq!(notes(&mut app, place.clone()), says, "{at}");
    }
}

/// Who a message starts is asked before it goes: if that can't be said, it
/// never left the prompt.
#[test]
fn a_message_that_couldnt_be_previewed_stays_and_says_why_in_its_place() {
    let asked = |app: &mut App| {
        press(app, KeyCode::Tab);
        type_text(app, "@developer go on");
        let message = app.outgoing().expect("a message");
        press(app, KeyCode::Enter);
        message
    };
    let fails = |app: &mut App, message| {
        let answer = Err("can't reach forged.".into());
        app.update(Msg::Preview { message, answer });
    };
    let mut app = forty();
    let message = asked(&mut app);
    fails(&mut app, message);
    let why = Said::Refused("can't reach forged.".into());
    assert_eq!(app.page_said(), Some(&why));
    assert_eq!(app.composer.text(), "@developer go on");
    assert_eq!(notes(&mut app, Lit::Name), [""; 0], "said once");

    let mut app = forty();
    let message = asked(&mut app);
    press(&mut app, KeyCode::Esc);
    app.light(Lit::Card(84));
    fails(&mut app, message);
    assert_eq!((app.page_said(), app.composer.text()), (None, ""));
    assert_eq!(notes(&mut app, Lit::Card(84)), [""; 0], "it isn't #84's");
    let says = ["forge: can't reach forged."];
    assert_eq!(notes(&mut app, Lit::Name), says);
    assert_eq!(app.composer.text(), "@developer go on");
}
