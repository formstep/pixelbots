//! A project's files (docs/design/terminal-after-review-screens.md, "Files"):
//! their row on its page, and their list with the text of the lit one, beside
//! the sketch's rows. To print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge a_projects_files_as_drawn -- --nocapture --test-threads 1
//! ```

use super::project::said;
use super::{assert_holds, buffer, rows};
use crate::tui::app::{App, Msg};
use crate::tui::keys::tests::{press, type_text};
use crate::tui::project::At;
use crate::tui::project::tests::{BIG, SMALL, SMALLEST, resize};
use crate::tui::project_files::tests::{NOW, four, listed, open, sends, unlisted, unread};
use crate::tui::theme::Theme;
use forge_proto::FileInfo;
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

/// `pgdn` is pressed once the terminal has its size, as that's how far a page
/// goes.
const READ_ON: &str = "The list, read on";

const STATES: &[State] = &[
    ("The project's page", || with(four())),
    ("The project's page, the row lit", || {
        let mut app = with(four());
        app.go_at(At::Files);
        app
    }),
    ("The project's page, two files with long names", || {
        with(long_names())
    }),
    ("The project's page, files that can't be listed", unlistable),
    ("The list", websites),
    ("The list, with details", || {
        let mut app = websites();
        press(&mut app, KeyCode::Char('v'));
        app
    }),
    (READ_ON, websites),
    ("The list, writing under it", || {
        let mut app = websites();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "Leave out the blogs");
        app
    }),
    ("Another file lit while you write", || {
        let mut app = websites();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "Leave out the blogs");
        app.step_project_file(1);
        sends(&mut app, "# The plan\n\nAsk the likeliest three first.");
        app
    }),
    ("A file that isn't Markdown", || {
        let mut app = opened(four());
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        sends(
            &mut app,
            "site,asked,answer\ntills.example,dec 12,\ncafes.example,dec 14,no\n",
        );
        app
    }),
    ("Long names", || {
        let mut app = opened(long_names());
        sends(&mut app, "Nothing yet.");
        app
    }),
    ("Long names, with details", || {
        let mut app = opened(long_names());
        sends(&mut app, "Nothing yet.");
        press(&mut app, KeyCode::Char('v'));
        app
    }),
    ("Forty files", || {
        let first = four().remove(1);
        let file = |number| FileInfo {
            number,
            name: format!("draft-{number}.md"),
            ..first.clone()
        };
        let mut app = opened((1..=40).map(file).collect());
        sends(&mut app, WEBSITES);
        app
    }),
    ("A text that loads", || {
        let mut app = opened(four());
        app.now_ms += 200;
        app
    }),
    ("A text that can't be read", || {
        let mut app = opened(four());
        unread(&mut app, "the database is busy");
        app
    }),
    ("An empty file", || {
        let mut app = opened(four());
        press(&mut app, KeyCode::Down);
        sends(&mut app, "");
        app
    }),
    ("The lit file is removed", || {
        let mut app = websites();
        listed(&mut app, four().split_off(1));
        sends(&mut app, "# The plan\n\nAsk the likeliest three first.");
        app
    }),
    ("The lit file is removed while you write", || {
        let mut app = websites();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "Leave out the blogs");
        listed(&mut app, four().split_off(1));
        sends(&mut app, "# The plan\n\nAsk the likeliest three first.");
        app
    }),
    ("The last file is removed", || {
        let mut app = websites();
        listed(&mut app, Vec::new());
        app
    }),
    ("The list, files that can't be listed", || {
        let mut app = unlistable();
        open(&mut app);
        app
    }),
    ("The list, Forge off", || {
        let mut app = websites();
        app.update(Msg::Disconnected);
        app
    }),
];

/// `shop` with its forty cards and `files`.
fn with(files: Vec<FileInfo>) -> App {
    let mut app = said();
    app.now_ms = NOW;
    listed(&mut app, files);
    app
}

fn opened(files: Vec<FileInfo>) -> App {
    let mut app = with(files);
    open(&mut app);
    app
}

