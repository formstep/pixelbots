//! What the page of all projects lists, what's lit of it and what each of
//! its keys does.

use super::*;
use crate::tui::app::Msg;
use crate::tui::keys::tests::{hint_line, press, type_text, with_bots};
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::tabs::Tab;
use forge_proto::LEAD_CHAT;

/// `shop`, `web` and `docs`, and two that are quiet, `older` used a day
/// before `old`.
fn some() -> Vec<ProjectInfo> {
    let quiet = [("older", 1), ("old", 2)].map(|(name, day)| ProjectInfo {
        quiet: true,
        last_at_ms: day * 86_400_000,
        ..project(name, &[])
    });
    let mut all = vec![project("docs", &[]), project("web", &[])];
    all.extend(quiet);
    all.push(shop(&["developer"]));
    all
}

/// The page with some projects, the first lit.
pub(crate) fn on_projects() -> App {
    let mut app = with_bots();
    app.update(listed(some()));
    app.go_to_tab(Tab::Projects, Focus::Within);
    assert_eq!(app.screen, Screen::Projects);
    app
}

/// `shop` and thirteen more, on their page.
pub(crate) fn many() -> App {
    let mut app = with_bots();
    let others = (1..=13).map(|n| project(&format!("p-{n}"), &["developer"]));
    app.update(listed(others.chain([shop(&["developer"])]).collect()));
    app.go_to_tab(Tab::Projects, Focus::Within);
    app
}

/// `web`'s chat, one of several projects', with the keys on `focus`.
pub(crate) fn in_a_project(focus: Focus) -> App {
    let mut app = on_projects();
    app.go_to_chat("web", focus);
    app
}

fn names(app: &App) -> Vec<&str> {
    let projects = app.overview_projects().into_iter();
    projects.map(|project| project.name.as_str()).collect()
}

fn lit(app: &App) -> String {
    app.overview_lit().unwrap_or_else(|| "none".into())
}

/// `app` in a terminal of 80 by 24.
fn small(mut app: App) -> App {
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    app
}

#[test]
fn the_main_one_is_first_then_the_newest_and_the_quiet_ones_stand_last() {
    let app = on_projects();
    assert_eq!(names(&app), ["shop", "web", "docs", "old", "older"]);
    assert_eq!(lit(&app), "shop");
}

#[test]
fn the_arrows_go_through_the_list_and_stop_at_its_ends() {
    let mut app = on_projects();
    press(&mut app, KeyCode::Up);
    assert_eq!((app.focus, &*lit(&app)), (Focus::Within, "shop"));
    for name in ["web", "docs", "old", "older", "older"] {
        press(&mut app, KeyCode::Down);
        assert_eq!(lit(&app), name);
    }
    press(&mut app, KeyCode::Home);
    assert_eq!(lit(&app), "shop");
    press(&mut app, KeyCode::End);
    assert_eq!(lit(&app), "older");
}

#[test]
fn enter_opens_the_lit_project_and_esc_comes_back_to_it() {
    let mut app = on_projects();
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.screen, &*app.current), (Screen::Project, "web"));
    assert_eq!((app.focus, app.tab()), (Focus::Within, Tab::Projects));
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, &*lit(&app)), (Screen::Projects, "web"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Projects, "nothing is further out");
}

#[test]
fn page_keys_go_as_many_on_as_are_in_view() {
    let mut app = small(many());
    press(&mut app, KeyCode::PageDown);
    let shown = app.overview_at().expect("one is lit");
    assert!(shown > 1);
    press(&mut app, KeyCode::PageUp);
    assert_eq!(app.overview_at(), Some(0));
    for project in &mut app.projects.list {
        project.about = "What it's about.".into();
    }
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.overview_at(), Some(shown - 1), "each has a row more");
}

/// The footer says `/ commands` only where the prompt doesn't.
#[test]
fn the_footer_leaves_the_commands_to_the_empty_prompt() {
    let says = |app: &App| {
        let hints = hint_line(app);
        assert!(hints.contains("! shell"), "the prompt never does: {hints}");
        hints.contains("/ commands")
    };
    let sized = |width| {
        let mut app = on_projects();
        app.update(Msg::Resized { width, height: 40 });
        app
    };
    let mut app = sized(120);
    assert!(!says(&app), "it's in the prompt");
    press(&mut app, KeyCode::BackTab);
    assert!(!app.prompt_shown());
    assert!(says(&app), "the prompt is hidden");
    press(&mut app, KeyCode::BackTab);
    assert!(!says(&app), "it's back");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "what's next?");
    press(&mut app, KeyCode::Esc);
    assert!(says(&app), "a draft is in its place");
    assert!(says(&sized(50)), "it's cut from a narrow prompt");
}

/// Another project takes no key from the one that's lit.
#[test]
fn whats_lit_stays_lit_as_projects_come_and_go() {
    let mut app = on_projects();
    press(&mut app, KeyCode::Down);
    let mut more = some();
    more.push(project("new", &[]));
    app.update(listed(more));
    assert_eq!(names(&app)[1], "new");
    assert_eq!(lit(&app), "web");
    // It's gone: another is lit, and the page is still there.
    let mut fewer = some();
    fewer.retain(|project| project.name != "web");
    app.update(listed(fewer));
    assert_eq!((app.screen, &*lit(&app)), (Screen::Projects, "docs"));
}

/// What you write under the page goes to the lead's chat, whichever project
/// is lit, and says where it's from.
#[test]
fn a_message_from_the_page_goes_to_the_lead() {
    let mut app = on_projects();
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "what's next?");
    let message = app.outgoing().expect("the lead's");
    assert_eq!(message.channel, LEAD_CHAT);
    assert_eq!(message.whole(), "what's next?\nfrom projects");
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, app.focus), (Screen::Projects, Focus::Within));
}

#[test]
fn a_click_lights_a_project_and_a_second_opens_it() {
    use crate::tui::mouse::tests::click_on;
    let mut app = small(on_projects());
    click_on(&mut app, "docs");
    assert_eq!((app.screen, &*lit(&app)), (Screen::Projects, "docs"));
    click_on(&mut app, "docs");
    assert_eq!((app.screen, &*app.current), (Screen::Project, "docs"));
}
