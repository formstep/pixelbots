//! A project's page (docs/design/project-page-screens.md, parts 1 to 4),
//! beside the sketch's rows. To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge a_projects_page_as_drawn -- --nocapture --test-threads 1
//! ```

use super::{assert_holds, buffer, rows};
use crate::tui::app::{App, Focus, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{card, running};
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{press, run, type_text};
use crate::tui::messages::tests::{none_said, unread};
use crate::tui::project::Lit;
use crate::tui::project::tests::{BIG, SMALL, SMALLEST, cards_of, forty, on, resize};
use crate::tui::theme::Theme;
use forge_proto::{CardColumn, RunStatus};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

const STATES: &[State] = &[
    ("Forty cards", || {
        let mut app = forty();
        on(&mut app, 83);
        app
    }),
    ("Forty cards, at the end", || {
        let mut app = forty();
        press(&mut app, KeyCode::End);
        app
    }),
    ("In a card's text", || {
        let mut app = forty();
        on(&mut app, 83);
        press(&mut app, KeyCode::Enter);
        app
    }),
    ("Its prompt", || {
        let mut app = forty();
        press(&mut app, KeyCode::Tab);
        app
    }),
    ("A card asks", asks),
    ("In a card's ask", || {
        let mut app = asks();
        press(&mut app, KeyCode::Enter);
        app
    }),
    ("Four cards", four),
    ("No cards", || {
        let mut app = forty();
        app.go_to_chat("csv-export", Focus::Within);
        cards_of(&mut app, "csv-export", Vec::new());
        none_said(&mut app, "csv-export");
        app
    }),
    ("Loading", || {
        let mut app = forty();
        app.go_to_chat("csv-export", Focus::Within);
        app
    }),
    ("Failed", || {
        let mut app = forty();
        app.go_to_chat("csv-export", Focus::Within);
        let why = "the database is busy";
        app.update(Msg::Board(BoardMsg::Failed(why.into())));
        unread(&mut app, "csv-export", why);
        app
    }),
    ("What was said on a card failed", || {
        let mut app = forty();
        app.light(Lit::Card(83));
        unread(&mut app, "#83", "the database is busy");
        app
    }),
    ("Forge off, a card lit", || {
        let mut app = forty();
        on(&mut app, 83);
        app.update(Msg::Disconnected);
        app
    }),
    ("Forge off", || {
        let mut app = forty();
        app.go_to_chat("csv-export", Focus::Within);
        app.update(Msg::Disconnected);
        app
    }),
    ("The lit card is gone", || {
        let mut app = forty();
        on(&mut app, 83);
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "Keep the comma");
        let mut cards = app.board.info.clone().expect("its board").cards;
        cards.retain(|card| card.number != 83);
        cards_of(&mut app, "shop", cards);
        app
    }),
];

/// `csv-export`'s four cards, two of which ask you.
fn four() -> App {
    use CardColumn::{Done, InProgress, Ready};
    let mut app = forty();
    app.go_to_chat("csv-export", Focus::Within);
    let mut waits = card(63, Ready, "Document the CSV columns");
    (waits.blocked_by, waits.waits_for) = (vec![61], vec![61]);
    let works =
        |number, title| running(card(number, InProgress, title), number, RunStatus::Waiting);
    let mut button = works(62, "Export button");
    button.assignee = Some(forge_proto::Actor::Bot("designer".into()));
    cards_of(
        &mut app,
        "csv-export",
        vec![
            waits,
            works(61, "Export endpoint GET /orders.csv"),
            button,
            card(58, Done, "Paginate GET /orders"),
        ],
    );
    app
}

fn asks() -> App {
    let mut app = four();
    on(&mut app, 61);
    let command = "cargo test --workspace --locked";
    app.update(Msg::Runs(vec![run(1, "#61", RunStatus::Waiting)]));
    app.update(Msg::Asks(vec![ask(7, "#61", command, &["cargo test …"])]));
    settle(&mut app);
    app
}

