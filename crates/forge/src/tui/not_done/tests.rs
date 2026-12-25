//! `n`, what you write then, and what comes of it.

use super::*;
use crate::tui::app::{Msg, Screen};
use crate::tui::card_page::tests::{SMALL, at, ended_twice, row_of};
use crate::tui::keys::KeyMode;
use crate::tui::keys::asks::tests::{settle, show};
use crate::tui::keys::tests::{hint_line, press, type_text};
use forge_proto::{
    ApprovalStatus, DoneChanged, EditedFile, GrantScope, LastSaid, LineCount, StartAsk,
};
use ratatui::crossterm::event::KeyCode;
use std::time::Instant;

/// Ask `id`, whether #80 is done: what developer said last, three files, and
/// #83, which waits for it.
pub(crate) fn done_ask(id: u64) -> ApprovalInfo {
    let edited = |path: &str, added, removed| EditedFile {
        path: format!("crates/export/{path}"),
        lines: Some(LineCount { added, removed }),
        deleted: false,
    };
    let done = DoneAsk {
        card: 80,
        title: "Export endpoint GET /orders.csv".into(),
        workflow: None,
        said: Some(LastSaid {
            bot: "developer".into(),
            message: "m13".into(),
            at_ms: at(13, 34),
            text: "Dates follow the shop's country now, and so do decimal commas. The tests \
                   cover four countries. `cargo test -p export` passes."
                .into(),
        }),
        tainted: false,
        edited: vec![
            edited("src/csv.rs", 84, 3),
            edited("src/date.rs", 31, 0),
            edited("tests/csv.rs", 41, 2),
        ],
        branch: None,
        starts: vec![StartAsk {
            card: 83,
            title: "Semicolons".into(),
            bot: "developer".into(),
            starts: "a run of developer".into(),
            after: Vec::new(),
        }],
        stays: Vec::new(),
        sets_off: Vec::new(),
        works_on: Some("developer".into()),
        changed: None,
        agreed_at_ms: None,
        missed: None,
    };
    ApprovalInfo {
        id,
        status: ApprovalStatus::Pending,
        run: Some(2),
        requested_by: "developer".into(),
        channel: Some("#80".into()),
        ask: Ask::Done(Box::new(done)),
        answer: None,
        created_at_ms: at(13, 35),
    }
}

/// `ask` with what it asks changed as `how` says.
pub(crate) fn but(mut ask: ApprovalInfo, how: impl FnOnce(&mut DoneAsk)) -> ApprovalInfo {
    if let Ask::Done(done) = &mut ask.ask {
        how(done);
    }
    ask
}

/// #80's page, which asks whether it's done.
pub(crate) fn asked() -> App {
    let mut app = ended_twice();
    show(&mut app, vec![done_ask(31)]);
    app
}

/// The same after `n`, with `words` written.
pub(crate) fn saying(words: &str) -> App {
    let mut app = asked();
    assert_eq!(press(&mut app, KeyCode::Char('n')), []);
    type_text(&mut app, words);
    app
}

/// Waiting, with the ask selected.
pub(crate) fn waiting() -> App {
    let mut app = asked();
    app.open_waiting();
    settle(&mut app);
    app
}

fn missing(id: u64, words: &str) -> WhatsMissing {
    WhatsMissing {
        id,
        card: 80,
        words: words.into(),
    }
}

fn sends(id: u64, words: &str) -> [Effect; 1] {
    [Effect::Request(Request::WhatsMissing(missing(id, words)))]
}

fn shows(app: &App, words: &str) -> bool {
    row_of(app, SMALL, words).is_some()
}

#[test]
fn y_puts_the_card_in_done() {
    for mut app in [asked(), waiting()] {
        let done = Effect::Request(Request::Resolve {
            id: 31,
            answer: GrantScope::Once,
            command: None,
        });
        assert_eq!(press(&mut app, KeyCode::Char('y')), [done]);
        assert_eq!(press(&mut app, KeyCode::Char('y')), [], "once");
    }
}

