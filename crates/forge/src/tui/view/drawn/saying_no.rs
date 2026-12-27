//! `n` on an ask that takes words (spec §8.4, DESIGN.md's "Prompt"): the
//! prompt while you write them, wherever the ask is, and what's said when
//! they can't go.

use super::rows;
use crate::tui::app::{App, Msg};
use crate::tui::card_page::tests::{BIG, SMALL, Size, resize};
use crate::tui::keys::asks::tests::settle;
use crate::tui::keys::tests::{press, run, type_text};
use crate::tui::not_done::tests::{done_ask, waiting};
use crate::tui::saying_no::tests::{
    cut_off, in_a_chat, on_a_card, on_waiting, refused, with_a_draft, written,
};
use crate::tui::theme::Theme;
use crate::tui::view::tests::buffer;
use forge_proto::RunStatus;
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App, &'static str);

const SMALLEST: Size = (60, 20);
const WHY: &str = "the tests write to the real shop: use the test keys";

/// Its ask went as you wrote.
fn gone(mut app: App) -> App {
    app = written(app, WHY);
    app.update(Msg::Asks(Vec::new()));
    app
}

/// You sent it and did `then`, and somebody else had answered before.
fn refused_too_late(app: App, then: fn(&mut App)) -> App {
    let mut app = written(app, WHY);
    let sent = press(&mut app, KeyCode::Enter);
    then(&mut app);
    app.update(Msg::Asks(Vec::new()));
    refused(&mut app, sent, "it was answered already");
    app
}

/// Each state, and rows of it at 80×24, of the last its start.
const STATES: &[State] = &[
    (
        "On Waiting, after n",
        || written(on_waiting(), ""),
        "\
── deny: developer goes on with what you write ─────────────────────────────────
 ❯ Say why, or what to do instead, if you like
────────────────────────────────────────────────────────────────────────────────
   ⏎ deny   esc back",
    ),
    (
        "On Waiting, naming another bot",
        || written(on_waiting(), "@qa has the test keys"),
        "\
── deny: developer goes on, qa isn't started ───────────────────────────────────
 ❯ @qa has the test keys",
    ),
    (
        "On its card, written",
        || written(on_a_card(), WHY),
        "\
── deny: developer goes on with what you write ─────────────────────────────────
 ❯ the tests write to the real shop: use the test keys",
    ),
    (
        "In a chat, written",
        || written(in_a_chat(), WHY),
        "\
── deny: developer goes on with what you write ─────────────────────────────────
 ❯ the tests write to the real shop: use the test keys",
    ),
    (
        "A finished card on Waiting, after n",
        || written(waiting(), ""),
        "\
── not yet: developer works on with what you write ─────────────────────────────
 ❯ What's missing?
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc back",
    ),
    (
        "Its ask is gone",
        || gone(in_a_chat()),
        "\
── × that ask is gone, so nothing is sent ──────────────────────────────────────
 ❯ the tests write to the real shop: use the test keys
────────────────────────────────────────────────────────────────────────────────
   esc back",
    ),
    (
        "Its ask is gone, and you left",
        || {
            let mut app = gone(in_a_chat());
            press(&mut app, KeyCode::Esc);
            app
        },
        "\
Your no to developer wasn't sent: its ask is gone.
         You wrote: the tests write to the real shop: use the test keys",
    ),
    (
        "On Waiting, its ask is gone, and you left",
        || {
            let mut app = gone(on_waiting());
            press(&mut app, KeyCode::Esc);
            app
        },
        "── your words are on #80 ──",
    ),
    (
        "The same, with a draft to who asked",
        || {
            let mut app = gone(with_a_draft(on_waiting()));
            press(&mut app, KeyCode::Esc);
            app
        },
        "── your words and your draft are on #80 ──",
    ),
    (
        "Refused as its ask is gone, on Waiting",
        || refused_too_late(on_waiting(), |_| {}),
        "── × not sent, your words are on #80: its ask is gone ──",
    ),
    (
        "The same, and you had gone to the project's board",
        || {
            refused_too_late(on_waiting(), |app| {
                app.go_to_project("shop");
            })
        },
        "── × not sent, your words are on #80: its ask is gone ──",
    ),
    (
        "Cut off before the answer",
        || cut_off(on_waiting()),
        "── ! your no to developer may not have arrived: forged closed the connection ───",
    ),
    (
        "Cut off, and its ask is gone, on Waiting",
        || {
            let mut app = cut_off(on_waiting());
            app.update(Msg::Asks(Vec::new()));
            app
        },
        "── ! may have arrived, your words are on #80: its ask is gone ──",
    ),
    (
        "The same, in its chat",
        || {
            let mut app = cut_off(in_a_chat());
            app.update(Msg::Asks(Vec::new()));
            app
        },
        "── ! your no to developer may have arrived: its ask is gone ──",
    ),
    (
        "Cut off, and another version of Forge runs",
        || {
            let mut app = cut_off(on_waiting());
            app.update(Msg::AnotherVersion);
            app
        },
        "── ! may not have arrived, your words are on #80: forged closed the connecti… ──",
    ),
    (
        "Cut off, and the card is asked about anew, on Waiting",
        || {
            let mut app = cut_off(waiting());
            app.update(Msg::Asks(vec![done_ask(32)]));
            app
        },
        "── ! may have arrived, your words are on #80: there's a new ask ──",
    ),
    (
        "While a run goes on there",
        || {
            let mut app = in_a_chat();
            app.update(Msg::Runs(vec![run(4, "shop", RunStatus::Waiting)]));
            settle(&mut app);
            written(app, "")
        },
        "   ⏎ deny   ^c stop run   esc back",
    ),
    (
        "Refused",
        || {
            let mut app = written(on_waiting(), WHY);
            let sent = press(&mut app, KeyCode::Enter);
            refused(&mut app, sent, "forged is stopping");
            app
        },
        "\
── × forged is stopping ────────────────────────────────────────────────────────
 ❯ the tests write to the real shop: use the test keys",
    ),
    (
        "Refused, and you had gone on",
        || {
            let mut app = written(on_a_card(), WHY);
            let sent = press(&mut app, KeyCode::Enter);
            press(&mut app, KeyCode::Tab);
            type_text(&mut app, "one more thing");
            refused(&mut app, sent, "forged is stopping");
            app
        },
        "\
── × your no to developer wasn't sent: forged is stopping ──────────────────────
 ❯ one more thing",
    ),
];

#[test]
fn a_no_with_words_as_drawn() {
    for (name, state, sketch) in STATES {
        for size in [SMALLEST, SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1)).join("\n");
                println!("\n== {name}, {}×{}, {colors}\n\n{shown}", size.0, size.1);
                let holds = size != SMALL || shown.contains(sketch);
                assert!(holds, "{name} isn't as sketched:\n{shown}\n\n{sketch}");
            }
        }
    }
}
