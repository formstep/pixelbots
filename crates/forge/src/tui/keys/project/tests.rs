//! The ways between a project's page, what opens from it and the prompt, and
//! what a key does on each.

use super::*;
use crate::tui::app::{Msg, Request, Screen};
use crate::tui::board::tests::{arrives, card, shop_board as cards, workflows};
use crate::tui::board::{BoardCall, BoardMsg, Hold};
use crate::tui::keys::asks::tests::{ask, settle, show};
use crate::tui::keys::tests::{ctrl, hint_line, press, type_text, with_bots};
use crate::tui::mouse::tests::click_on;
use crate::tui::project::tests::{SMALL, SMALLEST, cards_of, forty, forty_cards, on, read, resize};
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::view::tests::screen;
use forge_proto::{CardColumn, CardWorkflowRun, GrantScope, RunStatus, Set, WorkflowStatus};

/// The page of `shop`, one of two projects, with the canvas's cards and the
/// keys on the first of the backlog, #64.
pub(crate) fn on_board() -> App {
    let mut app = with_bots();
    app.update(listed(vec![shop(&["developer"]), project("web", &[])]));
    app.go_to_project("shop");
    arrives(&mut app, cards());
    on(&mut app, 64);
    app
}

/// Card #83, opened, which `asks` you something if it's said.
fn in_83(asks: &str) -> App {
    let mut app = forty();
    read(&mut app, 83);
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

/// The last row of the screen in a terminal this big.
fn footer(app: &mut App, size: (u16, u16)) -> String {
    resize(app, size);
    let shown = screen(app, size.0, size.1);
    shown.lines().last().expect("a footer").to_string()
}

#[test]
fn enter_goes_one_in_and_esc_one_out() {
    let mut app = forty();
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.screen, app.focus), (Screen::Chat, Focus::Typing));
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, app.at()), (Screen::Project, At::Chat));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.screen, app.focus), (Screen::About, Focus::Within));
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, app.at()), (Screen::Project, At::About));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.card_page(), app.focus), (Some(83), Focus::Within));
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Typing);
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, app.card_at()), (Screen::Project, Some(83)));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Projects);
}

/// On a card they change the column, on a row the screen.
#[test]
fn the_arrows_and_hjkl_move_between_rows_columns_and_cards() {
    let mut app = on_board();
    press(&mut app, KeyCode::Down);
    assert_eq!(app.card_at(), Some(65));
    for (key, card) in [('k', 64), ('j', 65), ('l', 63), ('l', 61), ('h', 63)] {
        press(&mut app, KeyCode::Char(key));
        assert_eq!(app.card_at(), Some(card), "{key}");
    }
    press(&mut app, KeyCode::Home);
    assert_eq!(app.at(), At::Chat);
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.screen, Screen::Project, "no letter leaves the page");
    press(&mut app, KeyCode::Left);
    assert_eq!(app.screen, Screen::Chat);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Right);
    assert_eq!((app.screen, app.at()), (Screen::Project, At::Chat));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.screen, Screen::Files);
}

/// Moving, adding, assigning and editing a card is what you ask a bot for
/// (ADR 38), and a letter with no use must not begin a message.
#[test]
fn no_letter_changes_a_card_or_writes() {
    let mut app = on_board();
    for key in [None, Some(KeyCode::Enter)] {
        key.map(|key| press(&mut app, key));
        let at = (app.screen, app.focus, app.card_at());
        for letter in "<>aceox@bip".chars() {
            assert_eq!(press(&mut app, KeyCode::Char(letter)), [], "{letter}");
            assert_eq!((app.screen, app.focus, app.card_at()), at, "{letter}");
            assert_eq!(app.dialog, None, "{letter}");
            assert!(app.composer.is_empty(), "{letter}");
        }
    }
}

/// No key answers an ask from the page, and the way in never does, however
/// often it's pressed on the way.
#[test]
fn an_ask_on_a_card_takes_no_key_until_its_opened_and_seen() {
    let mut app = forty();
    on(&mut app, 83);
    show(&mut app, vec![ask(7, "#83", "cargo test", &["cargo test"])]);
    for key in ['1', '2', '3', '4', 'n', 'e', 'y'] {
        assert_eq!(resolves(&press(&mut app, KeyCode::Char(key))), [], "{key}");
        assert_eq!(app.screen, Screen::Project, "{key}");
    }
    assert_eq!(resolves(&press(&mut app, KeyCode::Enter)), []);
    app.drawn(std::time::Instant::now());
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))), []);
    settle(&mut app);
    assert_eq!(resolves(&press(&mut app, KeyCode::Enter)), []);
    let answers = resolves(&press(&mut app, KeyCode::Char('1')));
    assert_eq!(answers, [GrantScope::Once]);
}

