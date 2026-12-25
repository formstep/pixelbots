//! A command's form: what opens it, what its keys do, and that it sends
//! what the command typed out in full would.

use super::*;
use crate::tui::app::{Effect, Focus, Screen};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{card, shop_board as board, workflows};
use crate::tui::commands::{self, Args, COMMANDS};
use crate::tui::dialog::{Dialog, Warning};
use crate::tui::keys::KeyMode;
use crate::tui::keys::tests::{press, run as listed_run, type_text, with_bots};
use crate::tui::mouse::tests::click;
use crate::tui::spots::Target;
use crate::tui::view::tests::screen;
use forge_proto::{CardColumn, RunStatus};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Position;

/// With a board, a running run and a stopped one: something to pick for
/// every command.
fn busy() -> App {
    let mut app = with_bots();
    app.update(Msg::Board(BoardMsg::Loaded(board())));
    app.update(Msg::Board(BoardMsg::Workflows(workflows())));
    app.update(Msg::Runs(vec![
        listed_run(8, "all", RunStatus::Running),
        listed_run(7, "all", RunStatus::Interrupted),
    ]));
    app
}

/// `typed` in the composer, then `⏎`.
fn enter(app: &mut App, typed: &str) -> Vec<Effect> {
    app.show(Screen::Chat, Focus::Typing);
    app.composer = typed.into();
    press(app, KeyCode::Enter)
}

/// What `typed` opens a form with.
fn asked(typed: &str) -> App {
    let mut app = busy();
    assert!(enter(&mut app, typed).is_empty(), "{typed}");
    assert!(app.composer.is_empty(), "{typed}");
    form(&app);
    app
}

fn form(app: &App) -> &Form {
    match &app.dialog {
        Some(Dialog::Form(form)) => form,
        other => panic!("no form: {other:?}"),
    }
}

/// Long enough after the last `⏎` for the last line to take one.
pub fn settle(app: &mut App) {
    if let Some(Dialog::Form(form)) = &mut app.dialog {
        form.entered = None;
    }
}

/// `⏎` on the last line, once you've read it.
fn send(app: &mut App) -> Vec<Effect> {
    settle(app);
    press(app, KeyCode::Enter)
}

/// Why the form is still open, and the part that's about.
fn why(app: &App) -> Option<(Option<usize>, &str)> {
    match &form(app).refused {
        Some(Refused::Field(at, why)) => Some((Some(*at), why)),
        Some(Refused::All(why)) => Some((None, why)),
        None => None,
    }
}

/// On a field to write in, which is all there is to fill in.
pub fn writing() -> App {
    asked("/install")
}

/// On the second of two lists, the first picked from.
pub fn picking() -> App {
    asked("/workflow #64")
}

/// On the line that sends, with all it needs.
pub fn filled_in() -> App {
    let mut app = asked("/cancel");
    press(&mut app, KeyCode::Enter);
    assert_eq!(form(&app).at, Line::Send);
    settle(&mut app);
    app
}

/// Sent, with forged's answer on its way.
pub fn sent() -> App {
    let mut app = filled_in();
    let effects = press(&mut app, KeyCode::Enter);
    assert!(matches!(effects[..], [Effect::Request(Request::Filled(_))]));
    app
}

/// forged said no.
pub fn refused() -> App {
    let mut app = sent();
    let no = "run #8 has ended";
    let answer = answer(&app, Msg::Note(format!("forge: {no}")), Some(no));
    app.update(answer);
    settle(&mut app);
    app
}

/// The last line tried too soon: nothing is picked in either list.
pub fn missing() -> App {
    let mut app = asked("/workflow");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    send(&mut app);
    assert!(matches!(form(&app).refused, Some(Refused::Field(0, _))));
    app
}

/// Forty cards to pick one from, the last picked, and another list below.
pub fn with_forty_cards() -> App {
    let mut app = busy();
    let cards = (31..=70).map(|n| card(n, CardColumn::Backlog, "Audit the session cookies"));
    app.update(Msg::Board(BoardMsg::Loaded(forge_proto::BoardInfo {
        cards: cards.collect(),
        ..board()
    })));
    enter(&mut app, "/workflow");
    for _ in 0..39 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter);
    app
}