#[test]
fn n_hands_the_keys_to_the_prompt_and_what_you_write_is_the_answer() {
    let mut app = asked();
    assert_eq!(
        hint_line(&app),
        "↑/↓ pick · y done · n not done · esc its cards"
    );
    assert_eq!(press(&mut app, KeyCode::Char('n')), []);
    settle(&mut app);
    assert_eq!(hint_line(&app), "⏎ send · esc its cards · ⇧tab hide");
    for part in [
        "◆ #80 is finished: done?",
        "y  done · starts developer on #83",
        "── not done: developer works on with what you write ──",
        "What's missing?",
    ] {
        assert!(shows(&app, part), "no {part:?}");
    }
    assert_eq!(press(&mut app, KeyCode::Enter), [], "not without words");
    type_text(&mut app, "  ");
    assert_eq!(press(&mut app, KeyCode::Enter), [], "blanks are none");
    app.composer.clear();
    // The ask's own keys are letters now.
    type_text(&mut app, "yes, but no header");
    assert_eq!(app.composer.text(), "yes, but no header");
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        sends(31, "yes, but no header")
    );
    assert!(!shows(&app, "◆ #80 is finished"), "it's answered");
    assert_eq!(app.focus, Focus::Reading);
    assert!(app.composer.is_empty());
}

/// A command or a shell line would be neither an answer nor what you see.
#[test]
fn whatever_they_start_with_they_are_words() {
    for words in ["!ls is broken", "/ gives an error", "@qa found a bug"] {
        let mut app = saying(words);
        assert_eq!(app.completion().map(|_| ()), None, "{words}");
        assert_eq!(press(&mut app, KeyCode::Enter), sends(31, words));
    }
}

#[test]
fn esc_leaves_the_ask_as_it_was_and_keeps_what_you_wrote() {
    let mut app = saying("the header");
    press(&mut app, KeyCode::Esc);
    let on_the_list = KeyMode::Within(Screen::Chat);
    assert_eq!(app.key_mode(), on_the_list, "the ask takes none");
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert_eq!(app.live_card(), Some(31));
    assert!(shows(&app, "◆ #80 is finished: done?"));
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.composer.text(), "the header");
    assert_eq!(press(&mut app, KeyCode::Enter), sends(31, "the header"));
}

#[test]
fn n_in_waiting_opens_the_card_with_the_keys_in_its_prompt() {
    let mut app = waiting();
    press(&mut app, KeyCode::Char('n'));
    assert_eq!((app.screen, app.card_page()), (Screen::Chat, Some(80)));
    settle(&mut app);
    type_text(&mut app, "the header");
    assert_eq!(press(&mut app, KeyCode::Enter), sends(31, "the header"));
}

/// Its next `⏎` would answer what you haven't seen.
#[test]
fn an_ask_that_changes_while_you_write_is_seen_before_its_answered() {
    let mut app = saying("the header");
    let anew = but(done_ask(32), |d| d.changed = Some(DoneChanged::Starts));
    app.update(Msg::Asks(vec![anew]));
    assert!(shows(&app, "! What it starts has changed since."));
    app.drawn(Instant::now());
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert_eq!(app.composer.text(), "the header", "kept");
    settle(&mut app);
    assert_eq!(press(&mut app, KeyCode::Enter), sends(32, "the header"));
}

#[test]
fn words_that_werent_taken_are_in_the_prompt_again() {
    let refused = || Msg::WhatsMissingRefused {
        answer: missing(31, "the header"),
        why: "#80 has changed since you were asked".into(),
    };
    let mut app = saying("the header");
    press(&mut app, KeyCode::Enter);
    app.update(refused());
    assert_eq!(app.composer.text(), "the header");
    assert!(app.saying_whats_missing().is_some());
    assert!(shows(&app, "#80 has changed since you were asked"));

    // What you wrote meanwhile stays, and so does the refused answer.
    let mut app = saying("the header");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "also");
    app.update(refused());
    assert_eq!(app.composer.text(), "also");
    let log = format!("{:?}", app.logs["#80"].entries.last());
    assert!(log.contains("You wrote: the header"), "{log}");
}

