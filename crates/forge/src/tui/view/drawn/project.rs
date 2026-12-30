//! A project's page, and what opens from it over the whole width: its chat,
//! what it's about and a card (docs/design/terminal-after-review-screens.md),
//! beside the sketch's rows. To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge a_projects_page_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge what_isnt_where_you_are_as_drawn -- --nocapture --test-threads 1
//! ```

use super::{assert_holds, buffer, rows};
use crate::tui::about::tests::{open, told, used};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::board::BoardMsg;
use crate::tui::drafts::tests::{refused, sent_from_here};
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{press, run, type_text};
use crate::tui::messages::tests::{none_said, page, unread};
use crate::tui::project::tests::{BIG, SMALL, SMALLEST, cards_of, forty, on, read, resize};
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::theme::Theme;
use forge_proto::{ApprovalInfo, LEAD_CHAT, ProjectInfo, RunStatus, RunSummary};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

const STATES: &[State] = &[
    ("Forty cards, the keys out of the page", || {
        let mut app = said();
        press(&mut app, KeyCode::Esc);
        app
    }),
    ("Forty cards, the keys in the page", said),
    ("Forty cards, a card lit", || {
        let mut app = said();
        asks(&mut app, "#85");
        on(&mut app, 85);
        app
    }),
    ("Forty cards, at a column's end", || {
        let mut app = said();
        on(&mut app, 79);
        press(&mut app, KeyCode::End);
        app
    }),
    ("Something asks in its chat", || {
        let mut app = said();
        asks(&mut app, "shop");
        app
    }),
    ("Its columns named by the project", || {
        let mut app = said();
        let prospects = crate::tui::view::project::tests::prospects();
        app.update(Msg::Board(BoardMsg::Loaded(prospects)));
        app
    }),
    ("A card, opened", || {
        let mut app = said();
        read(&mut app, 83);
        app
    }),
    ("Writing on a card", || {
        let mut app = said();
        read(&mut app, 83);
        press(&mut app, KeyCode::Tab);
        app
    }),
    ("A card that asks, opened", || {
        let mut app = said();
        read(&mut app, 85);
        asks(&mut app, "#85");
        app
    }),
    ("Its chat", || {
        let mut app = said();
        app.go_to_chat("shop", Focus::Typing);
        app
    }),
    ("What it's about", || {
        let mut app = said();
        open(&mut app);
        told(&mut app, Ok(used(&[326_000, 84_000])));
        app
    }),
    ("No cards", || {
        let mut app = in_csv_export();
        cards_of(&mut app, "csv-export", Vec::new());
        none_said(&mut app, "csv-export");
        app
    }),
    ("Loading", in_csv_export),
    ("Failed", || {
        let mut app = in_csv_export();
        let why = "the database is busy";
        app.update(Msg::Board(BoardMsg::Failed(why.into())));
        unread(&mut app, "csv-export", why);
        app
    }),
    ("What was said on a card failed", || {
        let mut app = said();
        read(&mut app, 83);
        unread(&mut app, "#83", "the database is busy");
        app
    }),
    ("Forge off, a card lit", || {
        let mut app = said();
        on(&mut app, 83);
        app.update(Msg::Disconnected);
        app
    }),
    ("Forge off", || {
        let mut app = in_csv_export();
        app.update(Msg::Disconnected);
        app
    }),
    ("The open card is gone", || {
        let mut app = said();
        read(&mut app, 83);
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "Keep the comma");
        let mut cards = app.board.info.clone().expect("its board").cards;
        cards.retain(|card| card.number != 83);
        cards_of(&mut app, "shop", cards);
        app
    }),
];

/// What's said where you are of a message or a card that's elsewhere.
const ELSEWHERE: &[State] = &[
    ("Not sent, from the knowledge", || {
        let mut app = said();
        app.show(Screen::Knowledge, Focus::Within);
        not_sent(app)
    }),
    ("Not sent, from its page", || {
        let mut app = said();
        press(&mut app, KeyCode::Esc);
        not_sent(app)
    }),
    ("Not sent, on a card", || {
        let mut app = said();
        read(&mut app, 83);
        not_sent(app)
    }),
    ("A card that can't be opened from what waits", || {
        let mut app = said();
        cards_of(&mut app, "shop", Vec::new());
        app.update(Msg::History {
            channel: LEAD_CHAT.into(),
            page: page(LEAD_CHAT, 60, None),
        });
        app.go_to_chat(LEAD_CHAT, Focus::Navigating);
        app.scroll_chat(-20);
        app.update(Msg::Asks(vec![command("#80")]));
        app.open_waiting();
        settle(&mut app);
        press(&mut app, KeyCode::Enter);
        app
    }),
];

