use super::*;
use crate::tui::app::Msg;
use crate::tui::keys::tests::{ctrl, press, run, with_bots};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::knowledge;
use crate::tui::messages::{Place as Scrolled, tests::opened};
use crate::tui::projects::tests::{listed, project, shop};
use forge_proto::RunStatus;

/// `shop` and `checkout` and two bots, on `shop`'s board in a terminal
/// `width` wide, the keys out of the page.
pub(super) fn on_shop(width: u16) -> App {
    let mut app = with_bots();
    app.board.visit();
    app.update(listed(vec![project("checkout", &[]), shop(&[])]));
    app.update(Msg::Resized { width, height: 32 });
    app.go_to_place(&in_project("shop"), Focus::Navigating);
    app
}

fn in_project(name: &str) -> Place {
    Place::Project(name.into())
}

fn at(app: &App) -> (Place, Option<View>) {
    (app.place_lit(), app.view_lit())
}

#[test]
fn beside_the_page_the_arrows_go_to_another_place_and_another_view() {
    let mut app = on_shop(120);
    press(&mut app, KeyCode::Down);
    assert_eq!(at(&app), (in_project("checkout"), Some(View::Board)));
    for _ in ["+ new project", "lead"] {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(at(&app), (Place::Bot("lead".into()), Some(View::Work)));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.view_lit(), Some(View::Memory));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.view_lit(), Some(View::Memory), "the last");
    for _ in 0..9 {
        press(&mut app, KeyCode::Up);
    }
    assert_eq!(at(&app), (Place::Waiting, None), "the first");
    assert_eq!(app.focus(), Focus::Navigating, "all along");
}

/// It's no place: the page of the one you came from stays, from above and
/// from below, with the view it was on.
#[test]
fn walking_over_new_project_opens_nothing_and_leaves_the_page() {
    for (width, focus) in [(120, Focus::Navigating), (80, Focus::Places)] {
        let mut app = on_shop(width);
        app.go_to_view(&in_project("checkout"), Some(View::Chat), focus);
        let from_above = at(&app);
        assert_eq!(press(&mut app, KeyCode::Down), []);
        assert_eq!(app.stop_lit(), Stop::New(Wanted::Project), "at {width}");
        assert_eq!((at(&app), app.focus()), (from_above.clone(), focus));
        for key in [KeyCode::Left, KeyCode::Right, KeyCode::Esc] {
            press(&mut app, key);
            assert_eq!(
                app.stop_lit(),
                Stop::New(Wanted::Project),
                "{key} at {width}"
            );
            assert_eq!((at(&app), app.focus()), (from_above.clone(), focus));
        }
        assert!(app.composer.is_empty());
        press(&mut app, KeyCode::Up);
        assert_eq!(app.stop_lit(), Stop::Place(in_project("checkout")));
        assert_eq!(at(&app), from_above, "on the view you left it on");

        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        let lead = Place::Bot("lead".into());
        assert_eq!(app.stop_lit(), Stop::Place(lead.clone()));
        press(&mut app, KeyCode::Up);
        assert_eq!(app.stop_lit(), Stop::New(Wanted::Project));
        assert_eq!(app.place_lit(), lead, "whose page stays");
    }
}

#[test]
fn new_project_is_left_with_the_keys_and_by_going_anywhere_else() {
    let on_it = |width| {
        let mut app = on_shop(width);
        app.go_to_place(&in_project("checkout"), Focus::Places);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.stop_lit(), Stop::New(Wanted::Project));
        app
    };
    let mut app = on_it(120);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus(), Focus::Typing);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.stop_lit(), Stop::Place(in_project("checkout")));

    let mut app = on_it(120);
    app.go_to_view(
        &in_project("checkout"),
        Some(View::Board),
        Focus::Navigating,
    );
    assert_eq!(app.stop_lit(), Stop::Place(in_project("checkout")));

    // The terminal's size leaves it where it is, among the places.
    let mut app = on_it(120);
    for (width, focus) in [(80, Focus::Places), (120, Focus::Navigating)] {
        app.update(Msg::Resized { width, height: 32 });
        assert_eq!(
            (app.stop_lit(), app.focus()),
            (Stop::New(Wanted::Project), focus),
            "{width}"
        );
    }
    // And the rule may go while you're there.
    let mut bots = app.bots.clone();
    for bot in &mut bots {
        bot.proposes_projects = false;
    }
    app.update(Msg::Bots(bots));
    assert_eq!(app.stop_lit(), Stop::Place(in_project("checkout")));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.stop_lit(), Stop::Place(Place::Bot("lead".into())));
}