#[test]
fn a_projects_page_as_drawn() {
    for (name, state) in STATES {
        for size in [SMALLEST, SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
                let of_this = SKETCHES.iter().filter(|sketch| sketch.0 == *name);
                // Without color the list's edge joins the rule under it, and
                // an ask's box has an edge.
                let same = |text: &str| text.replace('┴', "─").replace("│   │ ", "│     ");
                let shown: Vec<String> = shown.iter().map(|row| same(row)).collect();
                for (_, _, sketch) in of_this.filter(|sketch| sketch.1 == size.0) {
                    assert_holds(&shown, &same(sketch), name);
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

/// The sketch's rows of a state, in a terminal this wide. Where they reach
/// over both sides, the text at the right is this fixture's.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "Forty cards",
        60,
        "   shop
   backlog 11
   #97 Gift cards                                     ✺
   #98 Dark mode for the till                         ✺
   #99 Print a receipt twice
   8 more
   ready 3
   #88 Tax rates for 2026                             ✢
   #90 Unpair a lost phone                            ✶
   #91 Faster search                                  ✢
   in progress 4
 › #83 Semicolons, not commas                         ✢ ●
   #84 Retry a failed payment                         ✢ ×
   ↓ 24 more   asks you
────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends
────────────────────────────────────────────────────────────
   ↑/↓ card   ⏎ read   ^c stop   esc projects        ● on",
    ),
    (
        "Forty cards",
        80,
        "   shop                   │   #83 Semicolons, not commas
   backlog 11             │   in progress · ✢ developer · then #88, #91 start
   #97 Gift cards     ✺   │
   #98 Dark mode for… ✺   │   ▌ you 01:00
   #99 Print a recei…     │   ▌ Excel in German and Norwegian opens a CSV
   8 more                 │   ▌ with commas as one column. Shops there need
   ready 3                │   ▌ semicolons; the others keep their commas.
   #88 Tax rates for… ✢   │
   #90 Unpair a lost… ✶   │   ✢ developer 01:00
   #91 Faster search  ✢   │   │ I'll start with the writer.
   in progress 4          │
 › #83 Semicolons, n… ✢ ● │
   #84 Retry a faile… ✢ × │
   #85 Check the fil… ❋ ◆ │
   #86 Pair on the s… ✢ ● │
   review 1               │
   #80 Refund a part… ✽ ◆ │
   ↓ 21 more              │
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "Forty cards",
        80,
        "   ↑/↓ card   ⏎ read   tab write   ^c stop   b columns   esc projects    ● on",
    ),
    (
        "Forty cards",
        120,
        "   ready 3                                    │
   #88 Tax rates for 2026                 ✢   │
   #90 Unpair a lost phone                ✶   │
   #91 Faster search                      ✢   │
                                              │
   in progress 4                              │
 › #83 Semicolons, not commas             ✢ ● │
   #84 Retry a failed payment             ✢ × │
   #85 Check the file in Excel            ❋ ◆ │
   #86 Pair on the same network           ✢ ● │
                                              │
   review 1                                   │
   #80 Refund a part of an order          ✽ ◆ │
                                              │
   done 21                                    │
   #79 Paginate GET /orders               ✢   │
   #78 Export endpoint                    ✢   │
   #77 Search by customer                 ❋   │
   #75 A receipt by mail                  ✢   │
   #74 Pair once, stay paired             ✶   │
   16 more                                    │",
    ),
    (
        "Forty cards, at the end",
        60,
        " › 18 more
   ↑ 14 more
────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────
   ↑/↓ card   ⏎ show them   esc projects             ● on",
    ),
    (
        "Forty cards, at the end",
        80,
        "   ready 3                │
   #88 Tax rates for… ✢   │
   #90 Unpair a lost… ✶   │
   #91 Faster search  ✢   │
   in progress 4          │
   #83 Semicolons, n… ✢ ● │
   #84 Retry a faile… ✢ × │
   #85 Check the fil… ❋ ◆ │
   #86 Pair on the s… ✢ ● │
   review 1               │
   #80 Refund a part… ✽ ◆ │
   done 21                │
   #79 Paginate GET … ✢   │
   #78 Export endpoi… ✢   │
   #77 Search by cus… ❋   │
 › 18 more                │
   ↑ 11 more              │",
    ),
    (
        "A card asks",
        80,
        "                          │   #61 Export endpoint GET /orders.csv
   csv-export             │   in progress · ✢ developer · then #63 starts
                          │
   backlog 0              │   │ I'll start with the writer.
                          │
   ready 1                │     ◆ developer wants to run a command
   #63 Document the … ✢   │     $ cargo test --workspace --locked
                          │     in       /code/shop
   in progress 2          │     reason   check the fix
 › #61 Export endpoi… ✢ ◆ │     as       you, on this Mac
   #62 Export button  ✺ ◆ │       1  allow once
                          │       2  allow for this run · recommended
   review 0               │       3  always allow `cargo test …` for
                          │          developer, on this Mac
   done 1                 │       4  always allow, and share with the team
   #58 Paginate GET … ✢   │          · proposes developer's bot.toml
                          │       n  deny
                          │       e  edit the command first",
    ),
    (
        "A card asks",
        80,
        "   ↑/↓ card   ⏎ answer   tab write   ^c stop   b columns   esc projects  ● on",
    ),
    (
        "In a card's ask",
        80,
        "   ↑/↓ pick   1–4 allow   n deny   e edit command   esc its cards        ● on",
    ),
    (
        "In a card's ask",
        60,
        "       n  deny
       e  edit the command first
────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends
────────────────────────────────────────────────────────────
   ↑/↓ pick   esc its cards                          ● on",
    ),
    (
        "No cards",
        80,
        "                          │
 › csv-export             │     Nothing here yet.
                          │
   backlog 0              │
                          │
   ready 0                │
                          │
   in progress 0          │
                          │
   review 0               │
                          │
   done 0                 │",
    ),
    ("No cards", 80, "   Ask Travis for a card · @ another bot"),
    (
        "Loading",
        80,
        " › csv-export             │     loading what was said…
   loading…               │",
    ),
    (
        "Failed",
        80,
        " › csv-export             │     × what was said didn't load: the database is
   × can't read the       │       busy
     board: the           │
     database is busy     │",
    ),
    (
        "Forge off, a card lit",
        80,
        "   ↑/↓ card   ⏎ read   esc projects          × Forge is off · waiting for it…",
    ),
    (
        "Forge off, a card lit",
        60,
        "   ↑/↓ card   ⏎ read   tab write   esc projects     × off",
    ),
    (
        "Forge off",
        120,
        "   Forge stopped, and is starting again.      │
   The cards come back with it.               │",
    ),
    (
        "The lit card is gone",
        80,
        "── #83 is no longer in shop ────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot",
    ),
];
