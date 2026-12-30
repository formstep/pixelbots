//! The factory of docs/design/sidebar-screens.md on each of its six pages,
//! which are held to that document's sketches at every size it draws, and
//! every other page of Forge after them. To print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_places_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge every_other_page_as_drawn -- --nocapture --test-threads 1
//! ```

pub(super) mod acme;
mod sketches;

use super::pages::screens;
use super::{buffer, rows};
use crate::tui::app::{App, Focus, Msg, Part, Screen};
use crate::tui::board::tests::arrives;
use crate::tui::keys::asks::tests::settle;
use crate::tui::keys::tests::type_text;
use crate::tui::places::{Place, View};
use crate::tui::project::tests::{BIG, SMALL, SMALLEST};
use crate::tui::theme::Theme;
use crate::tui::view::tests::first_row;
use acme::{acme, board};
use forge_proto::{ALL, LEAD_CHAT};

const MIDDLING: (u16, u16) = (120, 32);
/// Printed to be looked at: the document has no sketch at this size.
const TALLER: (u16, u16) = (120, 40);
const SIZES: [(u16, u16); 5] = [SMALLEST, SMALL, MIDDLING, TALLER, BIG];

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

/// The views of those places that the document says no more of than their
/// names.
const OTHER_VIEWS: &[State] = &[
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
    ("The factory's activity", || in_factory(Part::Overview)),
    ("What the factory used", || in_factory(Part::Used)),
];

fn in_factory(part: Part) -> App {
    let mut app = acme();
    app.open_part(part);
    app
}

/// `app` at `size` in color and without, printed.
pub(super) fn print(name: &str, app: &mut App, (width, height): (u16, u16)) -> [Vec<String>; 2] {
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
                let beside_it = name.starts_with("The places") && size.0 >= MIDDLING.0;
                assert!(size == TALLER || beside_it, "{name} has no {size:?}");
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

/// The rows of the page `app` shows at `size`, without the sidebar, the
/// header, the prompt and the footer.
fn page_of(app: &mut App, (width, height): (u16, u16)) -> Vec<String> {
    app.update(Msg::Resized { width, height });
    let drawn = buffer(app, &Theme::plain(), width, height);
    let page = crate::tui::view::page(app);
    let row = |y| {
        let cells = (page.left()..page.right()).map(|x| drawn[(x, y)].symbol());
        cells.collect::<String>().trim_end().to_owned()
    };
    (page.top()..page.bottom()).map(row).collect()
}

/// Going from place to place, the first words stay on one row: under a
/// header a page has a blank one over them from the same height as any other,
/// and one without a header starts beside the first of the places.
#[test]
fn every_page_starts_on_the_same_row() {
    const MORE: [State; 7] = [
        ("Knowledge", || on(Screen::Knowledge)),
        ("Settings", || on(Screen::Settings)),
        ("A card", || {
            let mut app = acme();
            app.open_card(83);
            app
        }),
        ("The factory's routines", || in_factory(Part::Routines)),
        ("The factory's connections", || {
            in_factory(Part::Connections)
        }),
        ("The factory's runs", || in_factory(Part::Runs)),
        ("The factory's log", || in_factory(Part::Log)),
    ];
    let drawn = STATES.iter().filter(|(name, _)| {
        // A chat ends at the prompt, and the places have the whole screen.
        !name.ends_with("chat") && !name.starts_with("The places")
    });
    for (name, state) in drawn.chain(OTHER_VIEWS).chain(&MORE) {
        for (size, over) in [
            (SMALLEST, 0),
            (SMALL, 0),
            ((120, 24), 0),
            ((80, 29), 0),
            ((120, 29), 0),
            ((80, 30), 1),
            ((80, 44), 1),
            (MIDDLING, 1),
            (BIG, 1),
        ] {
            let mut app = state();
            let rows = page_of(&mut app, size);
            let bare = size.0 >= 110 && app.views_of(&app.place_lit()).is_empty();
            let (header, over) = if bare { (0, 0) } else { (2, over) };
            // At 60 the factory's five views leave its name to the page.
            let named = size == SMALLEST && app.place_lit() == Place::Factory;
            // The edge between two panes runs from the page's top.
            let blank = |row: &&String| row.trim_matches([' ', '│']).is_empty();
            let above = rows.iter().take_while(blank).count();
            assert_eq!(above, over, "{name}, {size:?}:\n{}", rows.join("\n"));
            let page = usize::from(crate::tui::view::page(&app).top());
            let first = first_row(size.1) + header + usize::from(named);
            assert_eq!(page, first, "{name}, {size:?}");
        }
    }
}

/// `screen` of the drawings' factory.
fn on(screen: Screen) -> App {
    let mut app = acme();
    app.show(screen, Focus::Within);
    app
}

/// A page with a blank row on top has one between the groups of what goes
/// on too.
#[test]
fn activity_parts_its_groups_where_the_page_has_a_blank_row_on_top() {
    for (size, apart) in [(SMALL, false), ((80, 30), true), (MIDDLING, true)] {
        let rows = page_of(&mut in_factory(Part::Overview), size);
        let name = crate::tui::factory::Group::Setup.name();
        let named = |row: &String| row.trim_start().starts_with(name);
        let at = rows.iter().position(named);
        let above = &rows[at.expect("the last group") - 1];
        let left = above.split('│').next().unwrap_or_default();
        assert_eq!(
            left.trim().is_empty(),
            apart,
            "{size:?}:\n{}",
            rows.join("\n")
        );
    }
}

/// The pages the drawings leave out, and all of them in the states a person
/// looks at: none is empty, and from 110 columns each has its sidebar.
#[test]
fn every_other_page_as_drawn() {
    let views = OTHER_VIEWS.iter().map(|(name, state)| (*name, state()));
    for (name, mut app) in views.chain(screens()) {
        for size in SIZES {
            for shown in print(name, &mut app, size) {
                let first = &shown[first_row(size.1)];
                let beside =
                    first.starts_with("    ◆  waiting") || first.starts_with(" ›  ◆  waiting");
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
