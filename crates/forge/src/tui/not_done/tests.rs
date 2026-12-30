//! Which answers it takes, and the same ask for other tests. What you write
//! after `n` is tested in `saying_no`.

use super::*;
use crate::tui::app::{App, Effect, Request};
use crate::tui::card_page::tests::{SMALL, at, ended_twice, row_of};
use crate::tui::keys::asks::tests::{settle, show};
use crate::tui::keys::tests::{hint_line, press, type_text};
use forge_proto::{ApprovalStatus, EditedFile, GrantScope, LastSaid, LineCount, StartAsk};
use ratatui::crossterm::event::KeyCode;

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
        said: None,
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
        let keys = "↑/↓ pick · n not yet · tab write · esc back";
        assert_eq!(hint_line(&app), keys);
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
            to_do: None,
        });
    });
    assert_eq!(
        hint_line(&app),
        "↑/↓ pick · y try again · n not yet · tab write · esc back"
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
    let keys = "↑/↓ pick · y done · tab write · esc back";
    assert_eq!(hint_line(&app), keys);
    assert_eq!(press(&mut app, KeyCode::Char('n')), []);
    assert_eq!(app.no_to(), None);
}
