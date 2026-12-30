//! What isn't on screen doesn't settle, and is neither answered nor stopped.

use crate::tui::after_limit::tests::may;
use crate::tui::app::{App, Effect, Focus, Msg, Request, Screen};
use crate::tui::board::tests::arrives;
use crate::tui::card_page::tests::SMALL;
use crate::tui::first_launch::tests::asking;
use crate::tui::first_launch::{StarterCall, Step};
use crate::tui::install::TemplateCall;
use crate::tui::install::tests::{preview, shown};
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{ctrl, hint_line, press, run, with_bots};
use crate::tui::mouse::tests::click;
use crate::tui::places::{Place, View};
use crate::tui::project::tests::resize;
use crate::tui::projects::tests::{listed, shop};
use crate::tui::stands;
use crate::tui::view::tests::composer_area;
use crate::tui::waiting::Item;
use forge_proto::{BoardInfo, RunStatus, WaitReason};
use ratatui::crossterm::event::KeyCode;
use std::time::Instant;

/// Makes an app on the page its case is about.
type Page = fn() -> App;
/// A way into the page from out of it.
type Way<'a> = &'a dyn Fn(&mut App) -> Vec<Effect>;

/// Whether `effects` answer something.
fn answers(effects: &[Effect]) -> bool {
    let answer = |effect: &Effect| {
        matches!(
            effect,
            Effect::Request(Request::Resolve { .. } | Request::GoOn(_))
        )
    };
    effects.iter().any(answer)
}

/// Nothing but `shop` and the bots, at 80×24.
fn small() -> App {
    let mut app = with_bots();
    app.update(listed(vec![shop(&["developer"])]));
    resize(&mut app, SMALL);
    app
}

/// `app` with the places over the page, rested on for as long as a card needs
/// to settle.
fn covered(mut app: App) -> App {
    app.put_keys(Focus::Places);
    assert!(!app.page_on_screen());
    settle(&mut app);
    app
}

/// An ask you haven't seen is answered by no key: gone in quickly from the
/// places, it's only just on screen.
#[test]
fn an_ask_the_places_covered_settles_once_its_page_is_on_screen() {
    let on_waiting = || {
        let mut app = small();
        app.update(Msg::Asks(vec![ask(7, "shop", "ls", &["ls"])]));
        app.go_to_place(&Place::Waiting, Focus::Places);
        app
    };
    let going_on = || {
        let mut app = small();
        app.update(Msg::Runs(vec![may(4, "all")]));
        app.go_to_place(&Place::Waiting, Focus::Places);
        app
    };
    let in_a_chat = || {
        let mut app = small();
        app.update(Msg::Asks(vec![ask(7, "shop", "ls", &["ls"])]));
        app.go_to_view(
            &Place::Project("shop".into()),
            Some(View::Chat),
            Focus::Places,
        );
        app
    };
    let on_its_card = || {
        let mut app = small();
        app.board.visit();
        app.go_to_project("shop");
        let board = BoardInfo {
            project: "shop".into(),
            ..crate::tui::board::tests::board()
        };
        arrives(&mut app, board);
        app.open_card(61);
        app.update(Msg::Asks(vec![ask(7, "#61", "ls", &["ls"])]));
        app
    };
    let pages: [(&str, Page); 4] = [
        ("waiting", on_waiting),
        ("may a run go on", going_on),
        ("a project's chat", in_a_chat),
        ("an open card", on_its_card),
    ];
    for (name, page) in pages {
        let mut app = covered(page());
        assert!(!app.animating(), "{name}: nothing settles there");
        while app.out_of_the_page() {
            press(&mut app, KeyCode::Enter);
        }
        let pressed = press(&mut app, KeyCode::Char('y'));
        assert!(!answers(&pressed), "{name}: {pressed:?}");

        let mut app = covered(page());
        while app.out_of_the_page() {
            press(&mut app, KeyCode::Enter);
        }
        settle(&mut app);
        let pressed = press(&mut app, KeyCode::Char('y'));
        assert!(answers(&pressed), "{name}: seen, it's answered");
    }
}

#[test]
fn ctrl_c_stops_no_run_the_places_cover() {
    let in_the_chat = || {
        let mut app = small();
        app.update(Msg::Runs(vec![run(4, "all", RunStatus::Running)]));
        app
    };
    let on_waiting = || {
        let mut app = small();
        let mut held = run(4, "all", RunStatus::Waiting);
        stands::now(&mut held, RunStatus::Waiting, Some(WaitReason::Start));
        app.update(Msg::Runs(vec![held]));
        app.open_waiting();
        app
    };
    let in_the_runs = || {
        let mut app = small();
        app.update(Msg::Runs(vec![run(4, "all", RunStatus::Running)]));
        app.open_part(crate::tui::app::Part::Runs);
        app
    };
    for page in [in_the_chat, on_waiting, in_the_runs] {
        let mut app = covered(page());
        assert_eq!(ctrl(&mut app, 'c'), [], "{:?}", app.screen);
        assert!(!hint_line(&app).contains("^c"), "{}", hint_line(&app));
        let mut app = page();
        settle(&mut app);
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(4))]);
    }
}

