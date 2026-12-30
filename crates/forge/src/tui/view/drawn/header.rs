//! The header and its rule ("The header" in
//! docs/design/sidebar-screens.md), beside the sketch's rows.
//! To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_header_as_drawn -- --nocapture --test-threads 1
//! ```

use super::{assert_holds, buffer, rows};
use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::keys::asks::tests::ask;
use crate::tui::projects::tests::{listed, shop};
use crate::tui::theme::Theme;
use crate::tui::view::tests::app;
use forge_proto::{ApprovalInfo, LEAD_CHAT, ProjectInfo};

type State = (&'static str, fn() -> App);

const WIDTHS: [u16; 5] = [60, 80, 109, 120, 164];

const STATES: &[State] = &[
    ("A project", || {
        let mut app = three_wait();
        app.go_to_project("shop");
        app
    }),
    ("The factory's chat", || {
        let mut app = three_wait();
        app.open(LEAD_CHAT);
        app
    }),
    ("The factory page of forge-dev", || {
        let mut app = three_wait();
        app.update(listed(vec![ProjectInfo {
            name: "forge".into(),
            ..shop(&[])
        }]));
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "forge-dev".into(),
        });
        app.update(Msg::Asks(asks()));
        app.show(Screen::Factory, Focus::Within);
        app
    }),
    ("The factory's settings", || {
        let mut app = three_wait();
        app.go_to_settings();
        app
    }),
    ("Without a factory", crate::tui::new_factory::tests::asked),
    ("Waiting", || {
        let mut app = three_wait();
        app.open_waiting();
        app
    }),
    ("Nothing waits", || {
        let mut app = app();
        app.go_to_project("shop");
        app
    }),
];

fn asks() -> Vec<ApprovalInfo> {
    let asks = (7..10).map(|id| ask(id, LEAD_CHAT, "cargo test", &["cargo test"]));
    asks.collect()
}

fn three_wait() -> App {
    let mut app = app();
    app.update(Msg::Asks(asks()));
    app
}

/// Each state's header at each width, with color and without, and the
/// sketch's rows of it.
#[test]
fn the_header_as_drawn() {
    for (name, state) in STATES {
        for width in WIDTHS {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                app.update(Msg::Resized { width, height: 24 });
                let shown = rows(&buffer(&app, &t, width, 24));
                println!("\n== {name}, {width}, {colors}\n");
                println!("{}", shown[..2].join("\n"));
                let of_this = SKETCHES.iter().filter(|sketch| sketch.0 == *name);
                for (_, _, sketch) in of_this.filter(|sketch| sketch.1 == width) {
                    assert_holds(&shown[..2], sketch, name);
                }
            }
        }
    }
    for (sketched, ..) in SKETCHES {
        assert!(
            STATES.iter().any(|(name, _)| name == sketched),
            "{sketched}"
        );
    }
}

/// The sketch's rows of a state, at one of the widths.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "A project",
        60,
        "   shop  › board    chat    about          ◆ 3 waiting ^o
────────────────────────────────────────────────────────────",
    ),
    (
        "A project",
        80,
        "   shop  › board    chat    about                              ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "A project",
        120,
        "    ◆  waiting             3 │ › board    chat    about
       factory          acme ├──────────────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "The factory's chat",
        60,
        " › chat   activity   used   knowledge   settings   ◆ 3 ^o
────────────────────────────────────────────────────────────",
    ),
    (
        "The factory's chat",
        80,
        "   factory › chat   activity   used   knowledge   settings     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "The factory page of forge-dev",
        80,
        "   factory   chat › activity   used   knowledge   settings     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "The factory page of forge-dev",
        120,
        "    ◆  waiting             3 │   chat  › activity    used    knowledge    settings
 ›     factory     forge-dev ├──────────────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "The factory's settings",
        60,
        "   chat   activity   used   knowledge › settings   ◆ 3 ^o
────────────────────────────────────────────────────────────",
    ),
    (
        "The factory's settings",
        80,
        "   factory   chat   activity   used   knowledge › settings     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "The factory's settings",
        164,
        "    ◆  waiting             3 │   chat    activity    used    knowledge  › settings",
    ),
    (
        "Without a factory",
        60,
        "   factory  › new    settings
────────────────────────────────────────────────────────────",
    ),
    (
        "Without a factory",
        120,
        " ›     factory               │ › new    settings
                             ├──────────────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "Waiting",
        60,
        "   ◆ 3 waiting
────────────────────────────────────────────────────────────",
    ),
    (
        "Nothing waits",
        60,
        "   shop  › board    chat    about
────────────────────────────────────────────────────────────",
    ),
];
