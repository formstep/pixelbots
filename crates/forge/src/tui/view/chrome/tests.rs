use super::super::tests::{app, flat, screen};
use crate::tui::app::{App, Effect, Focus, Msg, Part, Request, Screen};
use crate::tui::keys::tests::{press, run, type_text};
use forge_proto::RunStatus;
use ratatui::crossterm::event::KeyCode;

fn footer(app: &App, width: u16, height: u16) -> String {
    let text = screen(app, width, height);
    text.lines().last().expect("a footer").to_string()
}

/// `/git` lists the snapshots and puts one back, though no page shows them.
#[test]
fn git_is_a_command_and_no_place() {
    let mut app = app();
    app.show(Screen::Chat, Focus::Typing);
    let text = screen(&app, 120, 24);
    assert!(!text.contains("git"), "{text}");
    type_text(&mut app, "/git");
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Effect::Request(Request::GitSnapshots)]
    );
}

#[test]
fn no_factory_yet_isnt_shown_as_a_lost_daemon() {
    let mut app = App::default();
    app.update(Msg::NoFactory(crate::tui::new_factory::tests::in_shop()));
    let footer = footer(&app, 80, 24);
    assert!(footer.ends_with("○ no factory yet"), "{footer}");
}

/// The footer says so for as long as it runs, the chat once what to do.
#[test]
fn another_build_of_forged_is_said_until_it_is_gone() {
    let mut app = app();
    let how = "`forge daemon install` starts this one's";
    app.update(Msg::AnotherBuild(how.into()));
    app.update(Msg::AnotherBuild(how.into()));
    let text = screen(&app, 80, 24);
    let said = text.matches("this one's").count();
    assert_eq!(said, 1, "{text}");
    let wide = footer(&app, 80, 24);
    assert!(wide.ends_with("! another build of Forge runs"), "{wide}");
    let small = footer(&app, 60, 20);
    assert!(small.contains("! another build"), "{small}");
    app.update(Msg::Disconnected);
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    let text = screen(&app, 80, 24);
    assert!(text.contains("● Forge is on"), "{text}");
}

/// It isn't off, and waiting for it won't help: you open forge again.
#[test]
fn a_forged_of_another_version_says_to_open_forge_again() {
    let mut app = app();
    app.update(Msg::Disconnected);
    app.update(Msg::AnotherVersion);
    app.update(Msg::AnotherVersion);
    let text = flat(&screen(&app, 80, 24));
    let said = text.matches("/quit, then open `forge` again").count();
    assert_eq!(said, 1, "{text}");
    for (width, says) in [
        (164, "! another version of Forge runs · open it again"),
        (80, "! another version of Forge runs"),
        (60, "! open it again"),
    ] {
        let footer = footer(&app, width, 24);
        assert!(footer.ends_with(says), "{footer}");
    }
    app.go_to_project("shop");
    let text = flat(&screen(&app, 80, 24));
    assert!(
        text.contains("Another version of Forge runs now."),
        "{text}"
    );
    app.show(Screen::Chat, Focus::Typing);
    type_text(&mut app, "/quit");
    let effects = press(&mut app, KeyCode::Enter);
    assert_eq!(effects, [Effect::Quit], "it closes without a forged to ask");
}

#[test]
fn a_lost_daemon_is_shown_in_the_footer() {
    let mut app = app();
    app.update(Msg::Disconnected);
    for (width, says) in [
        (164, "× Forge stopped · waiting for it…"),
        (80, "× Forge stopped · waiting for it…"),
        (60, "× off"),
    ] {
        let footer = footer(&app, width, 24);
        assert!(footer.ends_with(says), "{footer}");
        assert!(footer.starts_with("   ⏎ send"), "{footer}");
    }
}

/// How many bots work, and what waits on you, is said elsewhere.
#[test]
fn the_footer_says_of_forge_only_that_its_on() {
    let mut app = app();
    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
    for part in [Part::Overview, Part::Runs, Part::Log] {
        app.open_part(part);
        for width in [80, 164] {
            let footer = footer(&app, width, 40);
            let (_, state) = footer.rsplit_once("  ").expect("the state");
            assert!(
                ["● Forge is on", "● on"].contains(&state.trim()),
                "{footer}"
            );
        }
    }
}
