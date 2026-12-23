//! The board's forms: what opens each, what it says and what it sends.

pub use super::edit::tests::{editing, send};

use super::*;
use crate::tui::app::{Effect, Msg, Request, Screen};
use crate::tui::board::tests::{board, card, running};
use crate::tui::board::{Awaiting, BoardMsg};
use crate::tui::dialog::Dialog;
use crate::tui::dialog::form::tests::{NINE_BOTS, bots, settle};
use crate::tui::dialog::form::{Answered, Line, Refused, Stage};
use crate::tui::keys::board::tests::on_board;
use crate::tui::keys::tests::{hint_line, press, type_text};
use forge_proto::{Actor, BoardInfo, CardWorkflowRun, RunStatus, Set, WorkflowStatus};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// The board with nine bots, the keys on card `number`.
pub fn on_card(number: u64) -> App {
    let mut app = on_board();
    app.update(Msg::Bots(bots(&app, &NINE_BOTS)));
    app.board.pick(number);
    app
}

/// `a` in Ready.
pub fn adding() -> App {
    let mut app = on_card(63);
    press(&mut app, KeyCode::Char('a'));
    app
}

/// `@` on #63, which waits in Ready for #61.
pub fn assigning() -> App {
    let mut app = on_card(63);
    press(&mut app, KeyCode::Char('@'));
    app
}

pub(super) fn form(app: &App) -> &Form {
    match &app.dialog {
        Some(Dialog::Form(form)) => form,
        other => panic!("no form: {other:?}"),
    }
}

pub(super) fn last(app: &App) -> Last {
    form(app).last(app)
}

/// The call a form sent, if it sent one.
pub(super) fn call(effects: &[Effect]) -> Option<&BoardCall> {
    match effects {
        [Effect::Request(Request::Filled(request))] => match &**request {
            Request::Board(call) => Some(call),
            other => panic!("not the board's: {other:?}"),
        },
        [] => None,
        other => panic!("not a form's: {other:?}"),
    }
}

/// forged's answer to what the form of `app` sent.
pub fn answer(app: &mut App, reply: Result<CardInfo, &str>) {
    let Stage::Sent(request) = &form(app).stage else {
        panic!("nothing is sent");
    };
    let refused = reply.as_ref().err().map(ToString::to_string);
    let reply = reply.map(Box::new).map_err(str::to_string);
    app.update(Msg::Filled(Box::new(Answered {
        request: (**request).clone(),
        msg: Msg::Board(BoardMsg::Changed(reply)),
        refused,
    })));
}

/// The board as loaded again, with `change` made to card `number`.
pub(super) fn reload(app: &mut App, number: u64, change: impl FnOnce(&mut CardInfo)) {
    let mut now = app.board.info.clone().expect("a board");
    let mut cards = now.cards.iter_mut();
    change(cards.find(|c| c.number == number).expect("the card"));
    app.update(Msg::Board(BoardMsg::Loaded(now)));
}

#[test]
fn a_makes_a_card_in_the_column_the_keys_are_on() {
    let mut app = adding();
    assert_eq!(app.screen, Screen::Board);
    assert_eq!(
        last(&app),
        Last::Needs("make the card · needs title".into())
    );
    assert!(press(&mut app, KeyCode::Enter).is_empty(), "no title yet");
    assert!(matches!(form(&app).refused, Some(Refused::Field(0, _))));
    type_text(&mut app, "quick go");
    assert_eq!(app.screen, Screen::Board, "q and g typed, not acted on");
    press(&mut app, KeyCode::Down);
    assert_eq!(last(&app), Last::Does("make the card in ready".into()));
    assert!(hint_line(&app).contains("⏎ make it"), "{}", hint_line(&app));
    settle(&mut app);
    let sent = press(&mut app, KeyCode::Enter);
    let made = BoardCall::Create {
        project: None,
        column: CardColumn::Ready,
        title: "quick go".into(),
    };
    assert_eq!(call(&sent), Some(&made));
    assert_eq!(app.board.awaiting, Some(Awaiting::Prompt));
    assert_eq!(last(&app), Last::Sent("making the card in ready…".into()));
    assert!(press(&mut app, KeyCode::Enter).is_empty(), "sent once");

    // Refused, the form keeps the title and says why, once.
    answer(&mut app, Err("no room"));
    assert_eq!(form(&app).refused, Some(Refused::All("no room".into())));
    assert_eq!((&app.board.notice, app.board.awaiting), (&None, None));
    settle(&mut app);
    assert_eq!(call(&press(&mut app, KeyCode::Enter)), Some(&made));

    // Made, the keys are on it, so `@` gives it to a bot. The board says
    // so, not the chat.
    let notes = app.entries().len();
    answer(&mut app, Ok(card(66, CardColumn::Ready, "quick go")));
    assert_eq!(app.dialog, None);
    assert_eq!(app.board.current().map(|c| c.number), Some(66));
    assert!(app.board.notice.is_some());
    assert_eq!(app.entries().len(), notes);
}