/// forged's answer to what the form of `app` sent.
fn answer(app: &App, msg: Msg, refused: Option<&str>) -> Msg {
    let Stage::Sent(request) = &form(app).stage else {
        panic!("nothing is sent");
    };
    Msg::Filled(Box::new(Answered {
        request: (**request).clone(),
        msg,
        refused: refused.map(String::from),
    }))
}

fn last_note(app: &App) -> &str {
    app.entries().last().map_or("", |entry| entry.text.as_str())
}

#[test]
fn the_form_sends_what_the_command_typed_in_full_would() {
    let mut app = filled_in();
    let mut plain = busy();
    let [Effect::Request(request)] = &*enter(&mut plain, "/cancel #8") else {
        panic!("typed in full, it's sent as it is");
    };
    assert_eq!(plain.dialog, None);
    let filled = Request::Filled(Box::new(request.clone()));
    assert_eq!(send(&mut app), [Effect::Request(filled)]);

    let mut app = picking();
    press(&mut app, KeyCode::Enter);
    let typed = enter(&mut busy(), "/workflow #64 feature");
    assert!(matches!(typed.last(), Some(Effect::Request(_))));
    assert_eq!(send(&mut app), typed);
}

/// Whatever fits of what you typed is in the form, and the keys are on the
/// first thing that's missing.
#[test]
fn a_form_starts_with_what_you_typed() {
    let first_card = busy().board.info.expect("a board").cards[0].number;
    let on = |at, word: &str| Line::Choice(at, word.to_string());
    let cases: [(&str, &[&str], Line); 6] = [
        ("/install", &[], Line::Field(0)),
        ("/connect", &[], Line::Field(0)),
        ("/workflow", &[], on(0, &first_card.to_string())),
        ("/workflow #64", &["64"], on(1, "feature")),
        ("/cancel soon", &[], on(0, "8")),
        ("/discard ", &[], on(0, "7")),
    ];
    for (typed, words, at) in cases {
        let app = asked(typed);
        assert_eq!(form(&app).words(), words, "{typed}");
        assert_eq!(form(&app).at, at, "{typed}");
    }
}

/// Every command that needs words has a form that gets it to run, by its
/// keys alone.
#[test]
fn every_command_that_needs_words_runs_from_its_form() {
    let mut forms = 0;
    for command in COMMANDS {
        if !matches!(command.args, Args::Needs(..)) {
            continue;
        }
        forms += 1;
        let name = command.name;
        let mut app = asked(&format!("/{name}"));
        for _ in 0..form(&app).fields.len() {
            match form(&app).at {
                Line::Field(_) => type_text(&mut app, "one"),
                Line::Choice(..) => {}
                Line::Send => panic!("/{name}: it sends too soon"),
            }
            press(&mut app, KeyCode::Enter);
        }
        assert_eq!(form(&app).at, Line::Send, "/{name}");
        let effects = send(&mut app);
        match &app.dialog {
            Some(Dialog::Warning(Warning { .. })) => assert!(effects.is_empty(), "/{name}"),
            Some(Dialog::Form(form)) => {
                assert_eq!(form.refused, None, "/{name}");
                assert!(matches!(form.stage, Stage::Sent(_)), "/{name}");
                assert_eq!(effects.len(), 1, "/{name}");
            }
            None => assert!(!effects.is_empty(), "/{name}: nothing came of it"),
        }
    }
    assert!(forms >= 5, "{forms}");
}

