use super::Item;
use crate::tui::app::{App, Effect, Focus, Msg, Part, Request, Screen};
use crate::tui::automations::{AutomationCall, AutomationsMsg};
use crate::tui::keys::tests::{hint_line, press, with_bots};
use crate::tui::mouse::tests::click_on;
use crate::tui::secrets::SecretCall;
use crate::tui::view::factory::tests::{acme, on};
use crate::tui::view::tests::screen;
use ratatui::crossterm::event::KeyCode;

const WIDE: (u16, u16) = (164, 44);
const NARROW: (u16, u16) = (80, 24);

fn bot(id: &str) -> Item {
    Item::Bot(id.into())
}

fn review() -> Item {
    Item::Automation("review-on-commit".into())
}

fn asked(call: AutomationCall) -> Effect {
    Effect::Request(Request::Automations(call))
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
        asked(AutomationCall::Load),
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
    assert!(text.contains("today    238k tokens"), "{text}");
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

/// `space` and `r` are an automation's keys: on anything else they do
/// nothing, and never to an automation you left.
#[test]
fn only_a_picked_automation_is_switched_or_run() {
    let mut app = on(&review(), WIDE);
    let name = || "review-on-commit".to_string();
    assert_eq!(
        press(&mut app, KeyCode::Char(' ')),
        [asked(AutomationCall::SwitchOff(name()))]
    );
    assert_eq!(
        press(&mut app, KeyCode::Char('r')),
        [asked(AutomationCall::RunNow(name()))]
    );
    for item in app.factory_items() {
        if matches!(item, Item::Automation(_)) {
            continue;
        }
        app.pick_item_of_factory(item.clone());
        assert!(!hint_line(&app).contains("space"), "{item:?}");
        for key in [' ', 'r'] {
            assert_eq!(press(&mut app, KeyCode::Char(key)), [], "{item:?} {key:?}");
        }
    }
}

/// The kill switch is there whatever is picked, and not while there's
/// nothing it would stop.
#[test]
fn p_pauses_every_automation_and_lets_them_start_again() {
    let mut app = on(&bot("lead"), WIDE);
    assert!(hint_line(&app).contains("p pause all"));
    let press_p = |app: &mut App| press(app, KeyCode::Char('p'));
    assert_eq!(press_p(&mut app), [asked(AutomationCall::PauseAll)]);
    let mut list = app.automations.list.clone().expect("listed");
    list.paused_at_ms = Some(5);
    app.update(Msg::Automations(AutomationsMsg::Listed(list.clone())));
    assert!(hint_line(&app).contains("p let all start"));
    assert_eq!(press_p(&mut app), [asked(AutomationCall::ResumeAll)]);
    list.automations.clear();
    app.update(Msg::Automations(AutomationsMsg::Listed(list)));
    assert!(!hint_line(&app).contains("p let all start"));
    assert_eq!(press_p(&mut app), []);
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

/// What's picked is a thing, not a row: bots and automations come and go
/// above it. Once it's gone itself, the first line is picked.
#[test]
fn the_picked_line_stays_while_the_list_changes() {
    let mut app = on(&review(), WIDE);
    let fewer = app.bots.iter().skip(2).cloned().collect();
    app.update(Msg::Bots(fewer));
    assert_eq!(app.factory_item(), review());
    let mut list = app.automations.list.clone().expect("listed");
    list.automations.retain(|a| a.name != "review-on-commit");
    app.update(Msg::Automations(AutomationsMsg::Listed(list)));
    assert_eq!(app.factory_item(), bot("designer"));
}

/// Each event reloads what it changes, and only while the list is shown.
#[test]
fn the_list_is_read_again_when_something_happens() {
    let usage = Effect::Request(Request::LoadUsage);
    let automations = asked(AutomationCall::Load);
    for (kind, reads) in [
        ("run.completed", vec![automations.clone(), usage.clone()]),
        ("automation.disabled", vec![automations.clone()]),
        ("approval.resolved", vec![usage.clone()]),
        (
            "factory.loaded",
            vec![
                automations,
                usage,
                Effect::Request(Request::Secrets(SecretCall::Load)),
            ],
        ),
        ("message.posted", vec![]),
    ] {
        assert_eq!(App::factory_heard(kind), reads, "{kind}");
    }
}
