//! What a project is about with its routines and what it used
//! (docs/design/terminal-after-review-screens.md, "About"). To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge what_a_project_is_about_as_drawn -- --nocapture --test-threads 1
//! ```

use super::project::said;
use super::{assert_holds, buffer, rows};
use crate::tui::about::tests::{listed, open, routines, told, used};
use crate::tui::app::{App, Msg};
use crate::tui::project::tests::{BIG, SMALL, SMALLEST, resize};
use crate::tui::project_files::tests::NOW;
use crate::tui::routines::{RoutineCall, RoutinesMsg};
use crate::tui::theme::Theme;
use forge_proto::RoutineList;

type State = (&'static str, fn() -> App);

const WEEK: &[u64] = &[126_000, 200_000, 84_000];

const STATES: &[State] = &[
    ("Its folder isn't linked", || {
        let mut app = with(routines());
        for project in &mut app.projects.list {
            project.path = None;
        }
        app
    }),
    ("Not the main one, and no folder", || {
        let mut app = with(routines());
        for project in &mut app.projects.list {
            (project.main, project.folder, project.path) = (false, None, None);
        }
        app
    }),
    ("Routines and use", || with(routines())),
    ("All paused", || with(paused())),
    ("No Mac runs them", || {
        let mut list = routines();
        (list.here, list.host) = (false, None);
        for routine in &mut list.routines {
            routine.next_ms = None;
        }
        with(list)
    }),
    ("They run on another Mac", || {
        let mut list = routines();
        (list.here, list.host) = (false, Some("kari-mbp".into()));
        for routine in &mut list.routines {
            routine.next_ms = None;
        }
        with(list)
    }),
    ("Long names", || {
        let mut list = routines();
        list.routines.truncate(3);
        list.routines[0].name = "review-each-commit-against-the-standards".into();
        list.routines[1].name = "look-for-websites-that-could-link-to-the-shop-and-ask".into();
        with(list)
    }),
    ("No routines", || {
        let mut list = paused();
        list.routines.clear();
        with(list)
    }),
    ("Nothing used today", || {
        let mut app = with(routines());
        told(&mut app, Ok(used(&[126_000, 284_000, 0])));
        app
    }),
    ("Nothing used this week", || {
        let mut app = with(routines());
        told(&mut app, Ok(used(&[0, 0])));
        app
    }),
    ("Loading", opened),
    ("The routines can't be read", || {
        let mut app = opened();
        told(&mut app, Ok(used(WEEK)));
        unlisted(&mut app);
        app
    }),
    ("The use can't be read", || {
        let mut app = opened();
        listed(&mut app, routines());
        told(&mut app, Err(WHY.into()));
        app
    }),
    ("Neither can be read", || {
        let mut app = opened();
        unlisted(&mut app);
        told(&mut app, Err(WHY.into()));
        app
    }),
    ("Forge off, nothing read before", || {
        let mut app = opened();
        app.update(Msg::Disconnected);
        app
    }),
    ("Forge off, read before", || {
        let mut app = with(routines());
        app.update(Msg::Disconnected);
        app
    }),
];

const WHY: &str = "the database is busy with another program that holds its lock";

fn opened() -> App {
    let mut app = said();
    app.now_ms = NOW;
    open(&mut app);
    app
}

fn with(list: RoutineList) -> App {
    let mut app = opened();
    listed(&mut app, list);
    told(&mut app, Ok(used(WEEK)));
    app
}

fn paused() -> RoutineList {
    let mut list = routines();
    list.paused_at_ms = Some(NOW);
    for routine in &mut list.routines {
        routine.next_ms = None;
    }
    list
}

fn unlisted(app: &mut App) {
    let why = format!("forge: {WHY}");
    app.update(Msg::Routines(RoutinesMsg::Failed(RoutineCall::Load, why)));
}

#[test]
fn what_a_project_is_about_as_drawn() {
    for (name, state) in STATES {
        for size in [SMALLEST, SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
                let of_this = SKETCHES.iter().filter(|sketch| sketch.0 == *name);
                for (_, _, sketch) in of_this.filter(|sketch| sketch.1 == size.0) {
                    assert_holds(&shown, sketch, name);
                }
            }
        }
    }
}

