//! The switch as you use it, and the runs that ask whether they may go on.

use super::*;
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{Focus, Msg, Screen};
use crate::tui::card_page::tests::{at_work, change};
use crate::tui::keys::asks::tests::{ask, settle, show};
use crate::tui::keys::tests::{ctrl, hint_line, press, run, with_bots};
use crate::tui::settings::Setting;
use crate::tui::settings::tests::{on_settings, select};
use crate::tui::view::tests::{flat, screen};
use crate::tui::waiting::Item;
use forge_proto::{RunStatus, RunSummary, WaitReason};
use ratatui::crossterm::event::KeyCode;
use std::time::Instant;

fn told(go_on_after_limit: bool) -> Msg {
    Msg::MacSettings(Ok(MacSettings { go_on_after_limit }))
}

/// forged says the switch is on.
pub(crate) fn goes_on() -> Msg {
    told(true)
}

/// forged says the switch is off.
pub(crate) fn asks_you() -> Msg {
    told(false)
}

/// developer's run `number` in `channel`, which asks whether it may go on.
pub(crate) fn may(number: u64, channel: &str) -> RunSummary {
    RunSummary {
        wait_reason: Some(WaitReason::GoOn),
        standing: Standing::CanGoOn,
        ..run(number, channel, RunStatus::Waiting)
    }
}

/// The same on card `card`, by its title.
pub(crate) fn may_on(number: u64, card: u64, title: &str) -> RunSummary {
    RunSummary {
        card: Some(card),
        card_title: Some(title.into()),
        ..may(number, &format!("#{card}"))
    }
}

/// Waiting, with nothing but these `runs`.
fn waiting(runs: Vec<RunSummary>) -> App {
    let mut app = with_bots();
    app.update(Msg::Runs(runs));
    app.open_waiting();
    app
}

fn let_go(runs: &[u64]) -> [Effect; 1] {
    [Effect::Request(Request::GoOn(runs.to_vec()))]
}

#[test]
fn enter_switches_it_the_other_way_and_the_line_says_what_forged_kept() {
    let mut app = on_settings();
    select(&mut app, Setting::AfterLimit);
    for (on, does) in [(true, "switch off"), (false, "switch on")] {
        app.update(told(on));
        assert!(hint_line(&app).contains(&format!("⏎ {does}")));
        for key in [KeyCode::Enter, KeyCode::Char(' ')] {
            let switched = MacSettings {
                go_on_after_limit: !on,
            };
            let asked = [Effect::Request(Request::SetMacSettings(switched))];
            assert_eq!(press(&mut app, key), asked);
            let shown = screen(&app, 80, 40);
            let value = if on { "on" } else { "off" };
            let row = format!(" › go on after a limit         {value}\n");
            assert!(shown.contains(&row), "not before forged says so:\n{shown}");
        }
    }
}

/// Neither says which way it is, so no key guesses.
#[test]
fn a_switch_that_isnt_known_says_so_and_takes_no_key() {
    let long = "can't keep the switch: No space left on device (os error 28)";
    for (switch, says) in [
        (Switch::Loading, "go on after a limit loading…"),
        (
            Switch::Failed(long.into()),
            "go on after a limit × can't keep the switch: No space left on device (os error 28)",
        ),
    ] {
        let mut app = on_settings();
        select(&mut app, Setting::AfterLimit);
        app.after_limit.switch = switch;
        for size in [(60, 40), (80, 40), (164, 44)] {
            let shown = screen(&app, size.0, size.1);
            assert!(flat(&shown).contains(says), "{size:?}:\n{shown}");
            assert!(flat(&shown).contains("goes on by itself once it resets."));
        }
        assert!(!hint_line(&app).contains('⏎'), "{}", hint_line(&app));
        for key in [KeyCode::Enter, KeyCode::Char(' ')] {
            assert_eq!(press(&mut app, key), []);
        }
    }
}

/// Midday, so what's hours away is still today.
fn midday() -> i64 {
    let noon = jiff::civil::date(2026, 12, 25).at(12, 0, 0, 0);
    let noon = noon.to_zoned(jiff::tz::TimeZone::system());
    noon.expect("a time").timestamp().as_millisecond()
}

const HOUR: i64 = 3_600_000;

/// The lead's chat, where Forge said that your limit is reached until
/// `resets_at_ms`.
fn reached(resets_at_ms: i64, by: &str) -> App {
    let mut app = with_bots();
    app.now_ms = midday();
    let says = "`developer` reached your Claude limit";
    let mut said = message(1, "all", by, by, says);
    said.limit_resets_at_ms = Some(resets_at_ms);
    app.update(posted(1, &said));
    app
}

