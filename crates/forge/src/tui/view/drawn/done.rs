//! `Is it done?` on its card, after `n` and in Waiting
//! (docs/design/project-screens.md, part 6, and "Waiting" in
//! docs/design/sidebar-screens.md), the rows of the sketches among them.

use super::{assert_holds, in_80_columns, rows};
use crate::tui::app::{App, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::card_page::tests::{BIG, SMALL, ended_twice, resize};
use crate::tui::focus::Focus;
use crate::tui::keys::asks::tests::{mention_ask, settle, show};
use crate::tui::keys::tests::press;
use crate::tui::not_done::tests::{asked, but, done_ask, saying, waiting};
use crate::tui::settling::CARD_HEIGHT;
use crate::tui::theme::Theme;
use crate::tui::view::tests::{buffer, flat};
use forge::arrivals::COMMIT_OR_STASH;
use forge_proto::{
    Ask, BranchFile, CardCopy, CardWorks, ComesIn, DidntComeIn, DoneAsk, DoneBranch, DoneChanged,
    EditedFile, FilesChanged, LineCount, NotInWhy, StaysAsk, Trouble, YourFiles,
};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Modifier;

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
    ("In Waiting, after a review", || {
        in_waiting(|d| {
            let said = d.said.as_mut().expect("what it said");
            said.bot = "qa".into();
            said.text = "Nothing in the way of it: the tests cover each country.".into();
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
    ("Untested, in Waiting", || in_waiting(untested)),
    ("A file of yours in the way, in Waiting", || {
        in_waiting(|d| {
            in_a_copy(d);
            let files = vec!["crates/export/src/csv.rs".to_string()];
            way(d).in_the_way.clone_from(&files);
        })
    }),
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

fn way(d: &mut DoneAsk) -> &mut ComesIn {
    let way = d.branch.as_mut().and_then(|b| b.comes_in.as_mut());
    way.expect("how it comes in")
}

/// Twelve files, one of them changed in `dogfood-run` too, which has moved
/// on and has no checks.
fn untested(d: &mut DoneAsk) {
    d.starts.clear();
    let said = d.said.as_mut().expect("what it said");
    said.text = "Fixed the iPhone draft resizing without replacing the field or losing focus, \
                 selection or text."
        .into();
    in_a_copy(d);
    (way(d).ahead, way(d).checks) = (132, Vec::new());
    let branch = d.branch.as_mut().expect("its branch");
    branch.onto = "dogfood-run".into();
    let files = (1..=12).map(|n| BranchFile {
        file: EditedFile {
            path: format!("apps/ios/Draft{n}.swift"),
            lines: None,
            deleted: false,
        },
        both: n == 7,
    });
    branch.files = Some(files.collect());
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
            }
        }
        // Without color its box has an edge, as every ask's.
        let shown = in_80_columns(&mut state(), &Theme::color());
        for (_, sketch) in SKETCHES.iter().filter(|(state, _)| state == name) {
            assert_holds(&shown, sketch, name);
        }
    }
    for (mut app, prompt) in [(asked(), WORKS_ON), (saying(""), WHATS_MISSING)] {
        resize(&mut app, SMALL);
        let shown = rows(&buffer(&app, &Theme::color(), SMALL.0, SMALL.1));
        assert_holds(&shown, prompt, "its prompt");
    }
}

/// `forge card show` and `forge card folder` say where a card's copy is.
#[test]
fn an_open_card_names_its_branch_and_never_its_copys_folder() {
    for (mut app, says) in [
        (copied(ended_twice()), "forge/card-80 · 3 files +156 -5"),
        (
            copied(on_its_card(in_a_copy)),
            "forge/card-80 · `cd \"$(forge card folder 80)\"`",
        ),
    ] {
        resize(&mut app, BIG);
        for _ in 0..2 {
            let shown = rows(&buffer(&app, &Theme::color(), BIG.0, BIG.1)).join("\n");
            assert!(shown.contains(says), "{says}:\n{shown}");
            assert!(!shown.contains("/data/worktrees"), "{shown}");
            app.switch_details();
        }
    }
}

/// What stands under the title goes at once where an ask needs its rows, so
/// a row more there would hide the branch and its `cd` at this height.
#[test]
fn a_finished_cards_branch_shows_down_to_the_height_its_ask_leaves_it() {
    const LOWEST: u16 = 17;
    let shows = |height: &u16| {
        let mut app = copied(on_its_card(in_a_copy));
        resize(&mut app, (80, *height));
        let shown = rows(&buffer(&app, &Theme::color(), 80, *height)).join("\n");
        shown.contains("forge/card-80 · `cd \"$(forge card folder 80)\"`")
    };
    let heights: Vec<u16> = (12..=40).filter(shows).collect();
    assert_eq!(heights, (LOWEST..=40).collect::<Vec<_>>());
}

/// "Much to say, in Waiting" where the bot's message has little room or
/// none: the rows from the list to the page's end, at each height.
#[test]
fn a_finished_card_with_no_room_for_its_message_as_drawn() {
    for (name, height, sketch) in NO_ROOM {
        for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let mut app = in_waiting(much);
            resize(&mut app, (80, *height));
            let shown = rows(&buffer(&app, &t, 80, *height));
            println!("\n== {name}, 80×{height}, {colors}\n");
            println!("{}", shown.join("\n"));
            // Without color the ask you're on has an edge.
            if colors == "color" {
                assert_holds(&shown, sketch, name);
            }
        }
    }
}

/// Whatever goes for want of room, its question, its warnings, its answers
/// with all they do and that it isn't tested don't. Under its card they all
/// have a row down to a height, and in Waiting it's read on in below that.
#[test]
fn what_a_finished_card_asks_shows_at_every_height() {
    // Without the bar and the prompt no less than this has a page.
    const LOWEST: u16 = 12;
    // The height down to which all of it has a row under its card, in 60
    // columns and in more. All that can be said at once is too much for
    // 60×20.
    type Way = (fn(&mut DoneAsk), [u16; 2]);
    let ways: [Way; 5] = [
        (much, [16, 15]),
        (much_in_a_copy, [18, 16]),
        (not_in_yet, [19, 18]),
        (yours_in_the_way, [19, 17]),
        (much_with_yours_in_the_way, [22, 19]),
    ];
    for (how, on_card) in ways {
        for width in [60, 80, 164] {
            let on_card = on_card[usize::from(width > 60)];
            for height in LOWEST..=44 {
                let at = format!("{width}×{height}");
                let mut app = in_waiting(how);
                resize(&mut app, (width, height));
                let says = read_through(&mut app, (width, height));
                holds(&says, how, &at);
                let leaves_out = !says.contains("Dates follow") || !says.contains(" files ");
                let counts = says.contains(" · forge approval show 31");
                assert_eq!(leaves_out, counts, "{at}:\n{says}");
                if height >= on_card {
                    let mut app = on_its_card(how);
                    resize(&mut app, (width, height));
                    let shown = rows(&buffer(&app, &Theme::color(), width, height));
                    holds(&flat(&shown.join("\n")), how, &format!("its card, {at}"));
                }
            }
        }
    }
}

/// What to do about your files in the way is as much of a warning as that
/// they are: where not all of it fits under the card, `not tested` goes
/// first.
#[test]
fn what_helps_against_a_warning_outlasts_what_isnt_tested() {
    for width in [60, 80] {
        let mut without = 0;
        for height in CARD_HEIGHT..=30 {
            let mut app = on_its_card(much_with_yours_in_the_way);
            resize(&mut app, (width, height));
            let shown = rows(&buffer(&app, &Theme::color(), width, height));
            let shown = flat(&shown.join("\n"));
            if shown.contains("not tested") {
                assert!(
                    shown.contains(COMMIT_OR_STASH),
                    "{width}×{height}:\n{shown}"
                );
            } else {
                without += 1;
            }
        }
        assert!(without > 0, "{width}: it always fits");
    }
}

/// All the pages of what's open in Waiting, one after the other.
fn read_through(app: &mut App, (width, height): (u16, u16)) -> String {
    let mut pages: Vec<String> = Vec::new();
    loop {
        let shown = rows(&buffer(app, &Theme::color(), width, height));
        let page = flat(&shown.join("\n"));
        if pages.last() == Some(&page) {
            return pages.join("\n");
        }
        pages.push(page);
        assert_eq!(press(app, KeyCode::PageDown), []);
    }
}

/// Whether `says` has all that never goes of what `how` makes an ask say.
fn holds(says: &str, how: fn(&mut DoneAsk), at: &str) {
    let asked = but(done_ask(31), how);
    let Ask::Done(d) = &asked.ask else {
        panic!("it asks whether a card is done")
    };
    let mut never_goes = vec!["Is it done?", "y yes", "then starts developer on #83"];
    never_goes.extend(d.stays.iter().map(|_| "#84 stays in Ready"));
    never_goes.push("n not yet");
    never_goes.push("! a bot on this card had read content from outside");
    never_goes.extend(d.changed.map(|_| "! What it starts has changed since."));
    if d.missed.is_some() {
        never_goes.extend(["! It didn't come in at", "! A file is in the way."]);
    }
    if let Some(way) = d.branch.as_ref().and_then(|b| b.comes_in.as_ref()) {
        never_goes.push("your files in ~/git/shop change with it");
        never_goes.extend(way.checks.is_empty().then_some("not tested"));
        if !way.in_the_way.is_empty() {
            never_goes.push("! crates/export/src/csv.rs has changes of yours that aren't");
            never_goes.push(COMMIT_OR_STASH);
        }
    }
    for what in never_goes {
        assert!(says.contains(what), "{at}: no {what:?}:\n{says}");
    }
}

/// [`much_in_a_copy`], whose work didn't come in and that has no checks.
fn not_in_yet(d: &mut DoneAsk) {
    much_in_a_copy(d);
    way(d).checks.clear();
    d.changed = None;
    d.missed = Some(DidntComeIn {
        onto: "main".into(),
        why: NotInWhy::Other(Trouble {
            said: "A file is in the way".into(),
            to_do: None,
            printed: None,
            moved: false,
        }),
        at_ms: 1,
        again: false,
        to_do: None,
    });
}

/// Without checks, of a run that read from outside, with a file of yours in
/// the way.
fn yours_in_the_way(d: &mut DoneAsk) {
    in_a_copy(d);
    d.tainted = true;
    let way = way(d);
    way.checks.clear();
    way.in_the_way = vec!["crates/export/src/csv.rs".into()];
}

/// The same, with all of [`much`].
fn much_with_yours_in_the_way(d: &mut DoneAsk) {
    much(d);
    yours_in_the_way(d);
}

/// The answers' keys stand out in both places, while they work.
#[test]
fn a_finished_cards_keys_are_in_the_accent_on_its_card_and_in_waiting() {
    let t = Theme::color();
    let accented = |app: &App| {
        let (width, height) = BIG;
        let drawn = buffer(app, &t, width, height);
        let on_screen = rows(&drawn);
        ["y  yes", "n  not yet"].map(|answer| {
            let at = on_screen.iter().enumerate().find_map(|(y, row)| {
                let before = &row[..row.find(answer)?];
                Some(y * usize::from(width) + before.chars().count())
            });
            let key = &drawn.content()[at.expect("the answer")];
            Some(key.fg) == t.accent.fg && key.modifier.contains(Modifier::BOLD)
        })
    };
    for state in [asked, waiting] {
        let mut app = state();
        resize(&mut app, BIG);
        assert_eq!(accented(&app), [true; 2]);
        app.put_keys(Focus::Navigating);
        assert_eq!(accented(&app), [false; 2]);
    }
}

#[test]
fn a_finished_card_in_a_small_terminal_as_drawn() {
    for (name, how) in [
        ("Much to say", much as fn(&mut DoneAsk)),
        ("Much to say, from a copy", much_in_a_copy),
        ("Didn't come in", not_in_yet),
        ("Yours in the way", yours_in_the_way),
        ("Much to say, yours in the way", much_with_yours_in_the_way),
    ] {
        for size in [(60, 20), (80, 20)] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = on_its_card(how);
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1)).join("\n");
                println!("\n== {name}, {}×{}, {colors}\n\n{shown}", size.0, size.1);
            }
        }
    }
    let mut app = on_its_card(yours_in_the_way);
    resize(&mut app, (60, 20));
    let shown = rows(&buffer(&app, &Theme::color(), 60, 20));
    assert_holds(&shown, YOURS_IN_THE_WAY, "a file of yours in the way");
}

