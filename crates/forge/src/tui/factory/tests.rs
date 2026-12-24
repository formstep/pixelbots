use super::Item;
use crate::tui::app::{App, Effect, Focus, Msg, Part, Request, Screen};
use crate::tui::keys::tests::{hint_line, press, with_bots};
use crate::tui::mouse::tests::click_on;
use crate::tui::routines::{RoutineCall, RoutinesMsg};
use crate::tui::secrets::SecretCall;
use crate::tui::view::factory::tests::{acme, on};
use crate::tui::view::tests::screen;
use forge_proto::RoutineList;
use ratatui::crossterm::event::KeyCode;

const WIDE: (u16, u16) = (164, 44);
const NARROW: (u16, u16) = (80, 24);

fn bot(id: &str) -> Item {
    Item::Bot(id.into())
}

fn review() -> Item {
    Item::Routine("review-on-commit".into())
}

fn asked(call: RoutineCall) -> Effect {
    Effect::Request(Request::Routines(call))
}

/// Where the keys are on the page.
fn at(app: &App) -> (Part, Item, bool) {
    (app.factory.part, app.factory_item(), app.factory.open)
}

#[test]
fn opening_the_page_asks_for_all_it_lists() {
    let mut app = with_bots();
    let asks = [
        Effect::Request(Request::LoadRuns),
        asked(RoutineCall::Load),
        Effect::Request(Request::LoadUsage),
        Effect::Request(Request::Secrets(SecretCall::Load)),
    ];
    assert_eq!(app.show(Screen::Factory, Focus::Within), asks);
    assert_eq!(at(&app), (Part::Overview, bot("lead"), false));
}

/// Up and down go through all of it, whatever part a line is in, and stop
/// at the ends.
#[test]
fn the_arrows_go_through_every_part() {
    let mut app = acme();
    let items = app.factory_items();
    for item in &items {
        assert_eq!(app.factory_item(), *item);
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(app.factory_item(), Item::Usage, "it stops at the last");
    for item in items.iter().rev() {
        assert_eq!(app.factory_item(), *item);
        press(&mut app, KeyCode::Up);
    }
    assert_eq!(app.focus, Focus::Navigating, "up from the first");
}

/// Beside its detail an enter goes on to the newest run, and esc comes
/// back to the same line.
#[test]
fn enter_goes_to_the_newest_run_and_esc_comes_back_to_its_line() {
    for (item, newest) in [(bot("developer"), 152), (review(), 153)] {
        let mut app = on(&item, WIDE);
        let steps = Effect::Request(Request::LoadRun(newest));
        let effects = press(&mut app, KeyCode::Enter);
        let loaded = effects.iter().filter(|e| **e == steps).count();
        assert_eq!(loaded, 1, "its steps, once: {effects:?}");
        assert_eq!(app.factory.part, Part::Runs);
        assert_eq!(app.runs[app.run_cursor].number, newest);
        press(&mut app, KeyCode::Esc);
        assert_eq!(at(&app), (Part::Overview, item, false));
    }
}

/// Where only one fits, an enter shows what's picked in full first.
#[test]
fn in_a_narrow_window_enter_opens_the_detail_and_esc_the_list() {
    let mut app = on(&bot("developer"), NARROW);
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert_eq!(at(&app), (Part::Overview, bot("developer"), true));
    let text = screen(&app, NARROW.0, NARROW.1);
    assert!(text.contains("Writes the code and its tests"), "{text}");
    assert!(!text.contains("nightly-e2e"), "the list's: {text}");
    assert!(hint_line(&app).contains("esc list"), "{}", hint_line(&app));

    press(&mut app, KeyCode::Esc);
    assert_eq!(at(&app), (Part::Overview, bot("developer"), false));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.runs[app.run_cursor].number, 152);
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        at(&app),
        (Part::Overview, bot("developer"), true),
        "back to where the run was opened"
    );
}

/// A bot that never ran, a server and the day's use open nothing more, and
/// the footer says no key that would.
#[test]
fn enter_does_nothing_where_there_is_no_run() {
    for item in [bot("lead"), Item::Connection("github".into()), Item::Usage] {
        let mut app = on(&item, WIDE);
        assert!(!hint_line(&app).contains('⏎'), "{}", hint_line(&app));
        assert_eq!(press(&mut app, KeyCode::Enter), [], "{item:?}");
        assert_eq!(at(&app), (Part::Overview, item, false));
    }
}

/// `space` and `r` are a routine's keys: on anything else they do
/// nothing, and never to a routine you left.
#[test]
fn only_a_picked_routine_is_switched_or_run() {
    let mut app = on(&review(), WIDE);
    let name = || "review-on-commit".to_string();
    assert_eq!(
        press(&mut app, KeyCode::Char(' ')),
        [asked(RoutineCall::SwitchOff(name()))]
    );
    assert_eq!(
        press(&mut app, KeyCode::Char('r')),
        [asked(RoutineCall::RunNow(name()))]
    );
    for item in app.factory_items() {
        if matches!(item, Item::Routine(_)) {
            continue;
        }
        app.pick_item_of_factory(item.clone());
        assert!(!hint_line(&app).contains("space"), "{item:?}");
        for key in [' ', 'r'] {
            assert_eq!(press(&mut app, KeyCode::Char(key)), [], "{item:?} {key:?}");
        }
    }
}

