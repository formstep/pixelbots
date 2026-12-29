use super::{FactoryPage, Item};
use crate::tui::app::{App, Effect, Focus, Msg, Part, Request, Screen};
use crate::tui::keys::tests::{hint_line, press, with_bots};
use crate::tui::mouse::tests::click_on;
use crate::tui::routines::{RoutineCall, RoutinesMsg};
use crate::tui::secrets::{SecretCall, SecretsMsg};
use crate::tui::stands;
use crate::tui::view::factory::tests::{acme, on};
use crate::tui::view::tests::{detail, screen};
use forge_proto::{RoutineList, RoutineSwitch, RunStatus, RunSummary};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const WIDE: (u16, u16) = (164, 44);
const NARROW: (u16, u16) = (80, 24);

fn routine(name: &str) -> Item {
    Item::Routine(name.into())
}

fn review() -> Item {
    routine("review-on-commit")
}

fn asked(call: RoutineCall) -> Effect {
    Effect::Request(Request::Routines(call))
}

/// Where the keys are on the page.
fn at(app: &App) -> (Part, Option<Item>, bool) {
    (app.factory.part, app.factory_item(), app.factory.open)
}

/// [`at`] with `item` picked in the list `part`.
fn picked(part: Part, item: Item, open: bool) -> (Part, Option<Item>, bool) {
    (part, Some(item), open)
}

#[test]
fn opening_the_page_asks_for_all_it_lists() {
    let mut app = with_bots();
    let asks = [
        Effect::Request(Request::LoadRuns),
        asked(RoutineCall::Load),
        Effect::Request(Request::LoadUsage),
        Effect::Request(Request::Secrets(SecretCall::Load)),
        Effect::Request(Request::LoadLimits),
    ];
    assert_eq!(app.show(Screen::Factory, Focus::Within), asks);
    assert_eq!(
        at(&app),
        picked(Part::Overview, Item::Page(Part::Routines), false)
    );
}

/// Up and down go through all of it, whatever part a line is in, and stop
/// at the ends.
#[test]
fn the_arrows_go_through_every_part() {
    for part in [Part::Overview, Part::Routines, Part::Connections] {
        let mut app = acme();
        app.open_part(part);
        let items = app.factory_items();
        for item in &items {
            assert_eq!(app.factory_item().as_ref(), Some(item));
            press(&mut app, KeyCode::Down);
        }
        assert_eq!(app.factory_item().as_ref(), items.last(), "it stops there");
        for item in items.iter().rev() {
            assert_eq!(app.factory_item().as_ref(), Some(item));
            press(&mut app, KeyCode::Up);
        }
        assert_eq!(app.factory_item().as_ref(), items.first(), "and there");
        assert_eq!(app.factory.part, part);
    }
}

/// Beside its detail an enter goes on to its run, and esc comes back to the
/// same line of the same list.
#[test]
fn enter_goes_to_the_run_and_esc_comes_back_to_its_line() {
    for (item, part, run) in [
        (Item::Run(150), Part::Overview, 150),
        (review(), Part::Routines, 153),
    ] {
        let mut app = on(&item, WIDE);
        let steps = Effect::Request(Request::LoadRun(run));
        let effects = press(&mut app, KeyCode::Enter);
        let loaded = effects.iter().filter(|e| **e == steps).count();
        assert_eq!(loaded, 1, "its steps, once: {effects:?}");
        assert_eq!(app.factory.part, Part::Runs);
        assert_eq!(app.runs[app.run_cursor].number, run);
        let back = format!("esc {}", part.name());
        assert!(hint_line(&app).contains(&back), "{}", hint_line(&app));
        press(&mut app, KeyCode::Esc);
        assert_eq!(at(&app), picked(part, item, false));
    }
}

