//! `#80 is finished: done?` on its card, after `n` and in Waiting
//! (docs/design/project-screens.md, part 6), the rows of the sketch among
//! them.

use super::{assert_holds, rows};
use crate::tui::app::App;
use crate::tui::card_page::tests::{BIG, SMALL, ended_twice, resize};
use crate::tui::keys::asks::tests::{mention_ask, settle, show};
use crate::tui::not_done::tests::{asked, but, done_ask, saying, waiting};
use crate::tui::theme::Theme;
use crate::tui::view::tests::buffer;
use forge_proto::{DoneAsk, DoneChanged, EditedFile, LineCount, StaysAsk};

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
    ("Nothing edited, nothing starts", || {
        on_its_card(|d| (d.edited, d.starts) = (Vec::new(), Vec::new()))
    }),
];

fn on_its_card(how: fn(&mut DoneAsk)) -> App {
    let mut app = ended_twice();
    show(&mut app, vec![but(done_ask(31), how)]);
    app
}

fn in_waiting(how: fn(&mut DoneAsk)) -> App {
    let mut app = on_its_card(how);
    app.open_waiting();
    settle(&mut app);
    app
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
        "After n",
        "       n  not done · say what's missing, and developer works on
── not done: developer works on with what you write ────────────────────────────
   What's missing?
────────────────────────────────────────────────────────────────────────────────",
    ),
];
