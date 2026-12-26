//! Which tab a screen stands under and what each opens.

use super::*;
use crate::tui::app::Msg;
use crate::tui::keys::tests::{hint_line, press, run, type_text, with_bots};
use crate::tui::messages::{Place, tests::opened};
use crate::tui::overview::tests::{in_a_project, on_projects};
use crate::tui::projects::tests::{listed, project, shop};
use forge_proto::ProjectInfo;
use ratatui::crossterm::event::KeyCode;

fn at(app: &App) -> (Screen, &str) {
    (app.screen, &app.current)
}

#[test]
fn the_arrows_go_through_the_tabs_from_the_leads_chat_to_the_settings() {
    let mut app = on_projects();
    press(&mut app, KeyCode::Left);
    assert_eq!(at(&app), (Screen::Chat, LEAD_CHAT));
    assert_eq!(app.focus, Focus::Navigating);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.tab(), Tab::Lead, "the first");
    for tab in [
        Tab::Projects,
        Tab::Knowledge,
        Tab::Factory,
        Tab::Settings,
        Tab::Settings,
    ] {
        press(&mut app, KeyCode::Right);
        assert_eq!(app.tab(), tab);
    }
}

/// There's nothing to choose between: the tab is that project's page, and
/// no key goes to a list of one.
#[test]
fn with_one_project_the_tab_opens_on_it() {
    let mut app = with_bots();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Right);
    assert_eq!(at(&app), (Screen::Project, "shop"));
    assert_eq!(app.tab(), Tab::Projects);
    let says = hint_line(&app);
    assert!(!says.contains("esc"), "{says}");
    press(&mut app, KeyCode::Esc);
    assert_eq!(at(&app), (Screen::Project, "shop"), "esc has nowhere to go");

    // A second one, even a quiet one, and there's a list to go to.
    let old = ProjectInfo {
        quiet: true,
        ..project("old", &[])
    };
    app.update(listed(vec![old, shop(&["developer"])]));
    let says = hint_line(&app);
    assert!(says.contains("esc projects"), "{says}");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Projects);
    // It's gone while you look at the list: the one left is opened.
    app.update(listed(vec![shop(&["developer"])]));
    assert_eq!(at(&app), (Screen::Project, "shop"));
}

#[test]
fn the_tab_opens_where_you_left_it() {
    let mut app = in_a_project(Focus::Within);
    press(&mut app, KeyCode::Esc);
    assert_eq!(at(&app), (Screen::Project, "web"));
    press(&mut app, KeyCode::Left);
    assert_eq!(at(&app), (Screen::Chat, LEAD_CHAT));
    press(&mut app, KeyCode::Right);
    assert_eq!(at(&app), (Screen::Project, "web"));
    // The list of all, if that's what you left.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.screen, Screen::Projects);
    // And a bot's chat over its project.
    app.go_to_chat("shop", Focus::Within);
    app.open("@developer");
    app.show(Screen::Knowledge, Focus::Navigating);
    press(&mut app, KeyCode::Left);
    assert_eq!(at(&app), (Screen::Chat, "@developer"));
    assert_eq!(app.picked(), "shop");
}

#[test]
fn a_project_that_is_gone_isnt_opened_again() {
    let mut app = in_a_project(Focus::Within);
    app.show(Screen::Knowledge, Focus::Navigating);
    app.update(listed(vec![project("docs", &[]), shop(&[])]));
    press(&mut app, KeyCode::Left);
    assert_eq!(app.screen, Screen::Projects);
}

/// Commands are written where what comes of them is said.
#[test]
fn slash_opens_in_the_project_youre_in_and_elsewhere_in_the_leads_chat() {
    for (screen, chat) in [
        (Screen::Chat, "web"),
        (Screen::Project, "web"),
        (Screen::About, "web"),
        (Screen::ProjectFiles, "web"),
        (Screen::Projects, LEAD_CHAT),
        (Screen::Knowledge, LEAD_CHAT),
        (Screen::Factory, LEAD_CHAT),
        (Screen::Settings, LEAD_CHAT),
    ] {
        let mut app = in_a_project(Focus::Within);
        app.show(screen, Focus::Within);
        press(&mut app, KeyCode::Char('/'));
        assert_eq!(at(&app), (Screen::Chat, chat), "from {screen:?}");
        assert!(app.completion().is_some());
    }
}

#[test]
fn slash_projects_and_chat_open_their_tabs() {
    for (command, screen, tab) in [
        ("/projects", Screen::Projects, Tab::Projects),
        ("/chat", Screen::Chat, Tab::Lead),
    ] {
        let mut app = in_a_project(Focus::Typing);
        type_text(&mut app, command);
        press(&mut app, KeyCode::Enter);
        assert_eq!((app.screen, app.tab()), (screen, tab), "{command}");
    }
}

/// `tab` opens what waits only while something does.
#[test]
fn in_the_leads_chat_the_arrows_scroll_and_tab_opens_what_waits() {
    let mut app = opened(100, (80, 24));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Up);
    assert_ne!(app.place, Place::Newest);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.place, Place::Newest);
    assert_eq!(at(&app), (Screen::Chat, LEAD_CHAT));
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.screen, Screen::Chat, "nothing waits");

    app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
    press(&mut app, KeyCode::Tab);
    assert_eq!((app.screen, app.tab()), (Screen::Waiting, Tab::Lead));
    press(&mut app, KeyCode::Esc);
    assert_eq!(at(&app), (Screen::Chat, LEAD_CHAT));
}