/// Each line under `factory` opens the list of all there are, and esc comes
/// back to it.
#[test]
fn the_lines_of_the_factory_open_its_lists() {
    for (item, part) in [
        (Item::Page(Part::Routines), Part::Routines),
        (Item::Page(Part::Connections), Part::Connections),
        (Item::Page(Part::Runs), Part::Runs),
        (Item::Page(Part::Log), Part::Log),
    ] {
        for size in [WIDE, NARROW] {
            let mut app = on(&item, size);
            press(&mut app, KeyCode::Enter);
            assert_eq!((app.factory.part, app.factory.open), (part, false));
            let factory = "esc activity";
            assert!(hint_line(&app).contains(factory), "{}", hint_line(&app));
            press(&mut app, KeyCode::Esc);
            assert_eq!(at(&app), picked(Part::Overview, item.clone(), false));
        }
    }
}

/// Where only one fits, an enter shows what's picked in full first.
#[test]
fn in_a_narrow_window_enter_opens_the_detail_and_esc_the_list() {
    let mut app = on(&review(), NARROW);
    app.open_part(Part::Routines);
    app.pick_item_of_factory(review());
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert_eq!(at(&app), picked(Part::Routines, review(), true));
    let text = screen(&app, NARROW.0, NARROW.1);
    assert!(text.contains("review-on-commit"), "{text}");
    assert!(!text.contains("board-summary"), "the list's: {text}");
    assert!(hint_line(&app).contains("esc list"), "{}", hint_line(&app));

    press(&mut app, KeyCode::Esc);
    assert_eq!(at(&app), picked(Part::Routines, review(), false));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.runs[app.run_cursor].number, 153);
    press(&mut app, KeyCode::Esc);
    let there = picked(Part::Routines, review(), true);
    assert_eq!(at(&app), there, "back to where the run was opened");
}

/// A routine that never ran and a server open nothing more, and the footer
/// says no key that would.
#[test]
fn enter_does_nothing_where_there_is_no_run() {
    let github = Item::Connection("github".into());
    for item in [routine("board-summary"), github] {
        let mut app = on(&item, WIDE);
        let never = RoutinesMsg::Happened("board-summary".into(), Vec::new());
        app.update(Msg::Routines(never));
        assert!(!hint_line(&app).contains('⏎'), "{}", hint_line(&app));
        let before = at(&app);
        assert_eq!(press(&mut app, KeyCode::Enter), [], "{item:?}");
        assert_eq!(at(&app), before);
    }
}

/// The run that's picked is the one its keys and the prompt are about, and
/// its steps are read as it's picked.
#[test]
fn a_picked_run_is_loaded_stopped_and_asked_about() {
    let mut app = on(&Item::Run(150), WIDE);
    let steps = |run| Effect::Request(Request::LoadRun(run));
    assert!(!hint_line(&app).contains("stop"), "{}", hint_line(&app));
    // 150 needs a look, 152 is at work.
    let effects = app.pick_item_of_factory(Item::Run(152));
    assert_eq!(effects, [steps(152)]);
    assert!(hint_line(&app).contains("^c stop"), "{}", hint_line(&app));
    let text = screen(&app, WIDE.0, WIDE.1);
    assert!(text.contains("about run #152"), "{text}");
    let stop = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(app.key(stop), [Effect::Request(Request::Cancel(152))]);
    // Once it's done, it's still the one that's picked.
    let mut runs = app.runs.clone();
    stands::now(&mut runs[1], RunStatus::Completed, None);
    let effects = app.update(Msg::Runs(runs));
    assert_eq!(effects, [steps(152)], "what it came to is read");
    assert_eq!(app.factory_item(), Some(Item::Run(152)));
}

/// A run that ends as you press the key that stops it isn't the first line
/// any more: the pick goes with it, and the key stops no other.
#[test]
fn the_key_that_stops_a_run_never_stops_the_next_one() {
    let mut app = on(&Item::Page(Part::Runs), WIDE);
    app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
    app.update(Msg::Routines(RoutinesMsg::Listed(RoutineList {
        routines: Vec::new(),
        ..app.routines.list.clone().expect("listed")
    })));
    let mut runs = app.runs.clone();
    runs.retain(|r| r.status.is_active());
    app.factory = FactoryPage::default();
    app.update(Msg::Runs(runs.clone()));
    let first = app.selected_run().expect("a run").number;
    let ended = runs.iter_mut().find(|r| r.number == first);
    stands::now(ended.expect("listed"), RunStatus::Completed, None);
    app.update(Msg::Runs(runs));
    assert_eq!(app.factory_item(), Some(Item::Run(first)));
    let stop = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    let stops = |effect: &Effect| matches!(effect, Effect::Request(Request::Cancel(_)));
    assert!(!app.key(stop).iter().any(stops), "it has ended");
}