/// `shop` with its forty cards, what it's about, and what was said there.
pub(super) fn said() -> App {
    let mut app = forty();
    let ids = ["developer", "designer", "qa", "reviewer", "ios-developer"];
    let about = "What belongs to no feature: small fixes, and the upkeep of the shop \
                 itself.\n\nPrices are kept in the smallest coin, never as decimals.\nA receipt \
                 that was printed never changes.";
    app.update(listed(vec![
        project("csv-export", &ids),
        ProjectInfo {
            about: about.into(),
            ..shop(&ids)
        },
    ]));
    none_said(&mut app, "shop");
    let said = [
        ("you", "you", "Excel here needs semicolons, not commas."),
        (
            "lead",
            "bot",
            "Semicolons are on #83 now, and #88 waits for it.",
        ),
    ];
    for (seq, (author, kind, text)) in (1..).zip(said) {
        app.update(posted(seq, &message(seq, "shop", author, kind, text)));
    }
    app.update(Msg::Runs(at_work()));
    app
}

/// The runs of the two cards that are worked on.
fn at_work() -> Vec<RunSummary> {
    let on = |id, card, bot: &str| RunSummary {
        bot: bot.into(),
        ..run(id, card, RunStatus::Running)
    };
    vec![on(2, "#83", "developer"), on(3, "#86", "ios-developer")]
}

fn in_csv_export() -> App {
    let mut app = forty();
    app.go_to_project("csv-export");
    app
}

fn command(chat: &str) -> ApprovalInfo {
    let command = "cargo test --workspace --locked";
    let mut asked = ask(7, chat, command, &["cargo test …"]);
    asked.requested_by = "qa".into();
    asked
}

/// qa asks in `chat` to run a command.
fn asks(app: &mut App, chat: &str) {
    let mut runs = at_work();
    runs.push(run(1, chat, RunStatus::Waiting));
    app.update(Msg::Runs(runs));
    app.update(Msg::Asks(vec![command(chat)]));
    settle(app);
}

/// `app` once a message from its prompt wasn't sent, while you write
/// another there: `esc` would leave a card.
fn not_sent(mut app: App) -> App {
    let message = sent_from_here(&mut app, "Keep the comma");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "And the quotes");
    refused(&mut app, message);
    app
}

#[test]
fn a_projects_page_as_drawn() {
    as_drawn(STATES);
}

#[test]
fn what_isnt_where_you_are_as_drawn() {
    as_drawn(ELSEWHERE);
}

#[test]
fn every_sketch_is_of_a_state() {
    for (sketched, ..) in SKETCHES {
        let mut states = STATES.iter().chain(ELSEWHERE);
        assert!(states.any(|(name, _)| name == sketched), "{sketched}");
    }
}