#[test]
fn a_refusal_keeps_the_form_and_what_you_picked() {
    let mut app = sent();
    assert!(press(&mut app, KeyCode::Enter).is_empty(), "it's sent once");
    press(&mut app, KeyCode::Up);
    let words = form(&app).words();
    let no = "run #8 has ended";
    let answered = answer(&app, Msg::Note(format!("forge: {no}")), Some(no));
    let notes = app.entries().len();
    app.update(answered);
    assert_eq!(app.entries().len(), notes, "said once, in the form");
    assert_eq!(form(&app).words(), words);
    let shown = screen(&app, 80, 24);
    assert!(shown.contains(no), "{shown}");
    assert_eq!(form(&app).at, Line::Send);
    let held = press(&mut app, KeyCode::Enter);
    assert!(held.is_empty(), "one held down doesn't send it again");
    // It can be sent again as it is, and closes once it's done.
    assert_eq!(send(&mut app).len(), 1);
    let stopped = Msg::Note("run #8 is stopped".into());
    app.update(answer(&app, stopped, None));
    assert_eq!(app.dialog, None);
    assert_eq!(last_note(&app), "run #8 is stopped");
}

#[test]
fn a_form_closed_before_the_answer_leaves_it_to_the_chat() {
    let mut app = sent();
    let no = answer(&app, Msg::Note("forge: ended".into()), Some("ended"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.dialog, None);
    app.update(no.clone());
    assert_eq!(last_note(&app), "forge: ended");
    // Another form that waits by then isn't the one it answers.
    app.update(Msg::Runs(vec![listed_run(9, "all", RunStatus::Running)]));
    enter(&mut app, "/cancel");
    press(&mut app, KeyCode::Enter);
    assert_eq!(send(&mut app).len(), 1);
    let waits = form(&app).clone();
    app.update(no);
    assert_eq!(form(&app), &waits);
}

/// What the command itself has against it is said in the form too, not
/// behind it.
#[test]
fn what_the_command_says_instead_of_running_is_said_in_the_form() {
    let mut app = picking();
    press(&mut app, KeyCode::Enter);
    app.board.awaiting = true;
    let notes = app.entries().len();
    assert!(send(&mut app).is_empty());
    let (part, said) = why(&app).expect("why");
    assert!(said.starts_with("the board waits"), "{said}");
    assert_eq!((app.entries().len(), part), (notes, None));
    assert_eq!(form(&app).words(), ["64", "feature"]);
}

/// Held down or pressed twice, the `⏎` that opened the form or picked a
/// choice doesn't go on to send it: you haven't read what it does.
#[test]
fn an_enter_held_down_sends_nothing() {
    for typed in ["/workflow #64", "/cancel", "/discard"] {
        let mut app = busy();
        app.show(Screen::Chat, Focus::Typing);
        app.composer = typed.into();
        for _ in 0..40 {
            assert!(press(&mut app, KeyCode::Enter).is_empty(), "{typed}");
        }
        assert_eq!(form(&app).at, Line::Send, "{typed}");
        assert_eq!(form(&app).stage, Stage::Asking, "{typed}");
        send(&mut app);
        assert!(
            !matches!(&app.dialog, Some(Dialog::Form(f)) if f.stage == Stage::Asking),
            "{typed}: once let go, it takes one"
        );
    }
}

#[test]
fn what_is_missing_is_asked_for_and_nothing_is_sent() {
    let mut app = writing();
    assert!(press(&mut app, KeyCode::Enter).is_empty());
    assert_eq!(form(&app).at, Line::Field(0), "the url can't be empty");
    assert_eq!(why(&app), Some((Some(0), "it can't stay empty")));
    type_text(&mut app, "https");
    assert_eq!(form(&app).refused, None);

    let mut app = picking();
    press(&mut app, KeyCode::Tab);
    assert!(send(&mut app).is_empty());
    assert_eq!(form(&app).at, Line::Choice(1, "feature".into()));
    assert_eq!(why(&app), Some((Some(1), "pick one")));
}

/// The last line says what it needs, then what it does, then that it's
/// being done, whatever you've filled in.
#[test]
fn the_last_line_says_what_enter_does() {
    let act = |app: &App| form(app).last().words().to_string();
    let needs = "set the workflow · needs card and workflow";
    assert_eq!(act(&asked("/workflow")), needs);
    assert_eq!(act(&picking()), "set the workflow · needs workflow");
    assert_eq!(act(&filled_in()), "stop run #8");
    assert_eq!(act(&sent()), "stopping run #8…");
    let cases = [
        ("/workflow #64", "set #64's workflow to feature"),
        ("/discard", "discard run #7 · asks first"),
    ];
    for (typed, says) in cases {
        let mut app = asked(typed);
        press(&mut app, KeyCode::Enter);
        assert_eq!(act(&app), says, "{typed}");
    }
    let mut app = asked("/connect");
    type_text(&mut app, "github");
    assert_eq!(act(&app), "connect github");
    let none = (commands::WORKFLOW.ready)(&["64", "none"]);
    assert_eq!(none, "set #64's workflow to the factory's");
}

/// In a field of more than one row, the arrows move by those before they
/// leave it; `tab` leaves at once.
#[test]
fn up_and_down_move_by_a_fields_rows_first() {
    let mut app = writing();
    let field = Line::Field(0);
    assert_eq!(form(&app).at, field);
    let width = view::form_width(&app);
    type_text(&mut app, &"orders ".repeat(width / 7 + 1));
    let cursor = |app: &App| match &form(app).fields[0].filled {
        Filled::Written(writing) => writing.around().0.len(),
        Filled::Picked(_) => panic!("a list"),
    };
    assert!(cursor(&app) > width, "on the second row");
    press(&mut app, KeyCode::Up);
    assert!(form(&app).at == field && cursor(&app) < width);
    press(&mut app, KeyCode::Down);
    assert!(form(&app).at == field && cursor(&app) > width);
    press(&mut app, KeyCode::Down);
    assert_eq!(form(&app).at, Line::Send, "from its last row");
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Up);
    assert!(form(&app).at == field && cursor(&app) < width);
    press(&mut app, KeyCode::Tab);
    assert_eq!(form(&app).at, Line::Send, "from its first");
}