/// Off the page nothing is picked for you: a run at work there isn't kept
/// for when you come.
#[test]
fn a_run_is_only_kept_to_while_the_page_is_open() {
    let mut app = acme();
    app.show(Screen::Knowledge, Focus::Within);
    app.factory = FactoryPage::default();
    let runs = app.runs.iter().filter(|r| r.status.is_active()).cloned();
    let runs: Vec<_> = runs.collect();
    app.update(Msg::Routines(RoutinesMsg::Listed(RoutineList {
        routines: Vec::new(),
        ..app.routines.list.clone().expect("listed")
    })));
    app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
    app.update(Msg::Runs(runs));
    assert_eq!(app.factory.picked, None);
}

/// A key that leaves a routine no reason to be listed leaves the pick on it,
/// with what came of the key: pressed again, it's for the same one.
#[test]
fn the_key_that_switches_a_routine_never_switches_the_next_one() {
    let heal = || "heal-incident".to_string();
    let line = Item::Routine(heal());
    let mut app = on(&line, WIDE);
    // It's the first line, not one you went to.
    app.factory.picked = None;
    let mut runs = app.runs.clone();
    runs.retain(|r| r.status != RunStatus::Failed);
    app.update(Msg::Runs(runs));
    assert_eq!(app.factory_item().as_ref(), Some(&line));
    let switched = |app: &mut App, call: RoutineCall, to| {
        let mut list = app.routines.list.clone().expect("listed");
        let routine = list.routines.iter_mut().find(|a| a.name == heal());
        let routine = routine.expect("listed");
        routine.switch = to;
        let note = match to {
            RoutineSwitch::On => forge::routines::switched_on(routine),
            _ => forge::routines::switched_off(routine),
        };
        app.update(Msg::Routines(RoutinesMsg::Did(call, note)));
        app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    };
    let on = RoutineCall::SwitchOn(heal());
    assert_eq!(press(&mut app, KeyCode::Char(' ')), [asked(on.clone())]);
    switched(&mut app, on, RoutineSwitch::On);
    assert_eq!(app.factory_item().as_ref(), Some(&line));
    let text = screen(&app, WIDE.0, WIDE.1);
    assert!(text.contains("heal-incident  is on "), "{text}");
    let off = RoutineCall::SwitchOff(heal());
    assert_eq!(press(&mut app, KeyCode::Char(' ')), [asked(off.clone())]);
    let text = screen(&app, WIDE.0, WIDE.1);
    assert!(
        text.contains("heal-incident  on "),
        "until it's told: {text}"
    );
    switched(&mut app, off, RoutineSwitch::Off);
    let text = screen(&app, WIDE.0, WIDE.1);
    let said = "heal-incident  is off on this Mac";
    assert!(text.contains(said), "its name once: {text}");
    // What came of it stays while you move, and goes with the page.
    press(&mut app, KeyCode::Up);
    assert!(app.factory_items().contains(&line));
    app.show(Screen::Knowledge, Focus::Within);
    app.show(Screen::Factory, Focus::Within);
    assert!(!app.factory_items().contains(&line));
}