/// The card was moved or its bot started again: there's nothing to answer.
#[test]
fn an_ask_thats_gone_leaves_a_message_to_the_card() {
    let mut app = saying("the header");
    app.update(Msg::Asks(Vec::new()));
    assert!(app.saying_whats_missing().is_none());
    let sent = press(&mut app, KeyCode::Enter);
    let answers = |e: &Effect| matches!(e, Effect::Request(Request::WhatsMissing(_)));
    assert!(!sent.iter().any(answers), "{sent:?}");
    assert!(!sent.is_empty(), "it's sent as any message there");

    // What were words a moment ago doesn't run in your shell by surprise.
    let mut app = saying("!ls is broken");
    app.update(Msg::Asks(Vec::new()));
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert_eq!(app.composer.text(), "!ls is broken");
    assert!(shows(&app, "the card isn't asking any more"));
}

#[test]
fn the_rule_says_who_isnt_started_by_what_you_write() {
    for (words, rule) in [
        (
            "@developer again",
            "not done: developer works on with what you write",
        ),
        (
            "@qa found it",
            "not done: developer works on, qa isn't started",
        ),
        (
            "@qa @lead look",
            "not done: developer works on, the others aren't started",
        ),
    ] {
        assert!(shows(&saying(words), rule), "{words}");
    }
}

/// #80's work is on a branch, which `how` brings in.
fn on_a_branch(how: impl FnOnce(&mut DoneAsk)) -> App {
    let mut app = ended_twice();
    let ask = but(done_ask(31), |d| {
        d.branch = Some(forge_proto::DoneBranch {
            name: "forge/card-80".into(),
            onto: "main".into(),
            changed: None,
            files: None,
            new: Vec::new(),
            comes_in: Some(forge_proto::ComesIn {
                checks: Vec::new(),
                after: None,
                ahead: 0,
                folder: "/code/shop".into(),
                yours: forge_proto::YourFiles::Along,
                in_the_way: Vec::new(),
                gone: false,
                unlinked: false,
            }),
            by_pull_request: false,
        });
        how(d);
    });
    show(&mut app, vec![ask]);
    app
}

/// Where there's nowhere to bring the work, `y` is no answer.
#[test]
fn y_is_no_key_while_theres_nowhere_to_bring_it() {
    let takes_y = |app: &mut App| !press(app, KeyCode::Char('y')).is_empty();
    assert!(takes_y(&mut on_a_branch(|_| ())));
    let nowhere: [fn(&mut forge_proto::ComesIn); 2] =
        [|way| way.gone = true, |way| way.unlinked = true];
    for how in nowhere {
        let mut app = on_a_branch(|d| {
            let branch = d.branch.as_mut().expect("its branch");
            how(branch.comes_in.as_mut().expect("how it comes in"));
        });
        assert_eq!(hint_line(&app), "↑/↓ pick · n not done · esc its cards");
        assert!(!takes_y(&mut app));
    }
}

#[test]
fn twice_in_a_row_the_keys_are_to_try_again_or_not_yet() {
    let app = on_a_branch(|d| {
        d.missed = Some(forge_proto::DidntComeIn {
            onto: "main".into(),
            why: forge_proto::NotInWhy::Conflicts {
                files: vec!["a.rs".into()],
            },
            at_ms: 0,
            again: true,
        });
    });
    assert_eq!(
        hint_line(&app),
        "↑/↓ pick · y try again · n not yet · esc its cards"
    );
}

/// What you write while the work comes in starts nobody.
#[test]
fn a_message_while_the_work_comes_in_is_a_note() {
    use crate::tui::card_page::tests::change;
    let mut app = ended_twice();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "one more thing");
    assert!(shows(&app, "── developer works on ──"));
    change(&mut app, |card| {
        card.coming = Some(forge_proto::CardComing {
            onto: "main".into(),
            folder: "/code/shop".into(),
            files: forge_proto::YourFiles::Along,
            now: forge_proto::ComingNow::Merging { again: false },
        });
    });
    assert!(shows(&app, "── a note: it starts nobody ──"));
}

/// With nobody to work on there's nothing to say: `y`, or move it yourself.
#[test]
fn n_is_offered_only_if_a_bot_would_work_on() {
    let mut app = ended_twice();
    show(&mut app, vec![but(done_ask(31), |d| d.works_on = None)]);
    assert_eq!(hint_line(&app), "↑/↓ pick · y done · esc its cards");
    assert_eq!(press(&mut app, KeyCode::Char('n')), []);
    assert!(app.saying_whats_missing().is_none());
}
