//! The number as you change it, and as it's drawn.

use super::*;
use crate::tui::app::{Focus, Msg, Screen};
use crate::tui::keys::tests::{ctrl, hint_line, press};
use crate::tui::mouse::tests::click_on;
use crate::tui::new_factory::tests::in_shop;
use crate::tui::settings::tests::{on_settings, select};
use crate::tui::view::tests::{flat, screen};

fn now(runs: u32) -> BotsAtOnce {
    BotsAtOnce {
        runs,
        most: 6,
        problem: None,
    }
}

/// forged says that `runs` work at once.
pub(crate) fn told(runs: u32) -> Msg {
    Msg::BotsAtOnce(Ok(now(runs)))
}

/// On its line, where 4 work at once.
fn on_it() -> App {
    let mut app = on_settings();
    select(&mut app, Setting::AtOnce);
    app
}

fn typing() -> App {
    let mut app = on_it();
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert_eq!(app.at_once.typed(), Some(4));
    app
}

fn sent(runs: u32) -> [Effect; 1] {
    [Effect::Request(Request::SetBotsAtOnce(runs))]
}

/// The row as it's drawn at every width it has to fit.
fn shows(app: &App, value: &str) {
    for width in [60, 80, 120] {
        let shown = screen(app, width, 40);
        let row = format!(" › bots at once                {value}");
        assert!(shown.lines().any(|line| line == row), "{row}\n{shown}");
        let says = "The others wait their turn, and a lower number stops nobody at work.";
        assert!(flat(&shown).contains(says), "{shown}");
    }
}

#[test]
fn only_the_second_enter_sends_the_number_and_the_row_says_what_forged_kept() {
    let mut app = on_it();
    shows(&app, "4");
    assert!(hint_line(&app).contains("⏎ change"), "{}", hint_line(&app));
    press(&mut app, KeyCode::Enter);
    shows(&app, "4▏");
    assert_eq!(hint_line(&app), "1–6 number · ⏎ keep it · esc cancel");
    assert_eq!(press(&mut app, KeyCode::Char('2')), []);
    shows(&app, "2▏");
    assert_eq!(press(&mut app, KeyCode::Enter), sent(2));

    shows(&app, "4");
    assert!(!hint_line(&app).contains('⏎'), "{}", hint_line(&app));
    assert_eq!(press(&mut app, KeyCode::Enter), [], "it's on its way");
    assert_eq!(app.at_once.typed(), None);
    app.update(Msg::BotsAtOnceSet(Ok(now(2))));
    shows(&app, "2");
    assert!(hint_line(&app).contains("⏎ change"), "{}", hint_line(&app));
}

#[test]
fn the_keys_go_from_one_to_the_most_and_no_further() {
    let mut app = typing();
    for (key, runs) in [
        (KeyCode::Up, 5),
        (KeyCode::Up, 6),
        (KeyCode::Up, 6),
        (KeyCode::Char('1'), 1),
        (KeyCode::Down, 1),
        (KeyCode::Char('0'), 1),
        (KeyCode::Char('7'), 1),
        (KeyCode::Char('x'), 1),
        (KeyCode::Char(' '), 1),
        (KeyCode::Tab, 1),
        (KeyCode::BackTab, 1),
        (KeyCode::Backspace, 1),
        (KeyCode::Char('3'), 3),
    ] {
        assert_eq!(press(&mut app, key), [], "{key:?}");
        assert_eq!(app.at_once.typed(), Some(runs), "{key:?}");
    }
    ctrl(&mut app, '5');
    assert_eq!(app.at_once.typed(), Some(3));
}

