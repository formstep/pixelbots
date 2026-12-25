//! `#80 is finished: done?` on its card, after `n` and in Waiting
//! (docs/design/project-screens.md, part 6), the rows of the sketch among
//! them.

use super::{assert_holds, pane, rows};
use crate::tui::app::{App, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::card_page::tests::{BIG, SMALL, ended_twice, resize};
use crate::tui::keys::asks::tests::{mention_ask, settle, show};
use crate::tui::not_done::tests::{asked, but, done_ask, saying, waiting};
use crate::tui::theme::Theme;
use crate::tui::view::tests::buffer;
use forge_proto::{
    BranchFile, CardCopy, CardWorks, ComesIn, DoneAsk, DoneBranch, DoneChanged, EditedFile,
    FilesChanged, LineCount, StaysAsk, YourFiles,
};

type State = (&'static str, fn() -> App);

const STATES: &[State] = &[
    ("On its card", asked),
    ("After n", || saying("")),
    ("After n, naming another bot", || {
        saying("@qa found that the header is missing")
    }),
    ("In Waiting", waiting),
    ("In Waiting, with others", || {
        let mut app = asked();
        show(&mut app, vec![done_ask(31), mention_ask(32)]);
        app.open_waiting();
        settle(&mut app);
        app
    }),
    ("In Waiting, a long message", || {
        in_waiting(|d| {
            let said = d.said.as_mut().expect("what it said");
            said.text = "One more thing it did, and why.\n\n".repeat(30);
        })
    }),
    ("Much to say, on its card", || on_its_card(much)),
    ("Much to say, in Waiting", || in_waiting(much)),
    ("Much to say, from a copy, in Waiting", || {
        in_waiting(much_in_a_copy)
    }),
    ("From a copy, on its card", || {
        copied(on_its_card(in_a_copy))
    }),
    ("From a copy, in Waiting", || in_waiting(in_a_copy)),
    ("Nothing edited, nothing starts", || {
        on_its_card(|d| (d.edited, d.starts) = (Vec::new(), Vec::new()))
    }),
];

pub(super) fn on_its_card(how: fn(&mut DoneAsk)) -> App {
    let mut app = ended_twice();
    show(&mut app, vec![but(done_ask(31), how)]);
    app
}

pub(super) fn in_waiting(how: fn(&mut DoneAsk)) -> App {
    let mut app = on_its_card(how);
    app.open_waiting();
    settle(&mut app);
    app
}

const BRANCH: &str = "forge/card-80";
const CHANGED: FilesChanged = FilesChanged {
    files: 3,
    added: 156,
    removed: 5,
};

/// Worked on in a copy of its own, whose branch a yes brings in.
pub(super) fn in_a_copy(d: &mut DoneAsk) {
    let files = d.edited.iter().map(|file| BranchFile {
        file: file.clone(),
        both: false,
    });
    d.branch = Some(DoneBranch {
        name: BRANCH.into(),
        onto: "main".into(),
        changed: Some(CHANGED),
        files: Some(files.collect()),
        new: Vec::new(),
        comes_in: Some(ComesIn {
            checks: vec!["cargo test".into()],
            after: None,
            ahead: 0,
            folder: "~/git/shop".into(),
            yours: YourFiles::Along,
            in_the_way: Vec::new(),
            gone: false,
            unlinked: false,
        }),
        by_pull_request: false,
    });
}

/// #80's page, which says it was worked on in a copy.
pub(super) fn copied(mut app: App) -> App {
    let mut detail = app.board.detail.clone().expect("the card's details");
    detail.works = Some(CardWorks::Copy(CardCopy {
        branch: BRANCH.into(),
        onto: "main".into(),
        folder: Some("/data/worktrees/card-80".into()),
        changed: Some(CHANGED),
        left_out: 0,
        left_out_names: Vec::new(),
        not_committed: None,
        brings: Vec::new(),
        is_in: false,
        merged: None,
        by_pull_request: false,
    }));
    app.update(Msg::Board(BoardMsg::Opened(Box::new(detail))));
    app
}

/// [`much`], all of it on the branch of its copy.
fn much_in_a_copy(d: &mut DoneAsk) {
    much(d);
    in_a_copy(d);
}

/// Asked again, of a run that read from outside, with nine files and a card
/// that stays.
fn much(d: &mut DoneAsk) {
    d.changed = Some(DoneChanged::Starts);
    d.tainted = true;
    let more = (1..=6).map(|n| EditedFile {
        path: format!("crates/export/tests/country_{n}.rs"),
        lines: Some(LineCount {
            added: 0,
            removed: 12,
        }),
        deleted: true,
    });
    d.edited.extend(more);
    d.stays = vec![StaysAsk {
        card: 84,
        why: "it has no bot".into(),
    }];
}

#[test]
fn a_finished_card_as_drawn() {
    for (name, state) in STATES {
        for size in [SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
                // Without color its box has an edge, as every ask's.
                if size == SMALL && colors == "color" {
                    let of_this = SKETCHES.iter().filter(|(state, _)| state == name);
                    for (_, sketch) in of_this {
                        assert_holds(&shown, sketch, name);
                    }
                }
            }
        }
    }
}

/// "Much to say, in Waiting" where the bot's message has little room or
/// none: the rows from the list to the page's end, at each height.
#[test]
fn a_finished_card_with_no_room_for_its_message_as_drawn() {
    let accent = Theme::color().accent.fg;
    for (name, height, sketch) in NO_ROOM {
        for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let mut app = in_waiting(much);
            resize(&mut app, (80, *height));
            let shown = rows(&buffer(&app, &t, 80, *height));
            println!("\n== {name}, 80×{height}, {colors}\n");
            println!("{}", shown.join("\n"));
            // Without color its box has an edge, as every ask's.
            if colors == "color" {
                assert_holds(&pane(&app, &t, (80, *height)), sketch, name);
            }
        }
    }
    // From a copy its branch stays, and files are cut.
    let app = in_waiting(much_in_a_copy);
    let shown = pane(&app, &Theme::color(), SMALL);
    assert_holds(&shown, MUCH_IN_A_COPY, "much to say, from a copy");
    let mut app = in_waiting(much);
    resize(&mut app, SMALL);
    let drawn = buffer(&app, &Theme::color(), SMALL.0, SMALL.1);
    let sign = drawn.content().iter().find(|cell| cell.symbol() == "⋯");
    assert_eq!(sign.map(|cell| cell.fg), accent, "the line's color");
}

