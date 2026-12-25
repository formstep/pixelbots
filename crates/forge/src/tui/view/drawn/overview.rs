//! The page of all projects (docs/design/project-page-screens.md, part 2),
//! beside the sketch's rows. To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_overview_as_drawn -- --nocapture --test-threads 1
//! ```

use super::projects::{fifteen, on, open, three};
use super::{assert_holds, buffer, rows};
use crate::tui::app::{App, Focus, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::keys::tests::{press, type_text};
use crate::tui::projects::tests::{listed, project};
use crate::tui::tabs::Tab;
use crate::tui::theme::Theme;
use crate::tui::view::tests::bot;
use forge_proto::{BoardSummary, BotStatus, CardColumn, ColumnCount, ProjectInfo};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

/// The smallest window, the usual one, and one with room to say more.
const SIZES: [(u16, u16); 3] = [(60, 20), (80, 24), (120, 40)];

const STATES: &[State] = &[
    ("Four projects", four),
    ("Its quiet ones lit", || {
        let mut app = four();
        press(&mut app, KeyCode::End);
        app
    }),
    ("Its quiet ones listed", || {
        let mut app = four();
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Down);
        app
    }),
    ("Under it a message", || {
        let mut app = four();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "what is left of all this?");
        app
    }),
    ("Fifteen projects", many),
    ("Fifteen projects, the last one lit", || {
        let mut app = many();
        for _ in 0..14 {
            press(&mut app, KeyCode::Down);
        }
        app
    }),
    ("No project yet", || {
        let mut app = three();
        app.update(listed(Vec::new()));
        on_page(app)
    }),
];

fn on_page(mut app: App) -> App {
    app.go_to_tab(Tab::Projects, Focus::Within);
    app
}

/// Its projects as forged sends them: they're shown the newest first.
fn oldest_first(app: &App) -> Vec<ProjectInfo> {
    app.projects.list.iter().rev().cloned().collect()
}

/// Noon UTC on 18 December 2026.
const LAST: i64 = 1_797_595_200_000;

/// The three projects, with what they're about and their cards: `shop` has
/// a bot on one of them, `ios-pairing` asks you. The fourth has no card and
/// no bot of its own yet.
fn four() -> App {
    let mut app = three();
    let mut all = oldest_first(&app);
    for project in all.iter_mut().filter(|project| !project.quiet) {
        project.last_at_ms = LAST;
        if project.name == "shop" {
            project.about = "The web shop, and what belongs to no other project.".into();
        }
    }
    all.push(open(
        0,
        ProjectInfo {
            about: "Accountants get a month's VAT as one file.".into(),
            last_at_ms: LAST - 86_400_000,
            ..project("tax-reports", &[])
        },
    ));
    app.update(Msg::Projects(Ok(all)));
    let mut bots = app.bots.clone();
    bots.retain(|bot| bot.id != "reviewer");
    bots.push(on("reviewer", BotStatus::Running, 61));
    bots.push(bot("retro-bot", BotStatus::Idle, None));
    app.update(Msg::Bots(bots));
    app.update(Msg::Board(BoardMsg::Boards(vec![
        board("shop", [5, 1, 1, 1, 24], &[61, 102, 103]),
        board("csv-export", [0, 1, 2, 0, 1], &[80, 82, 83, 84]),
        board("ios-pairing", [1, 1, 1, 0, 1], &[88, 91, 92]),
        board("tax-reports", [0; 5], &[]),
    ])));
    on_page(app)
}

/// Fifteen projects, `refunds` lit, each with a line and three cards.
fn many() -> App {
    let mut app = fifteen("refunds");
    let mut all = oldest_first(&app);
    for project in all.iter_mut().filter(|project| !project.quiet) {
        project.about = format!("What {} is about, in a line.", project.name);
    }
    let names = all.iter().filter(|project| !project.quiet);
    let boards = names.map(|project| match project.name.as_str() {
        "refunds" => board("refunds", [1, 0, 1, 0, 0], &[61]),
        name => board(name, [3, 0, 0, 0, 0], &[]),
    });
    let boards = boards.collect();
    app.update(Msg::Projects(Ok(all)));
    app.update(Msg::Board(BoardMsg::Boards(boards)));
    on_page(app)
}

