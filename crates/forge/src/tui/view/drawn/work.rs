//! A bot's page in the states docs/design/sidebar-screens.md says of it and
//! doesn't draw ("A bot's work"; the one it draws is `sidebar`'s to hold). To
//! print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge a_bots_page_as_drawn -- --nocapture --test-threads 1
//! ```

use super::sidebar::acme::{acme, board};
use super::sidebar::print;
use crate::tui::app::{App, Msg};
use crate::tui::board::tests::{arrives, running};
use crate::tui::keys::tests::{press, run};
use crate::tui::places::View;
use crate::tui::project::tests::{BIG, SMALL, SMALLEST};
use crate::tui::stands;
use crate::tui::work::tests::answers;
use forge_proto::{ALL, Actor, CardColumn, LEAD_CHAT, RunStatus, RunSummary, WaitReason};
use ratatui::crossterm::event::KeyCode;

const SIZES: [(u16, u16); 4] = [SMALLEST, SMALL, (120, 40), BIG];

/// A state by its name, and rows of it, without the blanks between their
/// words, that every size has.
type State = (&'static str, fn() -> App, &'static [&'static str]);

/// `bot`'s page, the keys in it.
fn page_of(bot: &str) -> App {
    let mut app = acme();
    app.go_to_bot(bot, View::Work);
    arrives(&mut app, board(ALL));
    app
}

/// developer's page with `runs` too.
fn with(runs: Vec<RunSummary>) -> App {
    let mut app = page_of("developer");
    let all = runs.into_iter().chain(app.runs.clone());
    let all = all.collect();
    app.update(Msg::Runs(all));
    app
}

/// developer's run `number` in `chat`, which said `said`.
fn talks(number: u64, chat: &str, status: RunStatus, said: &str) -> RunSummary {
    RunSummary {
        bot: "developer".into(),
        said: Some(said.into()),
        ..run(number, chat, status)
    }
}

/// developer asks on #83, and #84 is finished.
fn stopped() -> App {
    let mut app = page_of("developer");
    let mut cards = board(ALL);
    for card in &mut cards.cards {
        let (column, status) = match card.number {
            83 => (CardColumn::InProgress, RunStatus::Waiting),
            84 => (CardColumn::Review, RunStatus::Completed),
            _ => continue,
        };
        card.column = column;
        *card = running(card.clone(), card.number, status);
        let run = app.runs.iter_mut().find(|run| run.number == card.number);
        stands::now(run.expect("its run"), status, None);
    }
    arrives(&mut app, cards);
    app
}

const STATES: &[State] = &[
    (
        "It answers on somebody else's card",
        || {
            with(vec![RunSummary {
                said: Some("The file opens in Excel 2016 too.".into()),
                ..answers(120, 85, RunStatus::Running)
            }])
        },
        &[
            "#85 Check the file in Excel ● working",
            "│ The file opens in Excel 2016 too.",
        ],
    ),
    (
        "It answers on a card that isn't loaded",
        || {
            let mut app = page_of("developer");
            app.update(Msg::Runs(vec![answers(120, 300, RunStatus::Running)]));
            app
        },
        &["#300 ● working"],
    ),
    (
        "At work without a card",
        || {
            let mut app = page_of("developer");
            let nightly = RunSummary {
                routine: Some("nightly-e2e".into()),
                ..talks(121, "shop", RunStatus::Interrupted, "Half are done.")
            };
            let chat = talks(122, LEAD_CHAT, RunStatus::Running, "I look why it's red.");
            app.update(Msg::Runs(vec![chat, nightly]));
            app
        },
        &["nightly-e2e ■ interrupted", "│ Half are done."],
    ),
    (
        "Stopped at the limit without a card",
        || {
            let at_limit = |number, why| {
                let mut run = talks(number, LEAD_CHAT, RunStatus::Waiting, "Half are done.");
                stands::now(&mut run, RunStatus::Waiting, Some(why));
                run
            };
            let mut app = page_of("developer");
            app.update(Msg::Runs(vec![
                at_limit(123, WaitReason::Provider),
                at_limit(122, WaitReason::GoOn),
            ]));
            // Its cards would leave them no room in a small window.
            let mut cards = board(ALL);
            let developer = Some(Actor::Bot("developer".into()));
            cards.cards.retain(|card| card.assignee != developer);
            arrives(&mut app, cards);
            app
        },
        &["chat waits for Claude", "chat ◆ can go on"],
    ),
    (
        "One asks you, one is finished",
        stopped,
        &[
            "#83 Semicolons, not commas ◆ asks you",
            "#84 Retry a failed payment ◆ finished",
        ],
    ),
    (
        "A page that doesn't fit, on its last row",
        || {
            let mut app = page_of("developer");
            press(&mut app, KeyCode::End);
            press(&mut app, KeyCode::Up);
            press(&mut app, KeyCode::Enter);
            press(&mut app, KeyCode::End);
            app
        },
        &["#41 A second address waits for #40"],
    ),
    (
        "Nothing yet",
        || {
            let mut app = page_of("reviewer");
            let mut cards = board(ALL);
            let reviewer = Some(Actor::Bot("reviewer".into()));
            cards.cards.retain(|card| card.assignee != reviewer);
            arrives(&mut app, cards);
            app
        },
        &["What reviewer works on stands here."],
    ),
    (
        "Forge stopped before it was loaded",
        || {
            let mut app = page_of("developer");
            app.board.info = None;
            app.update(Msg::Disconnected);
            app
        },
        &["Forge stopped, and is starting again."],
    ),
    (
        "At work without a card, and no cards read",
        || {
            let mut app = page_of("developer");
            let chat = talks(122, LEAD_CHAT, RunStatus::Running, "I look why it's red.");
            app.update(Msg::Runs(vec![chat]));
            app.board.info = None;
            app.update(Msg::Disconnected);
            app
        },
        &["chat ● working", "Forge stopped, and is starting again."],
    ),
    (
        "The bot was removed while its page was open",
        || {
            let mut app = page_of("developer");
            let rest = app.bots.iter().filter(|bot| bot.id != "developer");
            let rest = rest.cloned().collect();
            app.update(Msg::Bots(rest));
            app
        },
        &["developer isn't there any more"],
    ),
];

/// Only #41 is below: the blank row and the project's name before it are no
/// part of the row above them.
#[test]
fn the_last_row_counts_only_the_cards_below() {
    for shown in print("One is below", &mut stopped(), SMALLEST) {
        let counts: Vec<_> = shown.iter().filter(|row| row.contains(" more")).collect();
        let last = counts.last().expect("a count");
        assert_eq!(last.trim(), "↓ 1 more", "{}", shown.join("\n"));
        assert!(!shown.iter().any(|row| row.contains("#41")));
    }
}

#[test]
fn a_bots_page_as_drawn() {
    for (name, state, has) in STATES {
        for size in SIZES {
            for shown in print(name, &mut state(), size) {
                let words = |row: &String| row.split_whitespace().collect::<Vec<_>>().join(" ");
                let rows: Vec<String> = shown.iter().map(words).collect();
                for says in *has {
                    let there = rows.iter().any(|row| row.contains(says));
                    assert!(there, "{name}, no {says:?}:\n{}", shown.join("\n"));
                }
            }
        }
    }
}