#[test]
fn a_place_opens_on_the_view_you_left_it_on() {
    let mut app = on_shop(120);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.view_lit(), Some(View::Chat));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.view_lit(), Some(View::Board), "checkout's first");
    press(&mut app, KeyCode::Up);
    assert_eq!(at(&app), (in_project("shop"), Some(View::Chat)));
}

#[test]
fn enter_goes_in_and_esc_comes_out_and_goes_no_further() {
    let mut app = on_shop(120);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus(), Focus::Within);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus(), Focus::Navigating);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus(), Focus::Navigating, "nothing");
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus(), Focus::Typing, "a chat is written in");
}

#[test]
fn ctrl_o_opens_what_waits_and_leads_nowhere_while_nothing_does() {
    for width in [80, 120] {
        let mut app = on_shop(width);
        let before = (at(&app), app.focus());
        assert_eq!(ctrl(&mut app, 'o'), []);
        assert_eq!((at(&app), app.focus()), before, "at {width}");
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
        ctrl(&mut app, 'o');
        assert_eq!(app.place_lit(), Place::Waiting, "at {width}");
        assert_eq!(app.focus(), Focus::Within, "at {width}");
    }
}

/// The views are a step of their own there, and the places have the whole
/// screen.
#[test]
fn a_narrow_terminal_has_the_places_a_step_out_of_the_views() {
    let mut app = on_shop(80);
    for key in [KeyCode::Down, KeyCode::Up] {
        press(&mut app, key);
        assert_eq!(app.place_lit(), in_project("shop"), "nothing");
        assert!(app.page_on_screen());
    }
    press(&mut app, KeyCode::Right);
    assert_eq!(app.view_lit(), Some(View::Chat));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus(), Focus::Places);
    assert!(!app.page_on_screen(), "the places are in its stead");
    press(&mut app, KeyCode::Right);
    assert_eq!(app.view_lit(), Some(View::Chat), "it has no views in view");
    press(&mut app, KeyCode::Down);
    assert_eq!(app.place_lit(), in_project("checkout"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus(), Focus::Navigating);
    // A place without views has no step between.
    app.go_to_place(&Place::Waiting, Focus::Places);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus(), Focus::Within);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus(), Focus::Places);
    // And the next one's views are the step into that again.
    press(&mut app, KeyCode::Down);
    assert_eq!(
        (app.place_lit(), app.focus()),
        (Place::Factory, Focus::Places)
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus(), Focus::Navigating);
}

#[test]
fn a_terminal_that_gets_wider_or_narrower_keeps_the_keys_on_their_step() {
    let mut app = on_shop(120);
    let resized = |app: &mut App, width| {
        app.update(Msg::Resized { width, height: 32 });
        app.focus()
    };
    assert_eq!(resized(&mut app, 80), Focus::Navigating, "the views");
    press(&mut app, KeyCode::Esc);
    assert_eq!(resized(&mut app, 120), Focus::Navigating, "the sidebar");
    press(&mut app, KeyCode::Enter);
    for width in [80, 120] {
        assert_eq!(resized(&mut app, width), Focus::Within, "the page");
    }
}

/// Passing five projects doesn't load five.
#[test]
fn a_place_loads_once_you_have_rested_on_it() {
    let mut app = on_shop(120);
    app.now_ms = 1_000;
    assert_eq!(press(&mut app, KeyCode::Down), [], "it says nothing yet");
    assert!(app.animating(), "so that time goes on");
    app.now_ms = 1_200;
    assert_eq!(app.update(Msg::Tick), []);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Down);
    app.now_ms = 1_440;
    assert_eq!(app.update(Msg::Tick), [], "it rests anew");
    app.now_ms = 1_450;
    let load = |name: &str| Effect::Request(Request::Board(BoardCall::Load(name.into())));
    let loads = app.update(Msg::Tick);
    assert!(loads.contains(&load("checkout")), "{loads:?}");
    assert!(!loads.contains(&load("shop")), "{loads:?}");
    assert_eq!(app.update(Msg::Tick), [], "once");
    // Going in doesn't wait.
    press(&mut app, KeyCode::Up);
    let loads = press(&mut app, KeyCode::Enter);
    assert!(loads.contains(&load("shop")), "{loads:?}");
}