#[test]
fn what_isnt_sent_is_dropped_and_the_same_number_isnt_sent() {
    type Way = (&'static str, fn(&mut App));
    let ways: [Way; 6] = [
        ("esc", |app| assert_eq!(press(app, KeyCode::Esc), [])),
        ("another page", |app| {
            app.show(Screen::Knowledge, Focus::Within);
            app.show(Screen::Settings, Focus::Within);
        }),
        ("a click", |app| {
            click_on(app, "the mouse");
        }),
        ("the connection", |app| {
            app.update(Msg::Disconnected);
        }),
        ("no factory once it's back", |app| {
            app.update(Msg::Disconnected);
            press(app, KeyCode::Enter);
            assert_eq!(app.at_once.typed(), Some(4), "it's still known");
            app.update(Msg::NoFactory(in_shop()));
        }),
        ("no answer", |app| {
            app.update(Msg::BotsAtOnce(Err("no".into())));
        }),
    ];
    for (way, drop) in ways {
        let mut app = typing();
        press(&mut app, KeyCode::Char('6'));
        drop(&mut app);
        assert_eq!(app.at_once.change, Change::None, "{way}");
        assert_eq!(app.screen, Screen::Settings, "{way}");
        let keys = hint_line(&app);
        assert!(!keys.contains("number"), "{way}: {keys}");
    }
    let mut app = typing();
    press(&mut app, KeyCode::Char('6'));
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert_eq!(app.at_once.change, Change::None);
}

/// Neither says how many there are, so no key guesses.
#[test]
fn a_number_that_isnt_known_says_so_and_takes_no_key() {
    let why = "forged: refused";
    for (number, value) in [
        (Number::Loading, "loading…"),
        (Number::Failed(why.into()), "× forged: refused"),
    ] {
        let mut app = on_it();
        app.at_once.number = number;
        shows(&app, value);
        assert!(!hint_line(&app).contains('⏎'), "{}", hint_line(&app));
        for key in [KeyCode::Enter, KeyCode::Char(' ')] {
            assert_eq!(press(&mut app, key), []);
            assert_eq!(app.at_once.change, Change::None);
        }
    }
}

/// The same number then takes its place.
#[test]
fn a_number_in_local_toml_that_cant_be_is_said_until_you_set_one() {
    let mut app = on_it();
    let problem = Some("local.toml says 9; it has to be 1 to 6".into());
    app.update(Msg::BotsAtOnce(Ok(BotsAtOnce { problem, ..now(4) })));
    let says = "bots at once 4 × local.toml says 9; it has to be 1 to 6";
    for width in [60, 80, 120] {
        let shown = screen(&app, width, 40);
        assert!(flat(&shown).contains(says), "{shown}");
    }
    press(&mut app, KeyCode::Enter);
    shows(&app, "4▏");
    assert_eq!(press(&mut app, KeyCode::Enter), sent(4));
    app.update(Msg::BotsAtOnceSet(Ok(now(4))));
    assert!(!screen(&app, 80, 40).contains("local.toml"));
}

#[test]
fn a_number_that_isnt_kept_leaves_the_old_one_and_says_why() {
    let refuse = |app: &mut App| {
        press(app, KeyCode::Char('2'));
        assert_eq!(press(app, KeyCode::Enter), sent(2));
    };
    let why = "can't write local.toml: No space left on device";
    let mut app = typing();
    refuse(&mut app);
    app.update(Msg::BotsAtOnceSet(Err(why.into())));
    for width in [60, 80, 120] {
        let shown = flat(&screen(&app, width, 40));
        assert!(
            shown.contains(&format!("bots at once 4 × {why}")),
            "{shown}"
        );
    }
    press(&mut app, KeyCode::Enter);
    shows(&app, "4▏");

    // You've left Settings by then: the chat says it.
    refuse(&mut app);
    app.show(Screen::Chat, Focus::Navigating);
    app.update(Msg::BotsAtOnceSet(Err(why.into())));
    assert!(flat(&screen(&app, 80, 40)).contains(why));
}

/// Until you set one it's `forge.toml`'s, which may have changed.
#[test]
fn it_loads_with_the_page_and_when_the_factory_does() {
    let mut app = on_it();
    let load = Effect::Request(Request::LoadBotsAtOnce);
    app.show(Screen::Knowledge, Focus::Within);
    assert!(app.show(Screen::Settings, Focus::Within).contains(&load));
    let loaded = forge_proto::EventRecord {
        seq: 1,
        factory: "acme".into(),
        ts_ms: 0,
        kind: "factory.loaded".into(),
        subject: String::new(),
        data: serde_json::json!({}),
    };
    assert!(app.update(Msg::Event(loaded)).contains(&load));
    let connected = Msg::Connected {
        daemon: "1".into(),
        factory: "acme".into(),
    };
    assert!(app.update(connected).contains(&load));
}