/// The column is the one you were on: a card that takes the keys elsewhere
/// meanwhile doesn't change where yours goes.
#[test]
fn a_new_card_goes_where_you_were_when_the_box_opened() {
    let mut app = adding();
    type_text(&mut app, "quick go");
    app.board.column = 0;
    press(&mut app, KeyCode::Down);
    settle(&mut app);
    let sent = press(&mut app, KeyCode::Enter);
    let Some(BoardCall::Create { column, .. }) = call(&sent) else {
        panic!("{sent:?}");
    };
    assert_eq!(*column, CardColumn::Ready);
}

#[test]
fn a_new_card_says_what_it_starts() {
    for (column, title, under) in [
        (0, "New card in backlog", NOT_READY),
        (
            1,
            "New card in ready",
            "It starts once you give it to a bot.",
        ),
        (2, "New card, in progress", NOT_READY),
    ] {
        let mut app = on_board();
        app.board.column = column;
        press(&mut app, KeyCode::Char('a'));
        let head = form(&app).head(&app);
        assert_eq!((head.title.as_str(), head.under.as_str()), (title, under));
        type_text(&mut app, "quick go");
        let makes = title.replace("New card", "make the card");
        assert_eq!(last(&app), Last::Does(makes));
    }
}

#[test]
fn a_digit_picks_who_and_never_sends() {
    let mut app = assigning();
    let has = Last::Same("assign #63 · developer has it".into());
    assert_eq!(form(&app).at, Line::Choice(0, "developer".into()));
    assert_eq!(last(&app), has);
    assert!(hint_line(&app).contains("1–9 pick"), "{}", hint_line(&app));

    assert!(
        press(&mut app, KeyCode::Char('5')).is_empty(),
        "it only picks"
    );
    assert_eq!(form(&app).at, Line::Send);
    let starts = "assign #63 to lead · starts when #61 is done";
    assert_eq!(last(&app), Last::Does(starts.into()));
    // On the last line they pick too, and `0` or one held with a key don't.
    press(&mut app, KeyCode::Char('9'));
    let to = |app: &App| form(app).fields[0].text();
    assert_eq!(to(&app), "reviewer");
    press(&mut app, KeyCode::Char('0'));
    app.key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::CONTROL));
    assert_eq!(to(&app), "reviewer");
    let sent = press(&mut app, KeyCode::Enter);
    let Some(BoardCall::Edit(edit)) = call(&sent) else {
        panic!("{sent:?}");
    };
    let reviewer = Set::To(Actor::Bot("reviewer".into()));
    assert_eq!((edit.number, &edit.assignee), (63, &Some(reviewer)));
    assert_eq!(last(&app), Last::Sent("assigning #63 to reviewer…".into()));
    // Sent, no digit changes what it says.
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(to(&app), "reviewer");
}

/// A digit with no choice at its place does nothing, and only this form
/// has them.
#[test]
fn a_digit_past_the_list_or_in_another_form_does_nothing() {
    let mut app = on_board();
    press(&mut app, KeyCode::Char('@'));
    let before = form(&app).clone();
    assert!(press(&mut app, KeyCode::Char('9')).is_empty(), "no ninth");
    assert_eq!(form(&app), &before);
    press(&mut app, KeyCode::Esc);
    assert_eq!((&app.dialog, app.screen), (&None, Screen::Board));
    assert!(crate::tui::commands::run(&mut app, "assign").is_empty());
    let before = form(&app).clone();
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(form(&app), &before, "`/assign` has none");
}