/// The two bots show the same board, `all`: the one you pass picks it, and
/// it's still to be asked for on the one you rest on.
#[test]
fn a_place_you_hurry_to_loads_what_the_one_before_would_have() {
    let load = |name: &str| Effect::Request(Request::Board(BoardCall::Load(name.into())));
    let chat = |loads: &[Effect], name: &str| {
        let asks = |effect: &Effect| matches!(effect, Effect::Request(Request::LoadHistory(chat)) if chat == name);
        loads.iter().any(asks)
    };
    for steps in [3, 4] {
        let mut app = on_shop(120);
        app.now_ms = 1_000;
        for step in 1..=steps {
            app.now_ms += 100 * step;
            assert_eq!(press(&mut app, KeyCode::Down), []);
        }
        assert!(matches!(app.place_lit(), Place::Bot(_)));
        app.now_ms += REST_MS;
        let loads = app.update(Msg::Tick);
        assert!(loads.contains(&load("all")), "{steps}: {loads:?}");
        assert!(!loads.contains(&load("checkout")), "{steps}: {loads:?}");
        assert!(!chat(&loads, "checkout"), "{steps}: {loads:?}");
        assert_eq!(app.update(Msg::Tick), [], "once");
    }
}

/// `esc` leads out to the places, and there the arrows go through them all.
#[test]
fn from_a_page_without_views_the_arrows_stay_among_the_places() {
    let mut app = on_shop(80);
    app.go_to_place(&Place::Waiting, Focus::Within);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus(), Focus::Places);
    let developer = Place::Bot("developer".into());
    for (key, end) in [(KeyCode::Down, developer), (KeyCode::Up, Place::Waiting)] {
        for _ in 0..9 {
            press(&mut app, key);
            assert_eq!(app.focus(), Focus::Places);
        }
        assert_eq!(app.place_lit(), end);
        assert!(!app.page_on_screen());
    }
}

/// `←/→` go through its five views, and it opens on the one you left.
#[test]
fn the_factory_is_under_what_waits_with_knowledge_and_settings_among_its_views() {
    let mut app = on_shop(120);
    press(&mut app, KeyCode::Up);
    assert_eq!(
        at(&app),
        (Place::Factory, Some(View::Chat)),
        "the first time"
    );
    for view in [View::Activity, View::Used, View::Knowledge, View::Settings] {
        press(&mut app, KeyCode::Right);
        assert_eq!(at(&app), (Place::Factory, Some(view)));
        assert_eq!(app.focus(), Focus::Navigating);
    }
    press(&mut app, KeyCode::Right);
    assert_eq!(app.view_lit(), Some(View::Settings), "the last");
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.place_lit(), Place::Waiting);
    press(&mut app, KeyCode::Down);
    assert_eq!(at(&app), (Place::Factory, Some(View::Knowledge)));
    // Under 110 columns its views are a step of their own.
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    press(&mut app, KeyCode::Enter);
    for focus in [Focus::Navigating, Focus::Places] {
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.focus(), focus);
    }
}

/// Without a factory there's one place, so nothing leads out to the places,
/// and no footer says so.
#[test]
fn without_a_factory_only_the_views_are_out_of_the_page() {
    use crate::tui::keys::tests::hint_line;
    for width in [60, 80, 120] {
        let mut app = App::default();
        app.update(Msg::Resized { width, height: 24 });
        app.update(Msg::NoFactory(crate::tui::new_factory::tests::in_shop()));
        assert_eq!(at(&app), (Place::Factory, Some(View::New)));
        assert_eq!(app.focus(), Focus::Typing, "in the form");
        press(&mut app, KeyCode::Esc);
        for key in [KeyCode::Esc, KeyCode::Up, KeyCode::Down] {
            press(&mut app, key);
            assert_eq!(app.focus(), Focus::Navigating, "{key} at {width}");
            assert_eq!(at(&app), (Place::Factory, Some(View::New)));
        }
        assert_eq!(hint_line(&app), "←/→ view · ⏎ make a factory");
        press(&mut app, KeyCode::Right);
        assert_eq!(app.view_lit(), Some(View::Settings));
        assert_eq!(hint_line(&app), "←/→ view · ⏎ settings");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.focus(), Focus::Within);
        assert!(hint_line(&app).ends_with("esc back"), "{}", hint_line(&app));
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Left);
        assert_eq!(app.view_lit(), Some(View::New));
        // Once there's a factory its chat opens in the form's place.
        app.update(Msg::Connected {
            daemon: "1".into(),
            factory: "shop".into(),
        });
        assert_eq!(at(&app), (Place::Factory, Some(View::Chat)));
    }
}