/// On its card at 60×20: the files give way, and what to do about yours
/// doesn't.
const YOURS_IN_THE_WAY: &str = "     ◆ Is it done?
     ! crates/export/src/csv.rs has changes of yours
     that aren't committed.
     Until you commit or stash them, `y` brings nothing
     in.
     ! a bot on this card had read content from outside
       y  yes, merge it into main
          your files in ~/git/shop change with it
          then starts developer on #83
       n  not yet, say what's missing
     changed  crates/export/src/csv.rs  +84 -3
     ⋯ 2 more lines · forge approval show 31
     not tested";

const NO_ROOM: &[(&str, u16, &str)] = &[
    (
        "All of it has just the room",
        18,
        "       Is it done?
       ! What it starts has changed since. This is how it is now.
       ! a bot on this card had read content from outside
         y  yes
            then starts developer on #83
            #84 stays in Ready: it has no bot
         n  not yet, say what's missing

       │ Dates follow the shop's country now, and so do decimal commas. The
       │ tests cover four countries. `cargo test -p export` passes.
       9 files edited
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "The blank row goes first",
        17,
        "         n  not yet, say what's missing
       │ Dates follow the shop's country now, and so do decimal commas. The
       │ tests cover four countries. `cargo test -p export` passes.
       9 files edited
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "Then its message, and a row says so",
        16,
        "         n  not yet, say what's missing
       ⋯ 2 more lines · forge approval show 31
       9 files edited
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "Then the files, which that row counts too",
        15,
        "       Is it done?
       ! What it starts has changed since. This is how it is now.
       ! a bot on this card had read content from outside
         y  yes
            then starts developer on #83
            #84 stays in Ready: it has no bot
         n  not yet, say what's missing
       ⋯ 3 more lines · forge approval show 31
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "Then it's read on in",
        14,
        "       Is it done?
       ! What it starts has changed since. This is how it is now.
       ! a bot on this card had read content from outside
         y  yes
            then starts developer on #83
            #84 stays in Ready: it has no bot
       … 2 more lines · pgdn
────────────────────────────────────────────────────────────────────────────────",
    ),
];

