//! Which tab a screen stands under, what each opens, and `^j`/`^k` through
//! the projects.

use super::*;
use crate::tui::app::Msg;
use crate::tui::keys::tests::{ctrl, hint_line, press, run, type_text, with_bots};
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
        Tab::Board,
        Tab::Files,
        Tab::Factory,
        Tab::Settings,
        Tab::Settings,
    ] {
        press(&mut app, KeyCode::Right);
        if app.screen == Screen::Board {
            // The board keeps `←/→` for its columns.
            assert_eq!(app.focus, Focus::Navigating);
        }
        assert_eq!(app.tab(), tab);
    }
}

/// There's nothing to choose between: the tab is that project's chat, and
/// no key goes to a list of one.
#[test]
fn with_one_project_the_tab_opens_on_it() {
    let mut app = with_bots();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Right);
    assert_eq!(at(&app), (Screen::Chat, "shop"));
    assert_eq!(app.tab(), Tab::Projects);
    let says = hint_line(&app);
    assert!(!says.contains("esc"), "{says}");
    press(&mut app, KeyCode::Esc);
    assert_eq!(at(&app), (Screen::Chat, "shop"), "esc has nowhere to go");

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
    assert_eq!(at(&app), (Screen::Chat, "shop"));
}

#[test]
fn the_tab_opens_where_you_left_it() {
    let mut app = in_a_project(Focus::Navigating);
    press(&mut app, KeyCode::Left);
    assert_eq!(at(&app), (Screen::Chat, LEAD_CHAT));
    press(&mut app, KeyCode::Right);
    assert_eq!(at(&app), (Screen::Chat, "web"));
    // The list of all, if that's what you left.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.screen, Screen::Projects);
    // And a bot's chat over its project.
    app.go_to_chat("shop", Focus::Navigating);
    app.open("@developer");
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    assert_eq!(at(&app), (Screen::Chat, "@developer"));
    assert_eq!(app.picked(), "shop");
}

#[test]
fn a_project_that_is_gone_isnt_opened_again() {
    let mut app = in_a_project(Focus::Navigating);
    press(&mut app, KeyCode::Left);
    app.update(listed(vec![project("docs", &[]), shop(&[])]));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.screen, Screen::Projects);
}

#[test]
fn ctrl_j_and_k_go_through_the_projects_around_the_ends_past_the_quiet_ones() {
    let mut app = in_a_project(Focus::Navigating);
    for (key, name) in [('j', "docs"), ('j', "shop"), ('k', "docs"), ('k', "web")] {
        ctrl(&mut app, key);
        assert_eq!(at(&app), (Screen::Chat, name));
        assert_eq!(app.focus, Focus::Within, "on the list there too");
    }
    // A draft goes along, and the keys stay in the prompt.
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "hi");
    ctrl(&mut app, 'j');
    assert_eq!(at(&app), (Screen::Chat, "docs"));
    assert_eq!((app.focus, app.composer.text()), (Focus::Typing, "hi"));
}

/// From another tab it's the project you were in, else the first; from the
/// list of all the one after what's lit.
#[test]
fn ctrl_j_from_elsewhere_goes_to_the_project_you_were_in() {
    let mut app = on_projects();
    press(&mut app, KeyCode::Down);
    ctrl(&mut app, 'j');
    assert_eq!(at(&app), (Screen::Chat, "docs"));
    app.show(Screen::Files, Focus::Within);
    ctrl(&mut app, 'j');
    assert_eq!(at(&app), (Screen::Chat, "docs"));
    let mut app = with_bots();
    app.update(listed(vec![project("web", &[]), shop(&[])]));
    ctrl(&mut app, 'k');
    assert_eq!(at(&app), (Screen::Chat, "shop"));
}

/// Commands are written where what comes of them is said.
#[test]
fn slash_opens_in_the_project_youre_in_and_elsewhere_in_the_leads_chat() {
    for (screen, chat) in [
        (Screen::Chat, "web"),
        (Screen::Board, "web"),
        (Screen::Projects, LEAD_CHAT),
        (Screen::Files, LEAD_CHAT),
        (Screen::Factory, LEAD_CHAT),
        (Screen::Settings, LEAD_CHAT),
    ] {
        let mut app = in_a_project(Focus::Navigating);
        app.show(screen, Focus::Within);
        press(&mut app, KeyCode::Char('/'));
        assert_eq!(at(&app), (Screen::Chat, chat), "from {screen:?}");
        assert!(app.completion().is_some());
    }
}

#[test]
fn slash_projects_board_and_chat_open_their_tabs() {
    for (command, screen, tab) in [
        ("/projects", Screen::Projects, Tab::Projects),
        ("/board", Screen::Board, Tab::Board),
        ("/chat", Screen::Chat, Tab::Lead),
    ] {
        let mut app = in_a_project(Focus::Typing);
        type_text(&mut app, command);
        press(&mut app, KeyCode::Enter);
        assert_eq!((app.screen, app.tab()), (screen, tab), "{command}");
        if screen == Screen::Board {
            assert_eq!(app.board.picked, "web", "the one you're in");
        }
    }
}

/// No list stands beside the lead's chat, and `tab` opens what waits only
/// while something does.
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