/// The run you read stays picked whatever ends after it, for as long as
/// you're on the page.
#[test]
fn a_run_you_read_stays_whatever_else_is_done() {
    let line = Item::Run(149);
    let mut app = on(&line, WIDE);
    let done = app.run_numbered(149).expect("listed").clone();
    let newer = (160..180).rev().map(|number| RunSummary {
        number,
        ..done.clone()
    });
    let mut runs: Vec<_> = newer.collect();
    runs.push(RunSummary {
        updated_at_ms: done.updated_at_ms - 25 * 3_600_000,
        ..done
    });
    app.update(Msg::Runs(runs));
    assert_eq!(app.factory_item().as_ref(), Some(&line));
    press(&mut app, KeyCode::Up);
    assert!(!app.factory_items().contains(&line), "you left it");
    app.pick_item_of_factory(Item::Run(179));
    app.factory.picked = Some(line.clone());
    app.show(Screen::Knowledge, Focus::Within);
    app.show(Screen::Factory, Focus::Within);
    assert_ne!(app.factory_item(), Some(line), "it was only there for you");
    // A routine that trips over it doesn't take its place.
    let failed = Item::Run(150);
    let mut app = on(&failed, WIDE);
    let mut runs = app.runs.clone();
    let run = runs.iter_mut().find(|r| r.number == 150);
    run.expect("listed").routine = Some("heal-incident".into());
    app.update(Msg::Runs(runs));
    assert_eq!(app.factory_item(), Some(failed));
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
    app.open_part(Part::Overview);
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
    let mut app = on(&Item::Page(Part::Runs), WIDE);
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
        let mut app = on(&Item::Page(Part::Runs), WIDE);
        app.show(Screen::Chat, Focus::Typing);
        let effects = crate::tui::commands::run(&mut app, typed);
        assert!(effects.contains(&asked(asks.clone())), "{typed}");
        assert_eq!(app.screen, Screen::Factory, "{typed}");
        assert_eq!(app.factory.part, Part::Routines, "{typed}");
        let did = RoutinesMsg::Did(asks, "It's done.".into());
        app.update(Msg::Routines(did));
        assert!(screen(&app, WIDE.0, WIDE.1).contains("It's done."));
    }
}

/// `/routines` typed before they were listed is on the first once they are,
/// and reads what last happened to it.
#[test]
fn routines_asked_for_early_are_picked_when_they_come() {
    let mut app = on(&Item::Page(Part::Runs), WIDE);
    let list = app.routines.list.take().expect("listed");
    app.show(Screen::Chat, Focus::Navigating);
    app.open_routines();
    assert_eq!(at(&app), (Part::Routines, None, false));
    let effects = app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    let first = "review-on-commit".to_string();
    assert_eq!(effects, [asked(RoutineCall::LoadHappened(first))]);
    assert_eq!(app.factory_item(), Some(review()));
}

/// What couldn't be read while forged was away is read again.
#[test]
fn the_page_loads_again_once_forged_is_back() {
    let connected = || Msg::Connected {
        daemon: "x".into(),
        factory: "acme".into(),
    };
    let usage = Effect::Request(Request::LoadUsage);
    let mut app = on(&Item::Page(Part::Runs), WIDE);
    assert!(app.update(connected()).contains(&usage));
    app.show(Screen::Chat, Focus::Navigating);
    assert!(!app.update(connected()).contains(&usage));
}

/// `factory` over the runs or the log goes back to the list, by its line
/// there.
#[test]
fn a_click_on_the_page_above_goes_back_to_the_list() {
    for (part, line) in [
        (Part::Runs, Item::Page(Part::Runs)),
        (Part::Log, Item::Page(Part::Log)),
    ] {
        let mut app = on(&line, WIDE);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.factory.part, part);
        click_on(&mut app, "activity · ");
        assert_eq!(at(&app), picked(Part::Overview, line, false));
    }
}

/// Wherever the page was, its name goes back to its first list, and the way
/// back from its runs is that again.
#[test]
fn a_click_on_the_page_above_forgets_the_way_there() {
    let mut app = on(&Item::Page(Part::Routines), NARROW);
    press(&mut app, KeyCode::Enter);
    app.pick_item_of_factory(review());
    let fires = crate::tui::routines::RoutinesMsg::Happened(
        "review-on-commit".into(),
        vec![crate::tui::view::factory::tests::started(153, app.now_ms)],
    );
    app.update(Msg::Routines(fires));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.factory.part, Part::Runs);
    let effects = click_on(&mut app, "activity · ");
    assert!(effects.contains(&Effect::Request(Request::LoadRuns)));
    let line = Item::Page(Part::Routines);
    assert_eq!(at(&app), picked(Part::Overview, line, false));
    app.pick_item_of_factory(Item::Page(Part::Runs));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.factory.part, Part::Overview);
}