/// What forged says, or what's missing, moves nothing else of the form.
#[test]
fn a_refusal_moves_no_row() {
    let row_of = |app: &App, words: &str| {
        let shown = screen(app, 80, 24);
        shown.lines().position(|row| row.contains(words))
    };
    for words in ["Stop a run", "(x)", "stop run #8"] {
        let before = row_of(&filled_in(), words);
        assert!(before.is_some(), "{words}");
        assert_eq!(row_of(&refused(), words), before, "{words}");
    }
    let (open, missing) = (asked("/workflow"), missing());
    for words in ["Set a card's workflow", "( ) #64", "needs"] {
        let before = row_of(&open, words);
        assert!(before.is_some(), "{words}");
        assert_eq!(row_of(&missing, words), before, "{words}");
    }
}

/// Of the two keys a narrow footer has no room for, how to get out stays.
#[test]
fn a_narrow_footer_keeps_esc_and_drops_tab() {
    let app = filled_in();
    assert_eq!(form(&app).at, Line::Send);
    let footer = |width, height| {
        let shown = screen(&app, width, height);
        shown.lines().last().unwrap_or_default().to_string()
    };
    let (narrow, wide) = (footer(60, 20), footer(108, 40));
    assert!(narrow.contains("esc close"), "{narrow}");
    assert!(!narrow.contains("tab top"), "{narrow}");
    assert!(wide.contains("tab top   esc close"), "{wide}");
}

/// `tab` on the last line goes back to the first part: after a run that
/// has ended, that's one key away.
#[test]
fn tab_goes_round_and_back() {
    let mut app = refused();
    let first = Line::Choice(0, "8".into());
    press(&mut app, KeyCode::Tab);
    assert_eq!(form(&app).at, first);
    press(&mut app, KeyCode::BackTab);
    assert_eq!(form(&app).at, first);
    press(&mut app, KeyCode::Tab);
    assert_eq!(form(&app).at, Line::Send);
}