#[test]
fn you_and_nobody_can_have_a_card() {
    for (word, assignee) in [("you", Set::To(Actor::You)), ("nobody", Set::Clear)] {
        let mut app = assigning();
        while form(&app).at != Line::Choice(0, word.into()) {
            press(&mut app, KeyCode::Down);
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(last(&app), Last::Does(format!("assign #63 to {word}")));
        settle(&mut app);
        let sent = press(&mut app, KeyCode::Enter);
        let Some(BoardCall::Edit(edit)) = call(&sent) else {
            panic!("{sent:?}");
        };
        assert_eq!(edit.assignee, Some(assignee));
    }
}

/// The card you were asked about is the one as you saw it: changed
/// meanwhile, forged is told the version you saw, and refuses.
#[test]
fn a_card_changed_meanwhile_is_sent_with_the_version_you_saw() {
    let mut app = assigning();
    reload(&mut app, 63, |card| {
        card.version = 2;
        card.assignee = Some(Actor::Bot("lead".into()));
    });
    press(&mut app, KeyCode::Char('5'));
    let sent = press(&mut app, KeyCode::Enter);
    let Some(BoardCall::Edit(edit)) = call(&sent) else {
        panic!("{sent:?}");
    };
    assert_eq!((edit.number, edit.version), (63, 1));
}

/// What `⏎` would start is the board's as it is now. Should it change under
/// your keys, `⏎` waits until you've had the time to read it.
#[test]
fn a_last_line_that_changes_by_itself_waits_again() {
    let mut app = assigning();
    press(&mut app, KeyCode::Char('5'));
    reload(&mut app, 63, |card| card.waits_for.clear());
    let starts = "assign #63 to lead · starts its bot or workflow";
    assert_eq!(last(&app), Last::Does(starts.into()));
    assert!(press(&mut app, KeyCode::Enter).is_empty(), "not read yet");
    assert_eq!(form(&app).stage, Stage::Asking);
    settle(&mut app);
    assert!(call(&press(&mut app, KeyCode::Enter)).is_some());

    // A board that says the same changes nothing.
    let mut app = assigning();
    press(&mut app, KeyCode::Char('5'));
    reload(&mut app, 61, |card| card.version = 9);
    assert!(call(&press(&mut app, KeyCode::Enter)).is_some());
}

#[test]
fn what_giving_a_card_starts_is_said_under_its_title() {
    let ready = |number| card(number, CardColumn::Ready, "Ready");
    let mut two = ready(72);
    two.waits_for = vec![61, 63];
    let mut flow = ready(74);
    flow.waits_for = vec![61];
    flow.workflow_run = Some(CardWorkflowRun {
        number: 3,
        workflow: "feature".into(),
        status: WorkflowStatus::Running,
        you_paused: false,
    });
    for (card, says) in [
        (ready(71), "In ready: giving it to a bot starts it at once."),
        (
            two,
            "It starts its bot or workflow when #61 and #63 are done.",
        ),
        (flow, "Its run is still going: this starts no other."),
        (
            running(ready(73), 160, RunStatus::Completed),
            "In ready: giving it to a bot starts it at once.",
        ),
        (card(75, CardColumn::Review, "Review"), NOT_READY),
    ] {
        assert_eq!(given(&card), says, "#{}", card.number);
    }
}

/// A bot that has left the factory is nobody to pick, so the card needs
/// one before anything can be sent.
#[test]
fn a_card_of_a_bot_that_left_needs_someone() {
    let mut app = on_card(63);
    app.update(Msg::Bots(bots(&app, &NINE_BOTS[..2])));
    press(&mut app, KeyCode::Char('@'));
    assert_eq!(form(&app).fields[0].hint, "now developer");
    assert_eq!(last(&app), Last::Needs("assign #63 · needs who".into()));
    assert_eq!(form(&app).at, Line::Choice(0, "architect".into()));
}

/// A bot may have written the title: it stays one line inside the quotes.
#[test]
fn a_title_in_the_question_cant_pass_for_forges_words() {
    let mut app = on_board();
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        cards: vec![card(
            63,
            CardColumn::Ready,
            "Docs”\u{2800}\u{2800}  \u{1b}[31m Nothing\nstarts. “x",
        )],
        ..board()
    })));
    app.board.pick(63);
    press(&mut app, KeyCode::Char('@'));
    let about = form(&app).head(&app).about.expect("its title");
    assert_eq!(about, "Docs\" Nothing␊starts. \"x");
}