#[test]
fn while_you_write_on_a_card_its_ask_takes_no_key() {
    let mut app = in_83("cargo test");
    press(&mut app, KeyCode::Tab);
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))), []);
    assert_eq!(app.composer.text(), "1");
}

/// Answered in place: the keys stay on the card, whose text is there again.
#[test]
fn an_ask_is_answered_on_its_card_which_stays_in_view() {
    let mut app = in_83("cargo test");
    press(&mut app, KeyCode::Down);
    let answers = resolves(&press(&mut app, KeyCode::Enter));
    assert_eq!(answers.len(), 1, "the one picked");
    app.update(Msg::Asks(Vec::new()));
    assert_eq!((app.card_page(), app.focus), (Some(83), Focus::Within));
    let shown = screen(&app, 80, 24);
    assert!(!shown.contains("wants to run"), "{shown}");
    assert!(shown.contains("I'll start with the writer."), "{shown}");
}

/// `esc` is the way out here, so it can't also put an ask off.
#[test]
fn esc_leaves_an_ask_open_and_unpicks_its_answer() {
    let mut app = in_83("cargo test");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, app.card_at()), (Screen::Project, Some(83)));
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert!(screen(&app, 80, 24).contains("wants to run a command"));
    assert_eq!(resolves(&press(&mut app, KeyCode::Enter)), []);
}

/// An ask that comes as you read the card isn't answered by the key you
/// were about to press.
#[test]
fn an_ask_that_comes_as_you_read_waits_before_it_takes_keys() {
    let mut app = in_83("");
    let asked = ask(7, "#83", "cargo test", &["cargo test"]);
    app.update(Msg::Asks(vec![asked]));
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))), []);
    settle(&mut app);
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))).len(), 1);
}

/// The project's own chat has its asks too, and its row says so.
#[test]
fn an_ask_in_the_projects_chat_is_answered_there() {
    let mut app = forty();
    let asked = ask(7, "shop", "cargo test", &["cargo test"]);
    show(&mut app, vec![asked]);
    let shown = screen(&app, 80, 24);
    assert!(
        shown.contains(" › chat     ◆ developer · run `cargo test`"),
        "{shown}"
    );
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert_eq!(resolves(&press(&mut app, KeyCode::Char('1'))).len(), 1);
}

/// What stops is what's in view.
#[test]
fn ctrl_c_stops_the_open_cards_run_and_nothing_on_the_page() {
    let mut app = forty();
    let mut run = crate::tui::keys::tests::run(83, "#83", RunStatus::Running);
    run.card = Some(83);
    app.update(Msg::Runs(vec![run]));
    let cancels = Effect::Request(Request::Cancel(83));
    on(&mut app, 83);
    assert!(!ctrl(&mut app, 'c').contains(&cancels));
    press(&mut app, KeyCode::Enter);
    assert!(ctrl(&mut app, 'c').contains(&cancels));
    app.open_card(88);
    assert!(
        !ctrl(&mut app, 'c').contains(&cancels),
        "nothing runs there"
    );
}

/// A click puts the keys on a row or a card, and a second one opens it.
#[test]
fn a_click_goes_to_what_its_on_and_a_second_opens_it() {
    let mut app = forty();
    click_on(&mut app, "#84 Retry");
    assert_eq!((app.screen, app.card_at()), (Screen::Project, Some(84)));
    let effects = click_on(&mut app, "#84 Retry");
    assert_eq!(app.card_page(), Some(84));
    let reads = Effect::Request(Request::Board(BoardCall::Open(84)));
    assert!(effects.contains(&reads));

    press(&mut app, KeyCode::Esc);
    click_on(&mut app, "about  ");
    assert_eq!((app.screen, app.at()), (Screen::Project, At::About));
    click_on(&mut app, "about  ");
    assert_eq!(app.screen, Screen::About);

    // From the prompt the first one only gives the page its keys.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Tab);
    click_on(&mut app, "about  ");
    assert_eq!((app.screen, app.focus), (Screen::Project, Focus::Within));
}

#[test]
fn a_click_on_a_column_out_of_view_brings_it_in() {
    let mut app = forty();
    click_on(&mut app, "done 21");
    assert_eq!(app.card_at(), Some(79));
    click_on(&mut app, "ready 3");
    assert_eq!(app.card_at(), Some(88));
}

