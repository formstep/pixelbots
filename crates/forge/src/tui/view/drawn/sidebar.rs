//! The factory of docs/design/sidebar-screens.md on each of its six pages,
//! which are held to that document's sketches at every size it draws, and
//! every other page of Forge after them. To print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_places_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge every_other_page_as_drawn -- --nocapture --test-threads 1
//! ```

mod acme;
mod sketches;

use super::pages::screens;
use super::{buffer, rows};
use crate::tui::app::{App, Focus, Msg, Part, Screen};
use crate::tui::board::tests::arrives;
use crate::tui::keys::asks::tests::settle;
use crate::tui::keys::tests::type_text;
use crate::tui::places::View;
use crate::tui::project::tests::{BIG, SMALL, SMALLEST};
use crate::tui::theme::Theme;
use acme::{acme, board};
use forge_proto::{ALL, LEAD_CHAT};

const MIDDLING: (u16, u16) = (120, 32);
const SIZES: [(u16, u16); 4] = [SMALLEST, SMALL, MIDDLING, BIG];

type State = (&'static str, fn() -> App);

/// Each page by its heading in the document.
const STATES: &[State] = &[
    ("A project's board", || {
        let mut app = acme();
        app.show(Screen::Project, Focus::Navigating);
        app
    }),
    ("A project's chat", || {
        let mut app = acme();
        app.go_to_chat("shop", Focus::Typing);
        type_text(&mut app, "Then start #88 as soon as #83 is in");
        app
    }),
    ("A bot's work", || {
        let mut app = acme();
        app.go_to_bot("developer", View::Work);
        arrives(&mut app, board(ALL));
        app.show(Screen::Work, Focus::Navigating);
        app
    }),
    ("Waiting", || {
        let mut app = acme();
        app.open_waiting();
        arrives(&mut app, board(ALL));
        settle(&mut app);
        app
    }),
    ("The factory's chat", || {
        let mut app = acme();
        app.go_to_chat(LEAD_CHAT, Focus::Typing);
        type_text(&mut app, "Yes, make it");
        app
    }),
    ("The places, under 110 columns", || {
        let mut app = acme();
        app.show(Screen::Project, Focus::Places);
        app
    }),
];

/// `app` at `size` in color and without, printed.
fn print(name: &str, app: &mut App, (width, height): (u16, u16)) -> [Vec<String>; 2] {
    app.update(Msg::Resized { width, height });
    [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")].map(|(t, colors)| {
        let shown = rows(&buffer(app, &t, width, height));
        println!("\n== {name}, {width}×{height}, {colors}\n");
        println!("{}", shown.join("\n"));
        shown
    })
}

/// Each page of the drawings has every row it's drawn with, at every size.
#[test]
fn the_places_as_drawn() {
    let sketches = sketches::all();
    let mut wrong = Vec::new();
    for (name, state) in STATES {
        for size in SIZES {
            let [color, plain] = print(name, &mut state(), size);
            let mut drawn = sketches.iter().filter(|s| (s.page, s.size) == (name, size));
            // Of the places' own page, which a wide terminal has beside each
            // other one.
            let Some(sketch) = drawn.next() else {
                assert!(name.starts_with("The places") && size.0 >= MIDDLING.0);
                continue;
            };
            assert!(drawn.next().is_none(), "{name} is drawn twice at {size:?}");
            // The lit ask has edges where no background tells it apart, and
            // where one does the sidebar's edge meets the rules unseen.
            let on_waiting = *name == "Waiting";
            let shown = sketch.of(if on_waiting { &color } else { &plain });
            for y in 0..shown.len().max(sketch.rows.len()) {
                let is = shown.get(y).copied();
                let joint = if on_waiting { "─" } else { "┴" };
                let drawn = sketch.rows.get(y).map(|row| row.replace('┴', joint));
                if is != drawn.as_deref() {
                    wrong.push(format!("{name}, {size:?}, row {y}\n  {is:?}\n  {drawn:?}"));
                }
            }
        }
    }
    let wrong = wrong.join("\n");
    assert!(wrong.is_empty(), "is, and as sketched:\n{wrong}");
}

/// The pages the drawings leave out, and all of them in the states a person
/// looks at: none is empty, and from 110 columns each has its sidebar.
#[test]
fn every_other_page_as_drawn() {
    let views: [State; 5] = [
        ("A project's files", || {
            let mut app = acme();
            app.show(Screen::ProjectFiles, Focus::Within);
            app
        }),
        ("A project's about", || {
            let mut app = acme();
            app.show(Screen::About, Focus::Within);
            app
        }),
        ("A bot's memory", || {
            let mut app = acme();
            app.go_to_bot("developer", View::Memory);
            app
        }),
        ("The factory's activity", || {
            let mut app = acme();
            app.go_to_factory(Part::Overview);
            app
        }),
        ("What the factory used", || {
            let mut app = acme();
            app.go_to_factory(Part::Used);
            app
        }),
    ];
    let views = views.into_iter().map(|(name, state)| (name, state()));
    for (name, mut app) in views.chain(screens()) {
        for size in SIZES {
            for shown in print(name, &mut app, size) {
                let beside =
                    shown[0].starts_with("   ◆ waiting") || shown[0].starts_with(" › ◆ waiting");
                // Without a factory nothing can wait.
                let none = name.starts_with("new-factory");
                if size.0 >= MIDDLING.0 && !none {
                    assert!(beside, "{name}, {size:?}:\n{}", shown.join("\n"));
                }
                assert!(shown.iter().any(|row| !row.is_empty()), "{name}");
            }
        }
    }
}
