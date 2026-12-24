//! Your `@all` on the prompt's rule (spec §6.2): what you confirm in the
//! chat, and what's said after one sent from a page.

use super::prompts::{sent_as, with_lead};
use super::*;
use crate::tui::composer::Posted;
use crate::tui::keys::tests::{confirm, type_text};
use crate::tui::view::tests::bot;
use forge_proto::BotStatus;

const TEAM: [&str; 13] = [
    "lead",
    "developer",
    "qa",
    "reviewer",
    "designer",
    "domain-expert",
    "ios-designer",
    "ios-developer",
    "retro-bot",
    "ops",
    "docs",
    "release",
    "support",
];

/// `#all` with 13 bots, where you're about to send `text`.
fn asking_everyone(text: &str) -> App {
    let mut app = app();
    let bots = TEAM.map(|id| bot(id, BotStatus::Idle, None));
    app.update(Msg::Bots(bots.to_vec()));
    type_text(&mut app, text);
    confirm(&mut app, &TEAM);
    app
}

/// The board after an `@all` that also started `bots`.
fn asked_from_the_board(bots: &[&str]) -> App {
    let mut page = with_lead(app());
    page.update(Msg::Board(BoardMsg::Loaded(board())));
    page.show(Screen::Board, Focus::Within);
    let ids = |of: &[&str]| of.iter().map(ToString::to_string).collect();
    let posted = Posted {
        bots: ids(bots),
        asked: ids(&TEAM[bots.len()..]),
        unknown: Vec::new(),
    };
    sent_as(page, "@all how is it going?", Ok(posted))
}

#[test]
fn a_roll_call_as_drawn() {
    let detailed = detailed(asking_everyone("@all @developer fix the build"));
    let screens = vec![
        (
            "@all",
            asking_everyone("@all how is it going?"),
            "asks all 13: they only read",
        ),
        (
            "@all @developer",
            asking_everyone("@all @developer fix the build"),
            "starts developer · asks 12 more: they only read",
        ),
        (
            "@all @developer, details on",
            detailed,
            "asks 12 more: they only read",
        ),
        (
            "@all, sent from the board",
            asked_from_the_board(&[]),
            "asked all 13 · any answers are in #all",
        ),
        (
            "@all and a bot, sent from the board",
            asked_from_the_board(&["lead"]),
            "is on it · asked 12 more · any answers are in #all",
        ),
    ];
    for (name, app, says) in screens {
        for (width, height) in [(80, 24), (108, 38), (164, 44)] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let text = rows(&buffer(&app, &t, width, height)).join("\n");
                println!("\n== {name}, {width}×{height}, {colors}\n{text}");
                assert!(text.contains(says), "{name} at {width}×{height}:\n{text}");
            }
        }
    }
}