/// The keys that move come first, and the way out stays at every size.
#[test]
fn the_footer_names_the_keys_of_what_the_keys_are_on() {
    let mut app = forty();
    let at_80 = "   ↑/↓ pick   ⏎ open   tab ask   esc projects   ←/→ screens     ● Forge is on";
    assert_eq!(footer(&mut app, SMALL), at_80);
    on(&mut app, 85);
    let at_60 = "   ↑/↓ card   ←/→ column   ⏎ open   esc projects     ● on";
    assert_eq!(footer(&mut app, SMALLEST), at_60);
    app.show(Screen::About, Focus::Within);
    let about = "   tab ask   esc back   ←/→ screens   / commands   ! shell      ● Forge is on";
    assert_eq!(footer(&mut app, SMALL), about);
    app.go_to_chat("shop", Focus::Typing);
    assert!(footer(&mut app, SMALL).starts_with("   ⏎ send   esc back "));

    let mut app = in_83("cargo test");
    let asks = "   ↑/↓ pick   1–4 allow   n deny   e edit   tab write   esc back         ● on";
    assert_eq!(footer(&mut app, SMALL), asks);
}

/// `esc` is the one key that must be found at every size, and stop the one
/// you need fast: in the smallest terminal the others go before it.
#[test]
fn stop_and_the_way_out_stay_in_the_footer_while_a_bot_works() {
    for focus in [Focus::Within, Focus::Typing] {
        let mut app = in_83("");
        app.focus = focus;
        for size in [SMALLEST, SMALL] {
            let footer = footer(&mut app, size);
            assert!(footer.contains("^c stop"), "{focus:?}: {footer}");
            assert!(footer.contains("esc back"), "{focus:?}: {footer}");
        }
        for width in 20..60 {
            let footer = footer(&mut app, (width, 20));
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
    let mut app = forty();
    on(&mut app, 83);
    app.update(Msg::Disconnected);
    let at_80 = footer(&mut app, SMALL);
    let says = "× Forge is off · waiting for it…";
    assert!(at_80.ends_with(says), "{at_80}");
    assert!(at_80.contains("esc projects"), "{at_80}");
    let at_60 = footer(&mut app, SMALLEST);
    assert!(at_60.ends_with("  × off"), "{at_60}");
    assert!(at_60.contains("esc projects"), "{at_60}");
}

/// With one project there's nowhere out of it.
#[test]
fn esc_in_the_only_project_does_nothing_and_isnt_offered() {
    let mut app = forty();
    app.update(listed(vec![shop(&["developer"])]));
    cards_of(&mut app, "shop", forty_cards());
    on(&mut app, 83);
    assert!(!hint_line(&app).contains("esc"), "{}", hint_line(&app));
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, app.card_at()), (Screen::Project, Some(83)));
}

fn call(effects: &[Effect]) -> Option<&BoardCall> {
    match effects {
        [Effect::Request(Request::Board(call))] => Some(call),
        _ => None,
    }
}

fn said(app: &App) -> Option<(&str, bool)> {
    let notice = app.board.notice.as_ref();
    notice.map(|n| (n.text.as_str(), n.refused))
}

/// #61, at work, with workflow run #3 as `status` says.
fn working(app: &mut App, status: WorkflowStatus, you_paused: bool) {
    let mut board = cards();
    board.cards[3].workflow_run = Some(CardWorkflowRun {
        number: 3,
        workflow: "feature".into(),
        status,
        you_paused,
    });
    app.update(Msg::Board(BoardMsg::Loaded(board)));
}