/// Print each state in every size, and hold it to its sketches.
fn as_drawn(states: &[State]) {
    for (name, state) in states {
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

/// The sketch's rows of a state, in a terminal this wide.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "Forty cards, the keys out of the page",
        80,
        "   shop  › board    chat    about
────────────────────────────────────────────────────────────────────────────────
   ‹ backlog 11                                                     done 21 ›
   ready 3                    in progress 4              review 1
   #88 Tax rates for 2026   › #83 Semicolons, not        #80 Refund a part of
   ▚▄▞ waits for #83              commas                     an order
   #90 Unpair a lost phone    ▚▄▞ ● working              ▚▀▞ ◆ finished
   ▙█▟ waits for #86          #84 Retry a failed
   #91 Faster search              payment
   ▚▄▞ waits for #83          ▚▄▞ × failed
                              #85 Check the file in
                                  Excel
                              ▞▀▚ ◆ asks you
                              #86 Pair on the same
                                  network
                              ▙█▟ ● working




────────────────────────────────────────────────────────────────────────────────
 ❯ Write to shop · @ a bot · / commands
────────────────────────────────────────────────────────────────────────────────
   esc projects and bots   ←/→ view   ⏎ cards   tab ask         ● Forge is on",
    ),
    (
        "Forty cards, a card lit",
        60,
        "   shop  › board    chat    about          ◆ 1 waiting ^o
────────────────────────────────────────────────────────────
   ‹ backlog 11 · ready 3                       done 21 ›
   in progress 4                 review 1
   #83 Semicolons, not commas    #80 Refund a part of an
   ▚▄▞ ● working                     order
   #84 Retry a failed payment    ▚▀▞ ◆ finished
   ▚▄▞ × failed
 › #85 Check the file in
       Excel
   ▞▀▚ ◆ asks you
   #86 Pair on the same
       network
   ▙█▟ ● working


────────────────────────────────────────────────────────────
 ❯ Write to shop about #85 · @ a bot
────────────────────────────────────────────────────────────
   ↑/↓ card   ←/→ column   ⏎ open   esc back         ● on",
    ),
    (
        "Forty cards, a card lit",
        164,
        " › shop                      │   backlog 11                 ready 3                    in progress 4              review 1                   done 21
   csv-export                │
                             │   #97 Gift cards             #88 Tax rates for 2026     #83 Semicolons, not        #80 Refund a part of an    #79 Paginate GET
   bots                      │   ▜█▛ designer               ▚▄▞ waits for #83              commas                     order                      /orders
   ▟█▙ lead                  │                                                         ▚▄▞ ● working              ▚▀▞ ◆ finished             ▚▄▞ developer
   ▚▄▞ developer             │   #98 Dark mode for the      #90 Unpair a lost phone
   ▞▀▚ qa                    │       till                   ▙█▟ waits for #86          #84 Retry a failed                                    #78 Export endpoint
   ▚▀▞ reviewer              │   ▜█▛ designer                                              payment                                           ▚▄▞ developer
   ▜█▛ designer              │                              #91 Faster search          ▚▄▞ × failed
   ▙█▟ ios-developer         │   #99 Print a receipt        ▚▄▞ waits for #83                                                                #77 Search by customer
                             │       twice                                           › #85 Check the file in                                 ▞▀▚ qa",
    ),
    (
        "Forty cards, a card lit",
        164,
        "   ↑/↓ card   ←/→ column   ⏎ open   tab ask   esc projects and bots                                                                                 ● Forge is on",
    ),
    (
        "A card that asks, opened",
        80,
        "       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for qa, on this Mac
       4  always allow, and share with the team · proposes qa's bot.toml
       n  deny · say why if you like
       e  edit the command first
────────────────────────────────────────────────────────────────────────────────
 ❯ Write to qa: it reads it when its run ends · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   1–4 allow   n deny   e edit   tab write   esc back         ● on",
    ),
    (
        "Its chat",
        80,
        "     ▌ you
     ▌ Excel here needs semicolons, not commas.

   ▟█▙ lead
     │ Semicolons are on #83 now, and #88 waits for it.
────────────────────────────────────────────────────────────────────────────────
 ❯ Write to shop · @ a bot · / commands",
    ),
    (
        "What it's about",
        80,
        "   shop    board    chat  › about
────────────────────────────────────────────────────────────────────────────────
   folder   /code/shop
   main     work that names no project comes here
   bots     ▟█▙ lead   ▚▄▞ developer   ▜█▛ designer   ▞▀▚ qa   ▚▀▞ reviewer
            ▙█▟ ios-developer
   used     84k tokens today · 410k this week

   What belongs to no feature: small fixes, and the upkeep of the shop
   itself.

   Prices are kept in the smallest coin, never as decimals.
   A receipt that was printed never changes.",
    ),
    (
        "What it's about",
        80,
        " ❯ Write to shop to change this · @ a bot
────────────────────────────────────────────────────────────────────────────────
   tab ask   esc back                                           ● Forge is on",
    ),
    (
        "No cards",
        80,
        " ❯ Write to csv-export for a first card",
    ),
    (
        "Not sent, from the knowledge",
        60,
        "── × not sent, it's in the factory's chat: can't reach f… ──
 ❯ And the quotes",
    ),
    (
        "Not sent, from the knowledge",
        80,
        "── × not sent, it's in the factory's chat: can't reach forged ──────────────────
 ❯ And the quotes",
    ),
    (
        "Not sent, from its page",
        60,
        "── × not sent, it's in shop's chat: can't reach fo… ─ #83 ──
 ❯ And the quotes",
    ),
    (
        "Not sent, from its page",
        80,
        "── × not sent, it's in shop's chat: can't reach forged ────────────────── #83 ──
 ❯ And the quotes",
    ),
    (
        "Not sent, on a card",
        80,
        "   #83 Semicolons, not commas
   in progress · ▚▄▞ developer · then #88, #91 start

   Excel in German and Norwegian opens a CSV with commas as one column. Shops
   there need semicolons; the others keep their commas.

   ──────────────────────────────────────────────────────────────────────────

   ▚▄▞ developer
     │ I'll start with the writer.

       forge 01:00 · can't reach forged. You wrote: Keep the comma",
    ),
];