/// What you typed that the form has no place for isn't dropped in silence.
#[test]
fn words_that_are_left_out_are_said() {
    let cases = [
        ("/install https://x.example/a --at", Line::Field(0), "--at"),
        ("/cancel soon", Line::Choice(0, "8".into()), "soon"),
    ];
    for (typed, at, left) in cases {
        let app = asked(typed);
        let (part, said) = why(&app).expect("why");
        let starts = format!("left out: {left} · usage: /");
        assert!(said.starts_with(&starts), "{typed}: {said}");
        assert_eq!((part, &form(&app).at), (None, &at), "{typed}");
    }
}

/// Only `⏎` on the last line sends: a paste with line breaks doesn't, nor
/// does a click, nor `⏎` held with another key.
#[test]
fn nothing_but_enter_on_the_last_line_sends() {
    let mut app = writing();
    assert!(app.paste("rele\nases\n").is_empty());
    assert_eq!(form(&app).words(), ["rele ases"]);
    let mut app = picking();
    let before = form(&app).clone();
    assert!(app.paste("y\n").is_empty(), "no field to go in");
    assert_eq!(form(&app), &before);

    let at = |app: &mut App, line: &Line| {
        app.panes.width = 108;
        app.panes.height = 40;
        screen(app, 108, 40);
        let target = Some(Target::Form(line.clone()));
        let mut cells = (0..40).flat_map(|y| (0..108).map(move |x| Position::new(x, y)));
        cells.find(|at| app.spots.at(*at) == target).expect("drawn")
    };
    let mut app = filled_in();
    let send = at(&mut app, &Line::Send);
    assert!(click(&mut app, send).is_empty());
    assert_eq!(form(&app).stage, Stage::Asking);
    for held in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
        assert!(app.key(KeyEvent::new(KeyCode::Enter, held)).is_empty());
        assert_eq!(form(&app).stage, Stage::Asking);
    }
    // A click on a choice picks it.
    let mut app = picking();
    let other = at(&mut app, &Line::Choice(0, "65".into()));
    assert!(click(&mut app, other).is_empty());
    assert_eq!(form(&app).words(), ["65"]);
}

/// A choice that goes from the list while you look moves nothing under
/// your keys, and one you had picked isn't sent.
#[test]
fn a_choice_that_is_gone_is_not_sent() {
    let mut app = filled_in();
    assert_eq!(form(&app).words(), ["8"]);
    app.update(Msg::Runs(vec![
        listed_run(9, "all", RunStatus::Running),
        listed_run(8, "all", RunStatus::Completed),
    ]));
    assert!(press(&mut app, KeyCode::Enter).is_empty());
    assert_eq!(form(&app).stage, Stage::Asking);
    let gone = "what you picked is gone; pick again";
    assert_eq!(why(&app), Some((Some(0), gone)));
    assert!(
        form(&app).words().is_empty(),
        "nor does it stand in the way"
    );
}

/// No form opens that nothing could come of: the chat says why.
#[test]
fn with_nothing_to_pick_the_command_says_so() {
    let mut app = with_bots();
    let said = |app: &mut App, typed: &str| {
        assert!(enter(app, typed).is_empty(), "{typed}");
        assert_eq!(app.dialog, None, "{typed}");
        last_note(app).to_string()
    };
    assert_eq!(said(&mut app, "/cancel"), "no run is going");
    assert_eq!(said(&mut app, "/discard"), "no run is interrupted");
    let loading = "the board is still loading; try again in a moment";
    assert_eq!(said(&mut app, "/workflow"), loading);
    app.update(Msg::Board(BoardMsg::Loaded(forge_proto::BoardInfo {
        cards: Vec::new(),
        ..board()
    })));
    let none = "there's no card to pick; ask a bot for one";
    assert_eq!(said(&mut app, "/workflow"), none);
}

#[test]
fn discarding_a_run_from_its_form_still_asks_first() {
    let mut app = asked("/discard");
    press(&mut app, KeyCode::Enter);
    assert!(send(&mut app).is_empty());
    assert_eq!(app.key_mode(), KeyMode::Warning);
    assert_eq!(
        press(&mut app, KeyCode::Char('y')),
        [Effect::Request(Request::Discard(7))]
    );
}