/// Under the page of a card that asks, and once you said it isn't done, at
/// 80×24.
const WORKS_ON: &str = "\
────────────────────────────────────────────────────────────────────────────────
 ❯ Write to developer, and it works on · @ another bot";
const WHATS_MISSING: &str = "\
── not yet: developer works on with what you write ─────────────────────────────
 ❯ What's missing?
────────────────────────────────────────────────────────────────────────────────";

/// The sketch's rows of a state, in 80 columns.
const SKETCHES: &[(&str, &str)] = &[
    (
        "On its card",
        "       · 2 earlier messages · 2 edits · 8 reads · 2 commands

     ◆ Is it done?
       y  yes
          then starts developer on #83
       n  not yet, say what's missing
     edited   crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2",
    ),
    (
        "In Waiting",
        " › ▚▄▞ developer · #80
       Is it done?
         y  yes
            then starts developer on #83
         n  not yet, say what's missing

       │ Dates follow the shop's country now, and so do decimal commas. The
       │ tests cover four countries. `cargo test -p export` passes.
       3 files edited",
    ),
    (
        "In Waiting, a long message",
        "       │ One more thing it did, and why.
       … 29 more lines
       3 files edited",
    ),
    (
        "In Waiting, after a review",
        " › ▚▄▞ developer · #80
       Is it done?
         y  yes
            then starts developer on #83
         n  not yet, say what's missing

     ▞▀▚ qa
       │ Nothing in the way of it: the tests cover each country.
       3 files edited",
    ),
    (
        "Untested, in Waiting",
        "       Is it done?
         y  yes, merge it into dogfood-run
            your files in ~/git/shop change with it
         n  not yet, say what's missing

       │ Fixed the iPhone draft resizing without replacing the field or
       │ losing focus, selection or text.
       12 files changed, 1 of them in dogfood-run too
       not tested with dogfood-run's 132 newer commits",
    ),
    (
        "A file of yours in the way, in Waiting",
        "       Is it done?
       ! crates/export/src/csv.rs has changes of yours that aren't committed.
       Until you commit or stash them, `y` brings nothing in.
         y  yes, merge it into main if `cargo test` passes",
    ),
    (
        "From a copy, in Waiting",
        "       Is it done?
         y  yes, merge it into main if `cargo test` passes
            your files in ~/git/shop change with it
            then starts developer on #83
         n  not yet, say what's missing",
    ),
    (
        "From a copy, on its card",
        "   forge/card-80 · `cd \"$(forge card folder 80)\"` · without what Git ignores",
    ),
    (
        "From a copy, on its card",
        "     ◆ Is it done?
       y  yes, merge it into main if `cargo test` passes
          your files in ~/git/shop change with it
          then starts developer on #83
       n  not yet, say what's missing
     changed  crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2",
    ),
];