const MUCH_IN_A_COPY: &str = "\
│     ⋯ its message: o opens card #80
│     ◆ #80 is finished: done?
│     ! What it starts has changed since. This is
│     how it is now.
│     ! developer had read content from outside
│     changed  crates/export/src/csv.rs  +84 -3
│              crates/export/src/date.rs  +31 -0
│              crates/export/tests/csv.rs  +41 -2
│     ⋯ 6 more lines of this request: `forge
│     approval show 31` shows them
│       y  done · brings it into main if `cargo
│          test` passes
│          your files in ~/git/shop change with
│          it
│          then starts developer on #83
│          #84 stays in Ready: it has no bot
│       n  not done · say what's missing, and
│          developer works on";

const NO_ROOM: &[(&str, u16, &str)] = &[
    (
        "Its line takes the blank row",
        24,
        "\
│
│     ⋯ its message: o opens card #80
│     ◆ #80 is finished: done?
│     ! What it starts has changed since. This is
│     how it is now.
│     ! developer had read content from outside
│     edited   crates/export/src/csv.rs  +84 -3
│              crates/export/src/date.rs  +31 -0
│              crates/export/tests/csv.rs  +41 -2
│              crates/export/tests/country_1.rs
│              +0 -12 · deleted
│              crates/export/tests/country_2.rs
│              +0 -12 · deleted
│     ⋯ 4 more files: `forge approval show 31`
│     shows them
│       y  done · starts developer on #83
│          #84 stays in Ready: it has no bot
│       n  not done · say what's missing, and
│          developer works on",
    ),
    (
        "A whole ask fills the page",
        23,
        "\
│
│     ◆ #80 is finished: done?
│     ! What it starts has changed since. This is
│     how it is now.
│     ! developer had read content from outside
│     edited   crates/export/src/csv.rs  +84 -3
│              crates/export/src/date.rs  +31 -0
│              crates/export/tests/csv.rs  +41 -2
│              crates/export/tests/country_1.rs
│              +0 -12 · deleted
│              crates/export/tests/country_2.rs
│              +0 -12 · deleted
│     ⋯ 4 more files: `forge approval show 31`
│     shows them
│       y  done · starts developer on #83
│          #84 stays in Ready: it has no bot
│       n  not done · say what's missing, and
│          developer works on",
    ),
    (
        "A cut ask gives its line a row",
        20,
        "\
│
│     ⋯ its message: o opens card #80
│     ◆ #80 is finished: done?
│     ! What it starts has changed since. This is
│     how it is now.
│     ! developer had read content from outside
│     edited   crates/export/src/csv.rs  +84 -3
│              crates/export/src/date.rs  +31 -0
│              crates/export/tests/csv.rs  +41 -2
│     ⋯ 6 more lines of this request: `forge
│     approval show 31` shows them
│       y  done · starts developer on #83
│          #84 stays in Ready: it has no bot
│       n  not done · say what's missing, and
│          developer works on",
    ),
    (
        "A cut ask has no row for its line",
        16,
        "\
│
│     ◆ #80 is finished: done?
│     ! What it starts has changed since. This is
│     how it is now.
│     ! developer had read content from outside
│     ⋯ 9 more lines of this request: `forge
│     approval show 31` shows them
│       y  done · starts developer on #83
│          #84 stays in Ready: it has no bot
│       n  not done · say what's missing, and
│          developer works on",
    ),
    (
        "A roomy ask goes tight for its message",
        34,
        "\
│   ✢ developer 13:34
│   │ Dates follow the shop's country now, and so
│   │ do decimal commas. The tests cover four
│   │ countries. `cargo test -p export` passes.
│
│     ◆ #80 is finished: done?
│     ! What it starts has changed since. This is
│     how it is now.
│     ! developer had read content from outside
│     edited   crates/export/src/csv.rs  +84 -3",
    ),
];

/// The sketch's rows of a state, as they are at 80×24.
const SKETCHES: &[(&str, &str)] = &[
    (
        "On its card",
        "     · 2 earlier messages · 2 edits · 2 commands · 8 reads

     ◆ #80 is finished: done?
     edited   crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2
       y  done · starts developer on #83
       n  not done · say what's missing, and developer works on
────────────────────────────────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot",
    ),
    (
        "From a copy, on its card",
        "   forge/card-80 · `cd \"$(forge card folder 80)\"` · without what Git ignores",
    ),
    (
        "From a copy, on its card",
        "     ◆ #80 is finished: done?
     changed  crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2
       y  done · brings it into main if `cargo test` passes
          your files in ~/git/shop change with it
          then starts developer on #83
       n  not done · say what's missing, and developer works on
────────────────────────────────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot",
    ),
    (
        "After n",
        "       n  not done · say what's missing, and developer works on
── not done: developer works on with what you write ────────────────────────────
   What's missing?
────────────────────────────────────────────────────────────────────────────────",
    ),
];