#[test]
fn space_pauses_a_cards_workflow_run_and_lets_only_one_you_paused_go_on() {
    let mut app = on_board();
    app.open_card(64);
    assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
    assert_eq!(said(&app), Some(("nothing goes on #64 to pause", true)));
    app.open_card(61);
    assert_eq!(press(&mut app, KeyCode::Char(' ')), [], "a bot's run");
    assert_eq!(
        said(&app),
        Some(("only a workflow run pauses; ^c stops run #152", true))
    );
    assert!(!hint_line(&app).contains("space"), "{}", hint_line(&app));

    working(&mut app, WorkflowStatus::Running, false);
    assert!(
        hint_line(&app).contains("space pause"),
        "{}",
        hint_line(&app)
    );
    let paused = press(&mut app, KeyCode::Char(' '));
    let pause = BoardCall::Hold {
        run: 3,
        hold: Hold::Pause,
    };
    assert_eq!(call(&paused), Some(&pause));
    assert_eq!(press(&mut app, KeyCode::Char(' ')), [], "one at a time");
    app.update(Msg::Board(BoardMsg::Held(Ok((3, WorkflowStatus::Paused)))));
    assert_eq!(
        said(&app),
        Some(("workflow run #3 paused: it starts no step more", false))
    );

    working(&mut app, WorkflowStatus::Paused, true);
    assert!(
        hint_line(&app).contains("space go on"),
        "{}",
        hint_line(&app)
    );
    let resume = BoardCall::Hold {
        run: 3,
        hold: Hold::Resume,
    };
    assert_eq!(call(&press(&mut app, KeyCode::Char(' '))), Some(&resume));
    let why = "workflow run #3 is running; only a paused one can be resumed";
    app.update(Msg::Board(BoardMsg::Held(Err(why.into()))));
    assert_eq!(said(&app), Some((why, true)));

    // At a gate: only your answer in Waiting moves it.
    working(&mut app, WorkflowStatus::WaitingGate, false);
    assert!(!hint_line(&app).contains("space"), "{}", hint_line(&app));
    assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
    assert_eq!(
        said(&app),
        Some((
            "workflow run #3 waits for your OK at a gate: answer it in Waiting",
            true
        ))
    );

    // A step paused it: it asks you, and a key pressed in passing
    // doesn't give its steps their attempts again.
    working(&mut app, WorkflowStatus::Paused, false);
    assert!(!hint_line(&app).contains("space"), "{}", hint_line(&app));
    assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
    let (text, refused) = said(&app).expect("said why");
    assert!(text.starts_with("workflow run #3 asks you"), "{text}");
    assert!(refused);
}

#[test]
fn slash_workflow_names_a_cards_workflow_and_starts_nothing() {
    let mut app = on_board();
    app.update(Msg::Board(BoardMsg::Workflows(workflows())));
    let labels = |items: Vec<crate::tui::completion::Item>| -> Vec<String> {
        items.into_iter().map(|i| i.label).collect()
    };
    let cards_offered = labels(crate::tui::board::workflow_words(&app, &[]));
    assert!(
        cards_offered.contains(&"#64".to_string()),
        "{cards_offered:?}"
    );
    assert!(
        !cards_offered.contains(&"#58".to_string()),
        "done: {cards_offered:?}"
    );
    assert_eq!(
        labels(crate::tui::board::workflow_words(&app, &["64"])),
        ["feature", "none"],
        "only workflows for cards"
    );

    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "workflow #64 feature");
    let named = press(&mut app, KeyCode::Enter);
    assert_eq!(app.card_page(), Some(64));
    let edit = match named.last() {
        Some(Effect::Request(Request::Board(BoardCall::Edit(edit)))) => edit.clone(),
        other => panic!("no edit: {other:?}"),
    };
    assert_eq!(
        (edit.number, edit.workflow, edit.assignee),
        (64, Some(Set::To("feature".into())), None)
    );
    // One change at a time: the next waits for forged's answer, and so
    // do the keys that would change something.
    assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "workflow 61 feature");
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    let waits = app.entries().last().map(|e| e.text.clone());
    assert!(waits.is_some_and(|said| said.starts_with("the board waits")));
    let notes = app.entries().len();
    app.go_to_project("shop");
    let named = card(64, CardColumn::Backlog, "Keys");
    app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(named)))));
    assert_eq!(said(&app), Some(("#64 · backlog", false)));
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("\n   shop   #64 · backlog"), "{shown}");
    assert_eq!(app.entries().len(), notes, "said on the page alone");

    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "workflow 64 none");
    let cleared = press(&mut app, KeyCode::Enter);
    assert!(matches!(
        cleared.last(),
        Some(Effect::Request(Request::Board(BoardCall::Edit(e)))) if e.workflow == Some(Set::Clear)
    ));
    // Refused, the keys stay on the card and it says why.
    let why = "card #64 changed since you saw it; look again";
    app.update(Msg::Board(BoardMsg::Changed(Err(why.into()))));
    assert_eq!(said(&app), Some((why, true)));
    assert_eq!(app.board.current().map(|c| c.number), Some(64));
    // A card that isn't on the board is refused for itself, not because
    // a change waits.
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "workflow 99 feature");
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert!(!app.board.awaiting, "nothing waits");
    let refused = app.entries().last().map(|e| e.text.clone());
    let none = "there's no card #99 on the board";
    assert_eq!(refused.as_deref(), Some(none));
}