/// What's picked is a thing, not a row: routines come and go above it. Once
/// it's gone itself, the first line of its list is picked; on the page's
/// first list the line that opens the one it was in.
#[test]
fn the_picked_line_stays_while_the_list_changes() {
    let mut app = acme();
    app.update(Msg::Resized {
        width: WIDE.0,
        height: WIDE.1,
    });
    app.open_part(Part::Routines);
    let summary = routine("board-summary");
    app.pick_item_of_factory(summary.clone());
    let mut fewer = app.routines.list.clone().expect("listed");
    fewer.routines.retain(|a| a.name != "review-on-commit");
    app.update(Msg::Routines(RoutinesMsg::Listed(fewer.clone())));
    assert_eq!(app.factory_item(), Some(summary));
    fewer.routines.retain(|a| a.name != "board-summary");
    app.update(Msg::Routines(RoutinesMsg::Listed(fewer)));
    let first = app.factory_items().first().cloned();
    assert_eq!(app.factory_item(), first);
    let mut app = on(&Item::Connection("sentry".into()), WIDE);
    let mut servers = app.secrets.servers.clone();
    for server in &mut servers {
        server.connected = true;
    }
    app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), servers)));
    let connections = Item::Page(Part::Connections);
    assert_eq!(app.factory_item(), Some(connections));
}

/// Where another line is picked because the first one went, what its detail
/// shows is read.
#[test]
fn a_line_picked_by_a_change_is_read_too() {
    let mut app = on(&Item::Run(150), WIDE);
    app.factory.picked = None;
    let mut list = app.routines.list.clone().expect("listed");
    // The routine that tripped now tells of the run.
    app.runs[3].routine = Some("heal-incident".into());
    list.host = None;
    let effects = app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    let heal = "heal-incident".to_string();
    assert_eq!(app.factory_item(), Some(Item::Routine(heal.clone())));
    assert_eq!(effects, [asked(RoutineCall::LoadHappened(heal))]);
}

/// What else the page lists doesn't make it read a run's steps again.
#[test]
fn a_run_that_has_been_read_isnt_read_for_each_list() {
    let mut app = on(&Item::Run(150), WIDE);
    let run = app.run_numbered(150).expect("listed").clone();
    app.update(Msg::Run(Box::new(detail(&run))));
    let usage = app.factory.used().expect("used").clone();
    assert_eq!(app.update(Msg::Usage(Ok(usage))), []);
    assert_eq!(app.detail.map(|d| d.run.number), Some(150));
}

/// What happened to a routine is read again when the routines are, and for
/// none of the page's other lists.
#[test]
fn what_happened_to_a_routine_is_read_once_for_each_event() {
    let mut app = on(&Item::Routine("nightly-e2e".into()), WIDE);
    let usage = app.factory.used().expect("used").clone();
    assert_eq!(app.update(Msg::Usage(Ok(usage))), []);
    let runs = app.runs.clone();
    assert_eq!(app.update(Msg::Runs(runs)), []);
    let list = app.routines.list.clone().expect("listed");
    let effects = app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    let happened = RoutineCall::LoadHappened("nightly-e2e".into());
    assert_eq!(effects, [asked(happened)]);
}