/// The project you were on isn't in the sidebar any more, so the footer
/// names the way to the one place that is.
#[test]
fn from_a_project_whose_factory_went_the_footer_leads_to_the_place_left() {
    use crate::tui::keys::tests::hint_line;
    for width in [80, 120] {
        let mut app = on_shop(width);
        app.update(Msg::NoFactory(crate::tui::new_factory::tests::in_shop()));
        assert_eq!(app.place_lit(), in_project("shop"), "at {width}");
        if width == 80 {
            assert_eq!(hint_line(&app), "esc places · ←/→ view");
            press(&mut app, KeyCode::Esc);
            assert_eq!(app.focus(), Focus::Places);
            assert_eq!(hint_line(&app), "↑/↓ place · ⏎ open");
        } else {
            assert_eq!(hint_line(&app), "↑/↓ place · ←/→ view");
        }
        press(&mut app, KeyCode::Down);
        assert_eq!(at(&app), (Place::Factory, Some(View::New)), "at {width}");
        assert!(app.page_on_screen(), "at {width}");
    }
}

/// A click on a place shows its page, also where a narrow terminal has the
/// places over it.
#[test]
fn a_click_on_a_place_shows_its_page() {
    use crate::tui::mouse::tests::click_on;
    use crate::tui::view::tests::screen;
    for (name, place) in [
        ("waiting", Place::Waiting),
        ("factory", Place::Factory),
        ("checkout", in_project("checkout")),
        ("developer", Place::Bot("developer".into())),
    ] {
        let mut app = on_shop(80);
        app.put_keys(Focus::Places);
        screen(&app, 80, 32);
        click_on(&mut app, name);
        assert_eq!(app.place_lit(), place);
        assert!(app.page_on_screen(), "{name}");
        let views = app.views_of(&place);
        let within = if views.is_empty() {
            Focus::Within
        } else {
            Focus::Navigating
        };
        assert_eq!(app.focus(), within, "{name}");
    }
}

#[test]
fn passing_a_place_keeps_its_open_card_and_every_draft() {
    let mut app = on_shop(120);
    crate::tui::board::tests::arrives(
        &mut app,
        forge_proto::BoardInfo {
            project: "shop".into(),
            ..crate::tui::board::tests::board()
        },
    );
    app.open_card(61);
    app.write_here();
    crate::tui::keys::tests::type_text(&mut app, "half a thought");
    app.go_out();
    press(&mut app, KeyCode::Down);
    assert!(app.composer.is_empty(), "checkout's own");
    press(&mut app, KeyCode::Up);
    assert_eq!(app.card_page(), Some(61));
    assert_eq!(app.composer.text(), "half a thought");
}

/// A project that ends or a bot that's taken out while you're there.
#[test]
fn from_a_place_that_goes_you_come_to_the_next_and_the_rule_says_which_went() {
    use crate::tui::view::tests::screen;
    let mut app = on_shop(120);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.place_lit(), in_project("checkout"));
    app.update(listed(vec![shop(&[])]));
    assert_eq!(app.place_lit(), Place::Bot("lead".into()));
    let shown = screen(&app, 120, 32);
    assert!(shown.contains("checkout isn't there any more"), "{shown}");

    app.go_to_bot("developer", View::Work);
    let rest = app.bots.iter().filter(|bot| bot.id != "developer").cloned();
    let rest = rest.collect();
    app.update(Msg::Bots(rest));
    let lead = Place::Bot("lead".into());
    assert_eq!(app.place_lit(), lead, "it was the last bot");
    let shown = screen(&app, 120, 32);
    assert!(shown.contains("developer isn't there any more"), "{shown}");

    // One that goes elsewhere moves nothing.
    app.update(listed(vec![project("checkout", &[]), shop(&[])]));
    assert_eq!(app.place_lit(), lead);
}

