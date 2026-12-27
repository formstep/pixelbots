//! A bot's question to you (spec §5.5, DESIGN.md's "Question card"): on
//! Waiting, on its card and in a chat, before you answer and as you write an
//! answer of your own.

use super::asks::question;
use super::rows;
use crate::tui::app::App;
use crate::tui::card_page::tests::{BIG, SMALL, ended_twice, resize};
use crate::tui::keys::asks::tests::{settle, show};
use crate::tui::keys::tests::{in_shop, press};
use crate::tui::saying_no::tests::question::answering;
use crate::tui::theme::Theme;
use crate::tui::view::tests::buffer;
use forge_proto::{ApprovalInfo, Ask, QuestionAsk};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App, &'static str);

/// The question asked on #80, changed as `how` says.
fn on_a_card(how: fn(&mut QuestionAsk)) -> App {
    let mut asked = ApprovalInfo {
        channel: Some("#80".into()),
        ..question()
    };
    if let Ask::Question(q) = &mut asked.ask {
        how(q);
    }
    let mut app = ended_twice();
    show(&mut app, vec![asked]);
    app
}

fn on_waiting(how: fn(&mut QuestionAsk)) -> App {
    let mut app = on_a_card(how);
    app.open_waiting();
    settle(&mut app);
    app
}

fn in_a_chat() -> App {
    let mut app = in_shop();
    resize(&mut app, SMALL);
    show(&mut app, vec![question()]);
    app
}

/// Each state, and rows of it at 80×24.
const STATES: &[State] = &[
    (
        "On Waiting",
        || on_waiting(|_| {}),
        "\
       ◆ asks you
       │ Which button goes on the cart page?
       ! This run has read content from outside. Don't answer with a secret.
         1  black, as Apple's guide shows it
         2  white with an outline, as the other buttons
         e  answer in words",
    ),
    (
        "On Waiting, an open question of several lines",
        || {
            on_waiting(|q| {
                q.question = "The cart has two totals.\n\nWhich one is right?".into();
                q.choices.clear();
                q.tainted = false;
            })
        },
        "\
       ◆ asks you
       │ The cart has two totals.
       │
       │ Which one is right?
         e  answer in words",
    ),
    (
        "On Waiting, too long",
        || on_waiting(|q| q.question = "Which button goes on the cart page?\n".repeat(40)),
        " more lines · forge approval show 9
       ! This run has read content from outside. Don't answer with a secret.
         1  black, as Apple's guide shows it",
    ),
    (
        "On Waiting, after e",
        || answering(on_waiting(|_| {}), ""),
        "\
── designer goes on with what you write ────────────────────────────────────────
 ❯ Your answer to designer
────────────────────────────────────────────────────────────────────────────────
   ⏎ send answer   esc back",
    ),
    ("On its card", || on_a_card(|_| {}), "◆ designer asks you"),
    ("In a chat", in_a_chat, "◆ designer asks you"),
    (
        "In a chat, the second picked",
        || {
            let mut app = in_a_chat();
            press(&mut app, KeyCode::Down);
            press(&mut app, KeyCode::Down);
            app
        },
        "› 2  white with an outline, as the other buttons",
    ),
];

#[test]
fn a_question_as_drawn() {
    for (name, state, sketch) in STATES {
        for size in [(60, 20), SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1)).join("\n");
                println!("\n== {name}, {}×{}, {colors}\n\n{shown}", size.0, size.1);
                // Without color a bar beside it says which ask is lit.
                let sketched = size == SMALL && colors == "color";
                let holds = !sketched || shown.contains(sketch);
                assert!(holds, "{name} isn't as sketched:\n{shown}\n\n{sketch}");
            }
        }
    }
}