fn websites() -> App {
    let mut app = opened(four());
    sends(&mut app, WEBSITES);
    app
}

fn unlistable() -> App {
    let mut app = said();
    app.now_ms = NOW;
    unlisted(&mut app, "the database is busy");
    app
}

/// Names of 40 characters, as long as one can be, and a bot's too.
fn long_names() -> Vec<FileInfo> {
    let mut files = four();
    files.truncate(2);
    files[0].name = "websites-that-could-link-to-the-shop1.md".into();
    files[1].name = "what-to-write-to-each-of-these-sites1.md".into();
    for file in &mut files {
        file.newest.by = Some("backlink-researcher".into());
    }
    files
}

/// The sketch's text, with nine sites and what came of asking.
const WEBSITES: &str = "\
# Websites that could link to us

Nine sites, the likeliest first. Checked on December 25.

| Site | Why it fits | Asked |
|---|---|---|
| tills.example | reviews tills | no |
| cafes.example | lists café tools | no |
| bakers.example | a guide for bakers | yes |
| receipts.example | compares receipts | no |
| corner.example | news for shops | yes |
| markets.example | lists market tools | no |
| ledger.example | on bookkeeping | no |
| opening.example | how to open a shop | no |
| counter.example | a weekly letter | no |

Two were asked already: `contacted.csv` says when.";

#[test]
fn a_projects_files_as_drawn() {
    for (name, state) in STATES {
        for size in [SMALLEST, SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                if *name == READ_ON {
                    press(&mut app, KeyCode::PageDown);
                }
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

/// A bot names a file and writes it, maybe with what a website said.
#[test]
fn a_file_is_drawn_without_escapes() {
    for name in ["pl\u{1b}[2Jan.md", "pl\u{1b}[2Jan.csv"] {
        let mut files = four();
        files[0].name = name.into();
        files[0].newest.by = Some("wri\u{1b}[2Jter".into());
        let mut app = with(files);
        let on_its_row = rows(&buffer(&app, &Theme::color(), 80, 24)).join("\n");
        open(&mut app);
        sends(&mut app, "Nine \u{1b}[2Jsites");
        let opened = rows(&buffer(&app, &Theme::color(), 80, 24)).join("\n");
        assert!(opened.contains("Nine sites"), "{opened}");
        for shown in [on_its_row, opened] {
            assert!(shown.contains("! plan."), "{shown}");
            assert!(!shown.contains("[2J"), "{shown}");
        }
    }
}

#[test]
fn every_sketch_is_of_a_state() {
    for (sketched, ..) in SKETCHES {
        assert!(
            STATES.iter().any(|(name, _)| name == sketched),
            "{sketched}"
        );
    }
}

/// The sketch's rows of a state, in a terminal this wide.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "The project's page",
        80,
        "   shop
 › chat     ✹ Travis · Semicolons are on #83 now, and #88 waits for it.
   files    ! websites.md · plan.md · 2 more
   about    What belongs to no feature: small fixes, and the upkeep of the s…",
    ),
    (
        "The project's page",
        60,
        "   files    ! websites.md · plan.md · 2 more",
    ),
    (
        "The project's page",
        164,
        "   files    ! websites.md · plan.md · 2 more",
    ),
    (
        "The list",
        80,
        "   shop · files
 › ! websites.md                                           researcher · today
   plan.md                                                     writer · today
   contacted.csv                                           writer · yesterday
   mail-texts.md                                              writer · dec 22
────────────────────────────────────────────────────────────────────────────────
   ! Written after its run read untrusted content

   Websites that could link to us
   ──────────────────────────────

   Nine sites, the likeliest first. Checked on December 25.
",
    ),
    (
        "Forty files",
        60,
        "   shop · files
 › draft-1.md                              writer · today
   draft-2.md                              writer · today
   draft-3.md                              writer · today
   ↓ 37 more
────────────────────────────────────────────────────────────",
    ),
    (
        "The list",
        80,
        "   Ask Travis about this file · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ file   pgup/pgdn read   tab ask   esc back               ● Forge is on",
    ),
];