/// The board of `project`, with this many cards in each column and those
/// with `numbers` on it.
fn board(project: &str, cards: [u64; 5], numbers: &[u64]) -> BoardSummary {
    let columns = CardColumn::ALL.iter().map(|column| (*column).into());
    let cards = columns.zip(cards);
    BoardSummary {
        project: project.into(),
        cards: cards
            .map(|(column, cards)| ColumnCount { column, cards })
            .collect(),
        numbers: numbers.to_vec(),
    }
}

/// Each state's screen at each size, with color and without, and the
/// sketch's rows of it.
#[test]
fn the_overview_as_drawn() {
    for (name, state) in STATES {
        for (width, height) in SIZES {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                app.update(Msg::Resized { width, height });
                let shown = rows(&buffer(&app, &t, width, height));
                println!("\n== {name}, {width}×{height}, {colors}\n");
                println!("{}", shown.join("\n"));
                let of_this = SKETCHES.iter().filter(|sketch| sketch.0 == *name);
                for (_, _, sketch) in of_this.filter(|sketch| sketch.1 == width) {
                    assert_holds(&shown, sketch, name);
                }
            }
        }
    }
    for (sketched, _, _) in SKETCHES {
        assert!(
            STATES.iter().any(|(name, _)| name == sketched),
            "{sketched}"
        );
    }
}

/// The sketch's rows of a state, at one of the widths.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "Four projects",
        60,
        "   ✹ Travis projects board files factory settings     ◆ 0
────────────━━━━━━━━────────────────────────────────────────
 › shop
   The web shop, and what belongs to no other project.
   backlog 5 · ready 1 · in progress 1 · review 1

   tax-reports
   Accountants get a month's VAT as one file.
   no cards yet                                no bot yet

   csv-export
   Customers can export their orders as CSV, so that the…
   ready 1 · in progress 2 · done 1    ✢ developer on #83

   ↓ 1 more   asks you
   12 quiet
────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────
   ↑/↓ project   ⏎ open   b columns   tab ask        ● on",
    ),
    (
        "Four projects",
        80,
        "   forge   ✹ Travis  projects  board  files  factory  settings    ◆ 0 waiting
─────────────────────━━━━━━━━───────────────────────────────────────────────────
 › shop
   The web shop, and what belongs to no other project.
   backlog 5 · ready 1 · in progress 1 · review 1           ✢ reviewer on #61

   tax-reports
   Accountants get a month's VAT as one file.
   no cards yet                                                    no bot yet

   csv-export
   Customers can export their orders as CSV, so that their bookkeeping opens…
   ready 1 · in progress 2 · done 1                        ✢ developer on #83

   ios-pairing                                                     ◆ asks you
   The iPhone app pairs over the same network.
   backlog 1 · ready 1 · in progress 1 · done 1        ✢ ios-developer on #91

   12 quiet

────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ project   ⏎ open   b columns   tab ask   ←/→ screens     ● Forge is on",
    ),
    (
        "Four projects",
        120,
        " › shop
   The web shop, and what belongs to no other project.
   backlog 5 · ready 1 · in progress 1 · review 1 · done 24                  ✢ reviewer on #61 · dec 18",
    ),
    (
        "Its quiet ones listed",
        80,
        "   12 quiet
 › csv-import                                                          dec 18
   checkout-retry                                                      dec 17
   new-shop-page                                                       dec 16
   order-search                                                        dec 15
   ↑ 1 more · ↓ 8 more",
    ),
    (
        "Under it a message",
        80,
        "   what is left of all this?
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc back to the page   @ ask a bot                  ● Forge is on",
    ),
    (
        "Fifteen projects",
        80,
        "
   ↓ 11 more   asks you
   12 quiet
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "Fifteen projects, the last one lit",
        80,
        "
   ↑ 11 more   asks you
 › 12 quiet
────────────────────────────────────────────────────────────────────────────────",
    ),
    ("No project yet", 80, "   no projects yet"),
];
