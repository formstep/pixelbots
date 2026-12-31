//! A new bot a bot proposes, in a plan and by itself, and new instructions
//! for one there is (spec §8.4; parts 3 and 4 of
//! docs/design/travis-first-screens.md). Before them `/new-bot`, which asks
//! for one.

use super::plan::{Size, State, as_drawn, read_to_the_end};
use crate::tui::app::{App, Focus};
use crate::tui::keys::tests::{press, type_text};
use crate::tui::plan::tests::bot::{docs, new_bot_ask, plan_with, retold, retold_ask};
use crate::tui::plan::tests::{in_chat, in_waiting, plan_ask};
use crate::tui::view;
use forge_proto::{BotChangeAsk, LEAD_CHAT, NewBot};
use ratatui::crossterm::event::KeyCode;

/// The factory's chat, with `/new-b` typed, and entered or not.
fn the_command(enter: bool) -> App {
    let mut app = view::tests::app();
    app.go_to_chat(LEAD_CHAT, Focus::Typing);
    type_text(&mut app, "/new-b");
    if enter {
        press(&mut app, KeyCode::Enter);
    }
    app
}

fn with_docs(size: Size) -> App {
    in_waiting(plan_ask(31, plan_with(vec![docs()])), size)
}

fn with_two(size: Size) -> App {
    let ops = NewBot {
        id: "ops".into(),
        name: "Watcher".into(),
        job: "Watches the shop".into(),
        may: "read your files and their history, comment on cards".into(),
        asks: "before it makes a card, runs a command or does anything else".into(),
        never: Some("changes or deletes a file, commits or pushes".into()),
        instructions: "Look at the shop's log each morning.".into(),
    };
    in_waiting(plan_ask(31, plan_with(vec![docs(), ops])), size)
}

fn asked_anew(changed: bool) -> BotChangeAsk {
    BotChangeAsk {
        again: !changed,
        changed,
        ..retold(0)
    }
}

const STATES: &[State] = &[
    ("The command", |_| the_command(false), "/new-bot"),
    ("The command, entered", |_| the_command(true), " ❯ /new-bot"),
    ("A plan with a new bot", with_docs, ""),
    (
        "A plan with a new bot, at its end",
        |size| read_to_the_end(with_docs(size)),
        "",
    ),
    ("A plan with two new bots", with_two, ""),
    (
        "A plan with two new bots, at its end",
        |size| read_to_the_end(with_two(size)),
        "",
    ),
    (
        "A new bot",
        |size| in_waiting(new_bot_ask(docs(), None), size),
        "",
    ),
    (
        "A new bot, in a project's chat",
        |size| in_chat(new_bot_ask(docs(), None), size),
        "",
    ),
    (
        "A new bot that can't be made any more",
        |size| {
            let why = "there's a bot called `docs` already";
            in_waiting(new_bot_ask(docs(), Some(why)), size)
        },
        "",
    ),
    (
        "New instructions",
        |size| in_waiting(retold_ask(retold(0)), size),
        "",
    ),
    (
        "New instructions, asked anew",
        |size| in_waiting(retold_ask(asked_anew(false)), size),
        "",
    ),
    (
        "New instructions for a bot whose changed since",
        |size| in_waiting(retold_ask(asked_anew(true)), size),
        "",
    ),
];

#[test]
fn a_new_bot_as_drawn() {
    as_drawn(STATES);
}