#[test]
fn every_sketch_is_of_a_state() {
    for (sketched, ..) in SKETCHES {
        let mut states = STATES.iter();
        assert!(states.any(|(name, _)| name == sketched), "{sketched}");
    }
}

/// Each row in the color that says what it is.
#[test]
fn what_stands_out_is_what_keeps_a_routine_from_starting() {
    let t = Theme::color();
    let style_of = |app: &App, words: &str| {
        let drawn = buffer(app, &t, 80, 24);
        let shown = rows(&drawn);
        let at = shown.iter().enumerate().find_map(|(y, row)| {
            let before = &row[..row.find(words)?];
            Some((before.chars().count(), y))
        });
        let (x, y) = at.unwrap_or_else(|| panic!("no {words}:\n{}", shown.join("\n")));
        let column = |n: usize| u16::try_from(n).expect("on the screen");
        drawn[(column(x), column(y))].fg
    };
    let mut app = with(routines());
    resize(&mut app, SMALL);
    for (words, style) in [
        ("next mon", t.text),
        ("off\n", t.muted),
        ("off after", t.bad),
        ("84k tokens", t.text),
    ] {
        let words = words.trim_end();
        assert_eq!(Some(style_of(&app, words)), style.fg, "{words}");
    }
    listed(&mut app, paused());
    for (words, style) in [("None starts", t.accent), ("paused · starts", t.muted)] {
        assert_eq!(Some(style_of(&app, words)), style.fg, "{words}");
    }
}

/// The agreed rows of a state, in a terminal this wide.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "Its folder isn't linked",
        80,
        "   folder   shop isn't linked here: `forge folder link shop <path>` links it
   main     work that names no project comes here",
    ),
    (
        "Its folder isn't linked",
        60,
        "   folder   shop isn't linked here: `forge folder link
            shop <path>` links it
   main     work that names no project comes here",
    ),
    (
        "Not the main one, and no folder",
        80,
        "   folder   none: its bots work without files
   bots     ▟█▙ lead   ▚▄▞ developer   ▜█▛ designer   ▞▀▚ qa   ▚▀▞ reviewer",
    ),
    (
        "Routines and use",
        80,
        "            ▙█▟ ios-developer
   routines review · on a commit to main · starts reviewer
            heal · on a Sentry error · starts workflow heal
            nightly-e2e · next mon 09:00 · starts qa
            summary · off
            links · off after failing
   used     84k tokens today · 410k this week
",
    ),
    (
        "All paused",
        80,
        "   routines None starts anything here: paused, all of them, until you let
            them start again (`/routines resume-all`).
            review · paused · starts reviewer
            heal · paused · starts workflow heal
            nightly-e2e · paused · starts qa
            summary · off
            links · off after failing",
    ),
    (
        "No Mac runs them",
        80,
        "   routines None starts anything here: no Mac runs them yet: name one in
            forge.toml, with `[routines]` and `host = \"erik-mbp\"` for this
            one.",
    ),
    (
        "They run on another Mac",
        80,
        "   routines None starts anything here: they run on kari-mbp, not on this Mac
            (erik-mbp).
            review · on a commit to main · starts reviewer
            heal · on a Sentry error · starts workflow heal
            nightly-e2e · mondays at 09:00 · starts qa",
    ),
    (
        "Long names",
        60,
        "   routines review-each-commit-against-the-standards ·
              on a commit to main · starts reviewer",
    ),
    (
        "Nothing used today",
        80,
        "   used     nothing today · 410k tokens this week",
    ),
    (
        "Nothing used this week",
        80,
        "   used     nothing this week",
    ),
    (
        "Loading",
        80,
        "            ▙█▟ ios-developer
   used     loading…",
    ),
    (
        "No routines",
        80,
        "            ▙█▟ ios-developer
   used     84k tokens today · 410k this week",
    ),
    (
        "Neither can be read",
        80,
        "   routines × can't be read: the database is busy with another program that
            holds its lock
   used     × can't be read: the database is busy with another program that
            holds its lock",
    ),
    (
        "Forge off, nothing read before",
        80,
        "            ▙█▟ ios-developer

   What belongs to no feature: small fixes, and the upkeep of the shop",
    ),
];