/// The kill switch is there whatever is picked, also while the routines
/// aren't listed, and not while there's nothing it would stop. Pressed
/// again, or held, it never ends the pause it began.
#[test]
fn p_pauses_every_routine_and_never_lets_them_start_again() {
    let mut app = on(&bot("lead"), WIDE);
    let press_p = |app: &mut App| press(app, KeyCode::Char('p'));
    let list = app.routines.list.take().expect("listed");
    for listed in [None, Some(list.clone())] {
        app.routines.list = listed;
        assert!(hint_line(&app).contains("p pause all"));
        assert_eq!(press_p(&mut app), [asked(RoutineCall::PauseAll)]);
    }
    let paused = RoutineList {
        paused_at_ms: Some(5),
        ..list.clone()
    };
    let none = RoutineList {
        routines: Vec::new(),
        ..list
    };
    for listed in [paused, none] {
        app.update(Msg::Routines(RoutinesMsg::Listed(listed)));
        assert!(!hint_line(&app).contains("p pause all"));
        assert_eq!(press_p(&mut app), []);
    }
}

/// The kill switch as it's typed, wherever that is, shows the routines it's
/// about, with what came of it over them.
#[test]
fn pausing_them_all_by_command_opens_the_page_that_says_so() {
    for (typed, asks) in [
        ("routines pause-all", RoutineCall::PauseAll),
        ("routines resume-all", RoutineCall::ResumeAll),
    ] {
        let mut app = on(&bot("lead"), WIDE);
        app.show(Screen::Chat, Focus::Typing);
        let effects = crate::tui::commands::run(&mut app, typed);
        assert!(effects.contains(&asked(asks.clone())), "{typed}");
        assert_eq!(app.screen, Screen::Factory, "{typed}");
        assert_eq!(app.factory.part, Part::Overview, "{typed}");
        let did = RoutinesMsg::Did(asks, "It's done.".into());
        app.update(Msg::Routines(did));
        assert!(screen(&app, WIDE.0, WIDE.1).contains("It's done."));
    }
}

/// `/routines` typed before they were listed picks the first once they are,
/// unless you've gone on to something else.
#[test]
fn routines_asked_for_early_are_picked_when_they_come() {
    for moved in [false, true] {
        let mut app = on(&bot("lead"), WIDE);
        let list = app.routines.list.take().expect("listed");
        app.show(Screen::Chat, Focus::Navigating);
        app.open_routines();
        if moved {
            press(&mut app, KeyCode::Up);
        }
        app.update(Msg::Routines(RoutinesMsg::Listed(list)));
        let on_one = matches!(app.factory_item(), Item::Routine(_));
        assert_eq!(on_one, !moved, "{:?}", app.factory_item());
    }
}

/// What couldn't be read while forged was away is read again.
#[test]
fn the_page_loads_again_once_forged_is_back() {
    let connected = || Msg::Connected {
        daemon: "x".into(),
        factory: "acme".into(),
    };
    let usage = Effect::Request(Request::LoadUsage);
    let mut app = on(&bot("lead"), WIDE);
    assert!(app.update(connected()).contains(&usage));
    app.show(Screen::Chat, Focus::Navigating);
    assert!(!app.update(connected()).contains(&usage));
}

/// `factory` over the runs or the log goes back to the list, by its line
/// there.
#[test]
fn a_click_on_the_page_above_goes_back_to_the_list() {
    for (part, line) in [(Part::Runs, Item::Runs), (Part::Log, Item::Log)] {
        let mut app = on(&line, WIDE);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.factory.part, part);
        click_on(&mut app, "factory · ");
        assert_eq!(at(&app), (Part::Overview, line, false));
    }
}

/// What's picked is a thing, not a row: bots and routines come and go
/// above it. Once it's gone itself, the first line is picked.
#[test]
fn the_picked_line_stays_while_the_list_changes() {
    let mut app = on(&review(), WIDE);
    let fewer = app.bots.iter().skip(2).cloned().collect();
    app.update(Msg::Bots(fewer));
    assert_eq!(app.factory_item(), review());
    let mut list = app.routines.list.clone().expect("listed");
    list.routines.retain(|a| a.name != "review-on-commit");
    app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    assert_eq!(app.factory_item(), bot("designer"));
}

/// Each event reloads what it changes, and only while the list is shown.
#[test]
fn the_list_is_read_again_when_something_happens() {
    let usage = Effect::Request(Request::LoadUsage);
    let routines = asked(RoutineCall::Load);
    let servers = Effect::Request(Request::Secrets(SecretCall::Load));
    for (kind, reads) in [
        ("run.completed", vec![routines.clone(), usage.clone()]),
        ("routine.disabled", vec![routines.clone()]),
        ("approval.resolved", vec![usage.clone()]),
        ("factory.loaded", vec![routines, usage, servers.clone()]),
        ("mcp.connected", vec![servers.clone()]),
        ("mcp.disconnected", vec![servers.clone()]),
        ("mcp.trusted", vec![servers]),
        ("mcp.called", vec![]),
        ("message.posted", vec![]),
    ] {
        assert_eq!(App::factory_heard(kind), reads, "{kind}");
    }
}
