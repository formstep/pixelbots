//! A card you put in Done whose work then didn't come in, or did without
//! your files (spec §10.1): nothing asks you about it, so Forge's line on it
//! is all that says so. The rows of designer's sketches (card #243) are
//! among them.

use super::arriving::{failed, news, not_in};
use super::done::copied;
use super::{assert_holds, rows};
use crate::tui::app::App;
use crate::tui::card_page::tests::{BIG, SMALL, change, ended_twice, resize};
use crate::tui::theme::Theme;
use crate::tui::view::tests::buffer;
use forge_proto::{CameIn, CardColumn, CardNews, NotInWhy, Trouble, YourFiles};

type State = (&'static str, fn() -> App);

const STATES: &[State] = &[
    ("One file in the way", || {
        missed(
            in_the_way(&["crates/export/src/csv.rs"]),
            "Commit or stash it, then",
        )
    }),
    ("Seven files in the way", || {
        missed(
            in_the_way(&[
                "crates/export/src/csv.rs",
                "crates/export/src/date.rs",
                "crates/export/src/lib.rs",
                "crates/export/src/money.rs",
                "crates/export/src/tax.rs",
                "crates/export/tests/csv.rs",
                "crates/export/tests/date.rs",
            ]),
            "Commit or stash them, then",
        )
    }),
    ("A check failed", || missed(failed(), "To bring it in,")),
    ("A check couldn't start", || {
        let change = "Change it with `forge folder change shop --check \"…\"`";
        let why = NotInWhy::Other(Trouble {
            said: "`cargo tset` couldn't be started: there's no such program".into(),
            to_do: Some(format!("{change}, or try again with `y`.")),
            ..Trouble::default()
        });
        missed(why, &format!("{change}, then"))
    }),
    ("Your files behind", || {
        in_done(CardNews::CameIn(CameIn {
            onto: "main".into(),
            merge: Some("3f6f845aa1".into()),
            checks: vec!["cargo test".into()],
            folder: "~/git/shop".into(),
            files: YourFiles::Behind("error: unable to create file src/csv.rs".into()),
        }))
    }),
];

fn in_the_way(files: &[&str]) -> NotInWhy {
    NotInWhy::InTheWay {
        files: files.iter().map(ToString::to_string).collect(),
    }
}

/// forged says what to do, which begins with `first`.
fn missed(why: NotInWhy, first: &str) -> App {
    let mut not = not_in(why, false);
    let ready = "move the card to Ready: its bot goes on, and you're asked again.";
    not.to_do = Some(format!("{first} {ready}"));
    in_done(CardNews::DidntComeIn(not))
}

/// #80 in Done, and what Forge said of its work.
fn in_done(said: CardNews) -> App {
    let mut app = news(ended_twice(), said);
    change(&mut app, |card| card.column = CardColumn::Done);
    copied(app)
}

#[test]
fn a_card_in_done_that_lacks_something_as_drawn() {
    for (name, state) in STATES {
        for size in [(60, 20), SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
                assert!(!shown.join("\n").contains("`y`"), "{name}: there's no y");
                let sketches = SKETCHES.iter();
                for (_, _, sketch) in
                    sketches.filter(|(of, width, _)| (*of, *width) == (*name, size.0))
                {
                    assert_holds(&shown, sketch, name);
                }
            }
        }
    }
    for (name, ..) in SKETCHES {
        assert!(STATES.iter().any(|(state, _)| state == name), "{name}");
    }
}

/// The sketches' rows, by their state and the terminal's width.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "One file in the way",
        80,
        "       ! didn't come in 14:12 · a file you changed is in the way ·
         nothing of yours has changed
         Commit or stash it, then move the card to Ready: its bot goes on,
         and you're asked again.
     │ crates/export/src/csv.rs",
    ),
    (
        "One file in the way",
        60,
        "       ! didn't come in 14:12 ·
         a file you changed is in the way ·
         nothing of yours has changed
         Commit or stash it, then move the card to
         Ready: its bot goes on, and you're asked
         again.
     │ crates/export/src/csv.rs",
    ),
    (
        "Seven files in the way",
        80,
        "         Commit or stash them, then move the card to Ready: its bot goes
         on, and you're asked again.
     │ crates/export/src/csv.rs
     │ crates/export/src/date.rs
     │ crates/export/src/lib.rs
     │ crates/export/src/money.rs
     │ crates/export/src/tax.rs
       ⋯ 2 more files · v",
    ),
    (
        "Your files behind",
        80,
        "       ✓ done 14:12 · `cargo test` passed ·
         your files in ~/git/shop don't have it yet: `git status` there
         shows why
     │ error: unable to create file src/csv.rs",
    ),
];