/// Under 110 columns the places over the page would cover what went and
/// where your draft is.
#[test]
fn in_a_narrow_terminal_what_went_is_said_on_a_page_you_see() {
    use crate::tui::view::tests::screen;
    let last_bot_goes = |app: &mut App| {
        app.go_to_place(&Place::Bot("developer".into()), app.focus());
        let rest = app.bots.iter().filter(|bot| bot.id != "developer").cloned();
        let rest = rest.collect();
        app.update(Msg::Bots(rest));
        assert_eq!(app.place_lit(), Place::Bot("lead".into()));
    };
    for focus in [Focus::Navigating, Focus::Within] {
        let mut app = on_shop(80);
        app.go_to_place(&Place::Bot("developer".into()), focus);
        last_bot_goes(&mut app);
        assert_eq!(app.focus(), Focus::Navigating, "from {focus:?}");
        let shown = screen(&app, 80, 32);
        assert!(shown.contains("developer isn't there any more"), "{shown}");
    }
    let mut app = on_shop(80);
    app.put_keys(Focus::Places);
    last_bot_goes(&mut app);
    assert_eq!(app.focus(), Focus::Places, "the keys were there");
}

#[test]
fn a_letter_out_of_the_page_does_nothing() {
    let mut app = on_shop(120);
    for letter in "ynrd1x ".chars() {
        assert_eq!(press(&mut app, KeyCode::Char(letter)), []);
    }
    assert!(app.composer.is_empty());
    assert_eq!(at(&app), (in_project("shop"), Some(View::Board)));
}

/// In the page they're its own: they change the column, and never the place
/// or its view, nor on a card or on an ask that takes the keys.
#[test]
fn in_the_page_the_arrows_leave_neither_the_place_nor_its_view() {
    use crate::tui::keys::asks::tests::{ask, settle};
    let mut app = crate::tui::keys::project::tests::on_board();
    let board = at(&app);
    let both = [KeyCode::Right, KeyCode::Left];
    for key in both.into_iter().flat_map(|key| [key; 9]) {
        press(&mut app, key);
        assert_eq!((at(&app), app.focus()), (board.clone(), Focus::Within));
    }
    press(&mut app, KeyCode::Enter);
    for key in both {
        press(&mut app, key);
        assert_eq!(app.screen, Screen::Card);
    }

    let mut app = with_bots();
    app.update(Msg::Asks(vec![ask(7, "all", "cargo test", &["x"])]));
    app.open_waiting();
    settle(&mut app);
    for key in both {
        assert_eq!(press(&mut app, key), []);
        assert_eq!(app.screen, Screen::Waiting);
        assert!(app.live_card().is_some(), "the ask is still asked");
    }
}

/// Its chat isn't in view there.
#[test]
fn page_keys_do_nothing_on_a_projects_board() {
    let mut app = crate::tui::project::tests::forty();
    app.update(Msg::History {
        channel: "shop".into(),
        page: crate::tui::messages::tests::page("shop", 100, None),
    });
    assert_eq!(press(&mut app, KeyCode::PageUp), []);
    assert_eq!(app.place, Scrolled::Newest);
}

#[test]
fn page_keys_read_the_document_on_its_screen_and_the_chat_in_it() {
    let mut app = opened(100, (80, 24));
    press(&mut app, KeyCode::PageUp);
    let up = app.place.clone();
    assert_ne!(up, Scrolled::Newest, "up, back in the chat");
    press(&mut app, KeyCode::PageUp);
    assert_ne!(app.place, up);
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.place, up);
    press(&mut app, KeyCode::PageDown);
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.place, Scrolled::Newest, "never past the newest message");

    app.show(Screen::Knowledge, Focus::Within);
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
    app.update(Msg::Knowledge(KnowledgeMsg::Shown {
        id: 1,
        // Explicit hard breaks keep the paging fixture sixty rows long.
        text: Ok("a line  \n".repeat(60)),
    }));
    press(&mut app, KeyCode::PageDown);
    let on = app.knowledge.scroll;
    press(&mut app, KeyCode::PageDown);
    assert!(app.knowledge.scroll > on && on > 0, "{on}");
    press(&mut app, KeyCode::PageUp);
    assert_eq!(app.knowledge.scroll, on);
    for _ in 0..20 {
        press(&mut app, KeyCode::PageDown);
    }
    let end = app.knowledge.scroll;
    assert!(end < 60, "never past its end, so pgup moves at once: {end}");
    press(&mut app, KeyCode::PageUp);
    assert!(app.knowledge.scroll < end);
}