/// `⏎` among the places goes on to the page, and installs or reads nothing
/// there.
#[test]
fn a_form_has_the_keys_only_in_the_page() {
    let installs = |effects: &[Effect]| {
        let install = |effect: &Effect| {
            matches!(
                effect,
                Effect::Request(Request::Template(TemplateCall::Install { .. }))
            )
        };
        effects.iter().any(install)
    };
    let reads = |effects: &[Effect]| {
        let read = |effect: &Effect| {
            matches!(
                effect,
                Effect::Request(Request::Starter(StarterCall::Suggest { .. }))
            )
        };
        effects.iter().any(read)
    };
    for (size, focus) in [
        ((80, 60), Focus::Places),
        ((80, 60), Focus::Navigating),
        ((120, 60), Focus::Navigating),
    ] {
        let mut app = shown(preview(1));
        resize(&mut app, size);
        app.put_keys(focus);
        assert!(!installs(&press(&mut app, KeyCode::Enter)), "{size:?}");
        // Pressed twice it installs nothing either.
        for _ in 0..2 {
            assert!(!installs(&press(&mut app, KeyCode::Enter)), "{size:?}");
        }
        assert!(app.install.is_some());
        settle(&mut app);
        assert!(installs(&press(&mut app, KeyCode::Enter)), "{size:?}");

        // Nor however else you come there, once the form has long been read.
        let by_tab = |app: &mut App| press(app, KeyCode::Tab);
        let by_a_click = |app: &mut App| {
            let area = composer_area(app, size.0, size.1).expect("a prompt");
            click(app, area.as_position())
        };
        let ways: [Way<'_>; 2] = [&by_tab, &by_a_click];
        for way in ways.iter().filter(|_| focus == Focus::Navigating) {
            let mut app = shown(preview(1));
            resize(&mut app, size);
            app.put_keys(focus);
            settle(&mut app);
            assert!(!installs(&way(&mut app)), "{size:?}");
            assert!(!app.out_of_the_page(), "{size:?}");
            app.drawn(Instant::now());
            assert!(!installs(&press(&mut app, KeyCode::Enter)), "{size:?}");
            settle(&mut app);
            assert!(installs(&press(&mut app, KeyCode::Enter)), "{size:?}");
        }

        let mut app = asking();
        resize(&mut app, size);
        app.put_keys(focus);
        for key in [KeyCode::Down, KeyCode::Char('y')] {
            assert!(!reads(&press(&mut app, key)), "{size:?}");
        }
        app.go_to_view(&Place::Factory, Some(View::Chat), focus);
        for _ in 0..3 {
            assert!(!reads(&press(&mut app, KeyCode::Enter)), "{size:?}");
        }
        let form = app.launch.as_ref().expect("the form");
        assert_eq!((form.step, form.picked), (Step::Asking, None), "{size:?}");
        settle(&mut app);
        assert!(reads(&press(&mut app, KeyCode::Char('y'))), "{size:?}");
    }
}

/// `esc` among the places drops no form, and what's pasted there is no answer.
#[test]
fn out_of_the_page_a_form_is_neither_dropped_nor_written_in() {
    let mut app = crate::tui::first_launch::tests::answering();
    app.put_keys(Focus::Navigating);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('x'));
    app.paste("tests");
    let form = app.launch.as_ref().expect("the form");
    assert_eq!(form.answer.text(), "");
    assert_eq!(app.screen, Screen::Chat);
}

/// A double press as an item takes the place of the one that went neither
/// resumes nor discards what you haven't seen.
#[test]
fn an_interrupted_run_settles_before_it_is_resumed_or_discarded() {
    for key in ['r', 'd'] {
        let mut app = small();
        let runs = [8, 9].map(|n| run(n, "all", RunStatus::Interrupted));
        app.update(Msg::Runs(runs.to_vec()));
        app.open_waiting();
        app.drawn(std::time::Instant::now());
        assert!(app.animating(), "until it takes its keys");
        assert_eq!(press(&mut app, KeyCode::Char(key)), []);
        assert!(app.dialog.is_none(), "{key}: only just there");
        settle(&mut app);
        assert!(!app.animating());
        app.update(Msg::Runs(vec![runs[1].clone()]));
        assert_eq!(app.waiting_selected(), Some(Item::Run(9)));
        app.drawn(std::time::Instant::now());
        assert_eq!(press(&mut app, KeyCode::Char(key)), []);
        assert!(app.dialog.is_none(), "{key}: 9 took its place");
        settle(&mut app);
        let acts = press(&mut app, KeyCode::Char(key));
        assert!(!acts.is_empty() || app.dialog.is_some(), "{key}");
    }
}
