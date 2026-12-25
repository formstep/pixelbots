//! The ways between a project's list, what stands at its right and the
//! prompt, and what a key does on each.

use super::*;
use crate::tui::app::{Msg, Request, Screen};
use crate::tui::board::BoardCall;
use crate::tui::keys::asks::tests::{ask, settle, show};
use crate::tui::keys::tests::{ctrl, hint_line, press, type_text};
use crate::tui::mouse::tests::click_on;
use crate::tui::project::tests::{SMALL, SMALLEST, cards_of, forty, on, resize};
use crate::tui::view::tests::screen;
use forge_proto::GrantScope;

/// The keys on #83 in the list, which `asks` you something if it's said.
fn on_83(asks: &str) -> App {
    let mut app = forty();
    resize(&mut app, SMALL);
    on(&mut app, 83);
    if !asks.is_empty() {
        show(&mut app, vec![ask(7, "#83", asks, &[asks])]);
    }
    app
}

fn resolves(effects: &[Effect]) -> Vec<GrantScope> {
    let answers = effects.iter().filter_map(|effect| match effect {
        Effect::Request(Request::Resolve { answer, .. }) => Some(*answer),
        _ => None,
    });
    answers.collect()
}

#[test]
fn enter_goes_one_in_and_esc_one_out() {
    let mut app = on_83("");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus, Focus::Reading);
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.focus, app.lit()), (Focus::Within, &Lit::Card(83)));
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Typing);
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.focus, app.lit()), (Focus::Within, &Lit::Card(83)));
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus, Focus::Typing, "on the name it writes there");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Projects);
}

/// A letter with no use must not begin a message, nor a used one act twice.
#[test]
fn on_the_list_a_letter_never_writes() {
    let mut app = on_83("");
    type_text(&mut app, "xyzq");
    assert_eq!((app.focus, app.composer.text()), (Focus::Within, ""));
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, "xyzq");
    assert_eq!((app.focus, app.composer.text()), (Focus::Reading, ""));
}

/// You only pass an ask on the list, so no key there answers it.
#[test]
fn an_ask_on_a_card_takes_no_key_until_enter_goes_into_it() {
    let mut app = on_83("cargo test");
    for key in ['1', '2', '3', '4', 'n', 'e', 'y'] {
        assert_eq!(resolves(&press(&mut app, KeyCode::Char(key))), [], "{key}");
        assert_eq!(app.focus, Focus::Within, "{key}");
    }
    assert!(hint_line(&app).contains("⏎ answer"), "{}", hint_line(&app));
    // The way in never answers, however often it's pressed on the way.
    assert_eq!(resolves(&press(&mut app, KeyCode::Enter)), []);
    assert_eq!(app.focus, Focus::Reading);
    let answers = resolves(&press(&mut app, KeyCode::Char('1')));
    assert_eq!(answers, [GrantScope::Once]);
}

#[test]
fn while_you_write_on_a_card_its_ask_takes_no_key() {
    let mut app = on_83("cargo test");
    press(&mut app, KeyCode::Tab);
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))), []);
    assert_eq!(app.composer.text(), "1");
}

/// Answered in place: the keys stay on the card, whose text is there again.
#[test]
fn an_ask_is_answered_on_its_card_which_stays_in_view() {
    let mut app = on_83("cargo test");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    let answers = resolves(&press(&mut app, KeyCode::Enter));
    assert_eq!(answers.len(), 1, "the one picked");
    app.update(Msg::Asks(Vec::new()));
    let at = (app.lit(), app.card_page(), app.focus);
    assert_eq!(at, (&Lit::Card(83), Some(83), Focus::Reading));
    let shown = screen(&app, 80, 24);
    assert!(!shown.contains("wants to run"), "{shown}");
    assert!(shown.contains("I'll start with the writer."), "{shown}");
}