/// A line of the list shown beside `routines` is a way into it.
#[test]
fn a_click_on_a_line_beside_the_list_opens_its_own() {
    let mut app = on(&Item::Page(Part::Routines), WIDE);
    click_on(&mut app, "weekdays at 17:45");
    let summary = Item::Routine("board-summary".into());
    assert_eq!(at(&app), picked(Part::Routines, summary, false));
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

/// A run with a reply of 60 lines, picked, and in the list's place where
/// both don't fit.
fn long_reply((width, height): (u16, u16)) -> App {
    let mut app = on(&Item::Run(149), (width, height));
    app.factory.open = !crate::tui::view::beside(&app);
    let run = app.run_numbered(149).expect("listed").clone();
    let lines = (1..=60).map(|n| format!("- finding {n} of all"));
    let said = lines.collect::<Vec<_>>().join("\n");
    app.update(Msg::Run(Box::new(forge_proto::RunDetail {
        said: Some(said),
        ..detail(&run)
    })));
    app
}

fn drawn(app: &App) -> String {
    screen(app, app.panes.width, app.panes.height)
}

/// Whatever the window, a long reply is read to its end and back, and the
/// footer names the keys that do it.
#[test]
fn a_long_reply_is_read_to_its_end() {
    for size in [WIDE, (120, 40), NARROW, (60, 20)] {
        let mut app = long_reply(size);
        let top = drawn(&app);
        assert!(!top.contains("finding 60 of all"), "{size:?}: {top}");
        let hints = hint_line(&app);
        assert!(hints.contains("pgup/pgdn read"), "{size:?}: {hints}");
        // In a narrow footer the way back comes first.
        let list = app.factory.open;
        assert_eq!(top.contains("esc list"), list, "{size:?}: {top}");
        for _ in 0..30 {
            press(&mut app, KeyCode::PageDown);
        }
        let end = drawn(&app);
        assert!(end.contains("finding 60 of all"), "{size:?}: {end}");
        assert!(end.contains("lines above · pgup"), "{size:?}: {end}");
        for _ in 0..30 {
            press(&mut app, KeyCode::PageUp);
        }
        assert_eq!(drawn(&app), top, "{size:?}: and back");
    }
}

/// The wheel over it and a click on what's cut go on in it as well.
#[test]
fn the_wheel_and_a_click_read_on() {
    let mut app = long_reply(WIDE);
    let top = drawn(&app);
    click_on(&mut app, "more lines · pgdn");
    let on = app.read_from();
    assert!(on > 0, "{}", drawn(&app));
    drawn(&app);
    click_on(&mut app, "lines above · pgup");
    assert!(app.read_from() < on);
    let item = app.factory_item();
    let over = |app: &mut App, notches| {
        drawn(app);
        let at = ratatui::layout::Position::new(130, 20);
        app.wheel(crate::tui::wheel::Turn { at, notches });
    };
    over(&mut app, 100);
    assert!(drawn(&app).contains("finding 60 of all"));
    over(&mut app, -100);
    assert_eq!(drawn(&app), top);
    assert_eq!(app.factory_item(), item, "what's picked stays");
}

/// What you read next starts at its top; what you come back to in the list's
/// place, where you were.
#[test]
fn another_line_is_read_from_its_top() {
    let mut app = long_reply(WIDE);
    press(&mut app, KeyCode::PageDown);
    assert!(app.read_from() > 0);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.read_from(), 0);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.read_from(), 0, "so does the first one again");

    let mut app = long_reply(NARROW);
    press(&mut app, KeyCode::PageDown);
    let on = app.read_from();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.read_from(), on, "opened again");
}

/// All the day used can be read in the smallest window there is.
#[test]
fn usage_is_read_to_its_end_in_a_small_window() {
    let mut app = on(&Item::Page(Part::Runs), (60, 20));
    app.show_part(Part::Used);
    assert!(!drawn(&app).contains("went wrong"));
    for _ in 0..10 {
        press(&mut app, KeyCode::PageDown);
    }
    let end = drawn(&app);
    assert!(end.contains("went wrong"), "{end}");
}

/// Where the list stands alone, the keys that read a detail do nothing.
#[test]
fn a_list_alone_has_nothing_to_read() {
    let mut app = long_reply(NARROW);
    app.factory.open = false;
    let list = drawn(&app);
    assert!(!hint_line(&app).contains("pgup/pgdn read"));
    press(&mut app, KeyCode::PageDown);
    assert_eq!(drawn(&app), list);
}

/// Until you pick a line it's the first one, which can become another: that
/// one is read from its top.
#[test]
fn a_new_first_line_is_read_from_its_top() {
    let mut app = acme();
    app.update(Msg::Resized {
        width: WIDE.0,
        height: 12,
    });
    let first = app.factory_item();
    drawn(&app);
    app.read_picked(|_| 2);
    assert_eq!(app.read_from(), 2);
    let mut runs = app.runs.clone();
    let mut failed = runs
        .iter()
        .find(|r| r.number == 150)
        .expect("ops's")
        .clone();
    failed.number = 154;
    failed.bot = "qa".into();
    failed.updated_at_ms = app.now_ms;
    runs.insert(0, failed);
    app.update(Msg::Runs(runs));
    assert_ne!(app.factory_item(), first);
    assert_eq!(app.read_from(), 0);
}