#[test]
fn forges_line_in_the_chat_says_what_comes_after_the_limit_as_the_switch_is_now() {
    let says = |app: &App, width| flat(&screen(app, width, 24));
    for width in [60, 80, 164] {
        let mut app = reached(midday() + 2 * HOUR, "forge");
        let shown = says(&app, width);
        assert!(shown.contains("● Claude's limit is reached"), "{shown}");
        assert!(!shown.contains("14:00"), "no promise yet: {shown}");
        app.update(goes_on());
        let on = "● Claude's limit is reached · work goes on by itself at 14:00";
        assert!(says(&app, width).contains(on), "{}", says(&app, width));
        app.update(asks_you());
        let off = "● Claude's limit is reached · Forge asks you at 14:00";
        assert!(says(&app, width).contains(off), "{}", says(&app, width));

        app.now_ms += 2 * HOUR;
        let after = says(&app, width);
        assert!(after.contains("● Claude's limit was reached"), "{after}");
        assert!(!after.contains("asks you"), "it's past: {after}");
    }
    for (hours, when) in [(13, "tomorrow 01:00"), (72, "mon 12:00")] {
        let mut app = reached(midday() + hours * HOUR, "forge");
        app.update(goes_on());
        let line = format!("work goes on by itself {when}");
        assert!(says(&app, 80).contains(&line), "{}", says(&app, 80));
    }
}

/// What a bot's message holds makes none of its words Forge's.
#[test]
fn only_forge_says_that_your_limit_is_reached() {
    let app = reached(midday() + HOUR, "bot");
    let shown = flat(&screen(&app, 80, 24));
    assert!(!shown.contains("● Claude's limit"), "{shown}");
    assert!(shown.contains("reached your Claude limit"), "{shown}");
}

#[test]
fn the_runs_that_may_go_on_are_one_item_among_the_asks() {
    let mut app = waiting(vec![
        run(9, "all", RunStatus::Interrupted),
        may(4, "all"),
        may_on(3, 83, "Semicolons, not commas"),
        may_on(5, 86, "Pair on the same network"),
    ]);
    show(&mut app, vec![ask(1, "all", "cargo test", &["cargo test"])]);
    let mut items = app.waiting_items();
    items.sort_by_key(|item| format!("{item:?}"));
    assert_eq!(items, [Item::Ask(1), Item::GoOn, Item::Run(9)]);
    assert_eq!(app.waiting(), 3, "the runs count as one");
}

#[test]
fn y_lets_every_run_go_on_that_the_item_counted_and_no_other_key_does() {
    let two = vec![may(4, "all"), may_on(3, 83, "Semicolons, not commas")];
    let mut app = waiting(two.clone());
    assert_eq!(app.waiting_selected(), Some(Item::GoOn));
    let keys = "y go on · tab write · esc back";
    assert!(hint_line(&app).starts_with(keys), "{}", hint_line(&app));
    app.drawn(Instant::now());
    assert_eq!(press(&mut app, KeyCode::Char('y')), [], "just come up");
    settle(&mut app);
    for key in ['n', 'r', 'd', 'o'] {
        assert_eq!(press(&mut app, KeyCode::Char(key)), [], "{key}");
    }
    assert_eq!(ctrl(&mut app, 'c'), [], "it's answered by run on a card");
    assert_eq!(app.screen, Screen::Waiting);

    // One more comes, not drawn yet: it isn't let go on unseen.
    let mut three = two;
    three.push(may(7, "shop"));
    app.update(Msg::Runs(three));
    assert_eq!(press(&mut app, KeyCode::Char('y')), let_go(&[3, 4]));
    app.drawn(Instant::now());
    assert_eq!(press(&mut app, KeyCode::Char('y')), [], "it says 3 now");
    settle(&mut app);
    assert_eq!(press(&mut app, KeyCode::Char('y')), let_go(&[3, 4, 7]));

    // One that goes leaves the rest as settled as they were.
    app.update(Msg::Runs(vec![may(4, "all")]));
    app.drawn(Instant::now());
    assert_eq!(press(&mut app, KeyCode::Char('y')), let_go(&[4]));
    app.update(Msg::Runs(vec![run(4, "all", RunStatus::Queued)]));
    assert_eq!(app.waiting(), 0, "the item goes with its last run");
}

#[test]
fn an_opened_card_whose_run_may_go_on_takes_y_and_stops_it() {
    let mut app = at_work();
    change(&mut app, |card| {
        let run = card.run.as_mut().expect("its run");
        run.status = RunStatus::Waiting;
        run.wait_reason = Some(WaitReason::GoOn);
    });
    app.put_keys(Focus::Within);
    let footer = hint_line(&app);
    assert!(footer.contains("y go on · ^c stop it"), "{footer}");
    app.drawn(Instant::now());
    assert_eq!(press(&mut app, KeyCode::Char('y')), [], "just come up");
    settle(&mut app);
    assert_eq!(press(&mut app, KeyCode::Char('y')), let_go(&[7]));
    assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(7))]);
    // In the prompt a `y` is one you write.
    press(&mut app, KeyCode::Tab);
    assert!(!hint_line(&app).contains("go on"), "{}", hint_line(&app));
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
    assert_eq!(app.composer.text(), "y");

    let mut works = at_work();
    works.put_keys(Focus::Within);
    assert_eq!(press(&mut works, KeyCode::Char('y')), [], "it works");
    assert!(!hint_line(&works).contains("go on"));
}

/// Its chat says nothing to answer: the item does.
#[test]
fn y_in_a_chat_is_only_a_letter() {
    let mut app = with_bots();
    app.update(Msg::Runs(vec![may(4, "all")]));
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
    assert_eq!(app.composer.text(), "y");
}