/// `esc` is the way out here, so it can't also put an ask off.
#[test]
fn esc_leaves_an_ask_open_and_unpicks_its_answer() {
    let mut app = on_83("cargo test");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus, Focus::Within);
    assert!(screen(&app, 80, 24).contains("wants to run a command"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(resolves(&press(&mut app, KeyCode::Enter)), []);
}

/// An ask that comes as you read the card isn't answered by the key you
/// were about to press.
#[test]
fn an_ask_that_comes_as_you_read_waits_before_it_takes_keys() {
    let mut app = on_83("");
    press(&mut app, KeyCode::Enter);
    let asked = ask(7, "#83", "cargo test", &["cargo test"]);
    app.update(Msg::Asks(vec![asked]));
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))), []);
    settle(&mut app);
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))).len(), 1);
}

/// Under 64 columns the list hides the ask of the lit card: it's first seen
/// once you go in, and takes no key until it has been there a while.
#[test]
fn an_ask_that_the_list_covers_hasnt_been_seen() {
    let mut app = on_83("");
    resize(&mut app, SMALLEST);
    let asked = ask(7, "#83", "cargo test", &["cargo test"]);
    app.update(Msg::Asks(vec![asked]));
    settle(&mut app);
    press(&mut app, KeyCode::Enter);
    app.drawn(std::time::Instant::now());
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))), []);
    settle(&mut app);
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))).len(), 1);
}

/// The project's own chat has its asks too, and its name leads into them.
#[test]
fn an_ask_in_the_projects_chat_is_answered_from_its_name() {
    let mut app = forty();
    resize(&mut app, SMALL);
    show(
        &mut app,
        vec![ask(7, "shop", "cargo test", &["cargo test"])],
    );
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))), []);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus, Focus::Reading);
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))).len(), 1);
}

#[test]
fn b_shows_the_columns_on_the_lit_card_and_esc_comes_back_to_the_one_there() {
    let mut app = on_83("");
    press(&mut app, KeyCode::Char('b'));
    let picked = |app: &App| app.board.current().map(|card| card.number);
    assert_eq!((app.screen, picked(&app)), (Screen::Board, Some(83)));
    press(&mut app, KeyCode::Down);
    let moved = picked(&app).expect("a card");
    assert_ne!(moved, 83);
    press(&mut app, KeyCode::Esc);
    let at = (app.project_page(), app.lit(), app.focus);
    assert_eq!(at, (Some("shop"), &Lit::Card(moved), Focus::Within));
}

/// What stops is what's in view at the right.
#[test]
fn ctrl_c_on_the_list_stops_the_run_of_the_lit_card() {
    let mut app = on_83("");
    let stopped = |app: &mut App| ctrl(app, 'c');
    let mut run = crate::tui::keys::tests::run(83, "#83", forge_proto::RunStatus::Running);
    run.card = Some(83);
    app.update(Msg::Runs(vec![run]));
    let cancels = Effect::Request(Request::Cancel(83));
    assert!(stopped(&mut app).contains(&cancels));
    app.light(Lit::Card(88));
    assert!(!stopped(&mut app).contains(&cancels), "nothing runs there");
}

/// A click shows a card, and a second one goes into it.
#[test]
fn a_click_lights_a_card_and_a_second_goes_in() {
    let mut app = on_83("cargo test");
    click_on(&mut app, "#84 Retry");
    assert_eq!((app.lit(), app.focus), (&Lit::Card(84), Focus::Within));
    let effects = click_on(&mut app, "#84 Retry");
    assert_eq!(app.focus, Focus::Reading);
    let reads = Effect::Request(Request::Board(BoardCall::Open(84)));
    assert!(effects.contains(&reads));
    // From the right the first one only gives the list its keys.
    click_on(&mut app, "#84 Retry");
    assert_eq!((app.lit(), app.focus), (&Lit::Card(84), Focus::Within));

    click_on(&mut app, "#83 Semi");
    let effects = click_on(&mut app, "#83 Semi");
    assert_eq!((resolves(&effects), app.focus), (vec![], Focus::Reading));
}

#[test]
fn one_click_writes_on_the_name_and_brings_in_the_rest_of_a_column() {
    let mut app = on_83("");
    click_on(&mut app, "8 more");
    let backlog = app.listing().lit_rows().nth(4);
    assert_eq!((app.lit(), app.focus), (&Lit::Card(101), Focus::Within));
    assert_eq!(backlog, Some(Lit::Card(101)));
    click_on(&mut app, "shop    ");
    assert_eq!((app.lit(), app.focus), (&Lit::Name, Focus::Typing));
}

/// `esc` is the one key that must be found at every size.
#[test]
fn the_way_out_stays_in_the_footer_of_every_place() {
    for size in [SMALLEST, SMALL, (64, 20)] {
        for (asks, focus, way) in [
            ("", Focus::Within, "esc projects"),
            ("", Focus::Reading, "esc its cards"),
            ("", Focus::Typing, "esc its cards"),
            ("cargo test", Focus::Within, "esc projects"),
            ("cargo test", Focus::Reading, "esc its cards"),
        ] {
            let mut app = on_83(asks);
            app.focus = focus;
            resize(&mut app, size);
            let shown = screen(&app, size.0, size.1);
            let footer = shown.lines().last().expect("a footer");
            assert!(footer.contains(way), "{size:?}: {footer}");
        }
        let mut app = forty();
        resize(&mut app, size);
        press(&mut app, KeyCode::End);
        let shown = screen(&app, size.0, size.1);
        let footer = shown.lines().last().expect("a footer");
        assert!(footer.contains("⏎ show them"), "{footer}");
        assert!(footer.contains("esc projects"), "{footer}");
    }
}

/// Stop is the key you need fast: in the smallest terminal the others go
/// before it, and only the way out outlasts it.
#[test]
fn stop_stays_in_the_footer_of_every_place_while_a_bot_works() {
    for (focus, way) in [
        (Focus::Within, "esc projects"),
        (Focus::Reading, "esc its cards"),
        (Focus::Typing, "esc its cards"),
    ] {
        let mut app = on_83("");
        app.focus = focus;
        for size in [SMALLEST, SMALL] {
            resize(&mut app, size);
            let shown = screen(&app, size.0, size.1);
            let footer = shown.lines().last().expect("a footer");
            assert!(footer.contains("^c stop"), "{focus:?}: {footer}");
            assert!(footer.contains(way), "{focus:?}: {footer}");
        }
        let footer_of = |app: &App, width| {
            let shown = screen(app, width, 20);
            shown.lines().last().expect("a footer").to_string()
        };
        for width in 20..60 {
            let footer = footer_of(&app, width);
            assert!(
                !footer.contains("^c") || footer.contains("esc"),
                "{width}, {focus:?}: {footer}"
            );
        }
    }
}

/// Forge is off: that's why nothing happens, and there's nothing to stop.
#[test]
fn that_forge_is_off_outlasts_the_keys_you_can_do_without() {
    let mut app = on_83("");
    app.update(Msg::Disconnected);
    let footer = |app: &mut App, size| {
        resize(app, size);
        let shown = screen(app, size.0, size.1);
        shown.lines().last().expect("a footer").to_string()
    };
    let at_80 = footer(&mut app, SMALL);
    let says = "× Forge is off · waiting for it…";
    assert!(at_80.ends_with(says), "{at_80}");
    let keys = "   ↑/↓ card   ⏎ read   esc projects ";
    assert!(at_80.starts_with(keys), "{at_80}");
    let at_60 = footer(&mut app, SMALLEST);
    assert!(at_60.ends_with("  × off"), "{at_60}");
    assert!(!at_60.contains("^c"), "{at_60}");
    assert!(at_60.contains("esc projects"), "{at_60}");
}

/// With one project there's nowhere out of its list.
#[test]
fn esc_on_the_only_projects_list_does_nothing_and_isnt_offered() {
    use crate::tui::projects::tests::{listed, shop};
    let mut app = on_83("");
    app.update(listed(vec![shop(&["developer"])]));
    cards_of(&mut app, "shop", crate::tui::project::tests::forty_cards());
    assert!(!hint_line(&app).contains("esc"), "{}", hint_line(&app));
    press(&mut app, KeyCode::Esc);
    let at = (app.project_page(), app.lit(), app.focus);
    assert_eq!(at, (Some("shop"), &Lit::Card(83), Focus::Within));
}
