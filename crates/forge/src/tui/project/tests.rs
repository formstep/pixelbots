//! Where the keys are on a project's page and what becomes of them, on the
//! forty cards that `view::drawn::project` prints.

use super::*;
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{Msg, Request};
use crate::tui::board::tests::{card, five, running, written_on};
use crate::tui::board::{BoardCall, BoardMsg};
use crate::tui::keys::tests::{press, type_text};
use crate::tui::messages::Place;
use crate::tui::mouse::tests::click_on;
use crate::tui::places::Place as SidebarPlace;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::stands;
use crate::tui::view::tests::{bot, screen};
use forge_proto::{Actor, BoardInfo, BotInfo, BotStatus, CardColumn, CardInfo, RunStatus};
use ratatui::crossterm::event::KeyCode;

pub(crate) const SMALL: (u16, u16) = (80, 24);
pub(crate) const BIG: (u16, u16) = (164, 44);
pub(crate) const SMALLEST: (u16, u16) = (60, 20);

pub(crate) fn resize(app: &mut App, (width, height): (u16, u16)) {
    app.update(Msg::Resized { width, height });
}

/// `card` for the bot `of`, whose run it is if it has one.
fn of(of: &str, mut card: CardInfo) -> CardInfo {
    card.assignee = Some(Actor::Bot(of.into()));
    if let Some(run) = &mut card.run {
        run.bot = of.into();
    }
    card
}

fn after(on: u64, mut card: CardInfo) -> CardInfo {
    (card.blocked_by, card.waits_for) = (vec![on], vec![on]);
    card
}

/// `shop`'s forty cards.
pub(crate) fn forty_cards() -> Vec<CardInfo> {
    use CardColumn::{Backlog, Done, InProgress, Ready, Review};
    let nobodys = |mut card: CardInfo| {
        card.assignee = None;
        card
    };
    let works =
        |number, column, status, title| running(card(number, column, title), number, status);
    let mut semicolons = works(83, InProgress, RunStatus::Running, "Semicolons, not commas");
    semicolons.description = "Excel in German and Norwegian opens a CSV with commas as one \
                              column. Shops there need semicolons; the others keep their commas."
        .into();
    let mut cards = vec![
        of("designer", card(97, Backlog, "Gift cards")),
        of("designer", card(98, Backlog, "Dark mode for the till")),
        nobodys(card(99, Backlog, "Print a receipt twice")),
        card(101, Backlog, "Sort customers by name"),
        nobodys(card(102, Backlog, "A shop in two currencies")),
    ];
    cards.extend((103..=108).map(|n| card(n, Backlog, "An idea")));
    cards.extend([
        after(83, card(88, Ready, "Tax rates for 2026")),
        after(
            86,
            of("ios-developer", card(90, Ready, "Unpair a lost phone")),
        ),
        after(83, card(91, Ready, "Faster search")),
        semicolons,
        works(84, InProgress, RunStatus::Failed, "Retry a failed payment"),
        of(
            "qa",
            works(
                85,
                InProgress,
                RunStatus::Waiting,
                "Check the file in Excel",
            ),
        ),
        of(
            "ios-developer",
            works(
                86,
                InProgress,
                RunStatus::Running,
                "Pair on the same network",
            ),
        ),
        of(
            "reviewer",
            works(
                80,
                Review,
                RunStatus::Completed,
                "Refund a part of an order",
            ),
        ),
    ]);
    // What was done last came last into the column.
    cards.extend((1..=16).map(|n| card(n, Done, "Long done")));
    cards.extend([
        of("ios-developer", card(74, Done, "Pair once, stay paired")),
        card(75, Done, "A receipt by mail"),
        of("qa", card(77, Done, "Search by customer")),
        card(78, Done, "Export endpoint"),
    ]);
    cards.push(card(79, Done, "Paginate GET /orders"));
    cards
}

/// forged sends the board of `name` with these cards.
pub(crate) fn cards_of(app: &mut App, name: &str, cards: Vec<CardInfo>) {
    let its = |card| CardInfo {
        project: name.into(),
        ..card
    };
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: name.into(),
        columns: five(),
        cards: stands::cards(cards.into_iter().map(its).collect()),
    })));
}

fn at_work(id: &str, card: u64) -> BotInfo {
    BotInfo {
        card: Some(card),
        ..bot(id, BotStatus::Running, Some(card))
    }
}

/// The page of `shop` as it opens, with `csv-export` beside it.
pub(crate) fn forty() -> App {
    let mut app = App::default();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    let ids = ["developer", "qa", "reviewer", "designer", "ios-developer"];
    app.update(listed(vec![project("csv-export", &ids), shop(&ids)]));
    let travis = BotInfo {
        name: "Travis".into(),
        ..bot("lead", BotStatus::Idle, None)
    };
    app.update(Msg::Bots(vec![
        travis,
        at_work("developer", 83),
        bot("qa", BotStatus::Idle, None),
        bot("reviewer", BotStatus::Idle, None),
        bot("designer", BotStatus::Idle, None),
        at_work("ios-developer", 86),
    ]));
    app.go_to_project("shop");
    cards_of(&mut app, "shop", forty_cards());
    resize(&mut app, SMALL);
    app
}

/// forged sends `shop`'s board with its cards as `how` leaves them.
fn change(app: &mut App, how: impl FnOnce(&mut Vec<CardInfo>)) {
    let mut cards = app.board.info.clone().expect("its board").cards;
    how(&mut cards);
    cards_of(app, "shop", cards);
}

/// The keys go to card `number` on the page.
pub(crate) fn on(app: &mut App, number: u64) {
    app.show(Screen::Project, Focus::Within);
    app.board.pick(number);
}

/// Card `number` is open, with what was said on it.
pub(crate) fn read(app: &mut App, number: u64) {
    app.open_card(number);
    let said = [("developer", "bot", "I'll start with the writer.")];
    written_on(app, number, &said);
}

#[test]
fn a_project_opens_on_its_board_where_the_work_is() {
    let mut app = forty();
    assert_eq!((app.screen, app.card_at()), (Screen::Project, Some(83)));
    // Up from a column's top card goes nowhere.
    press(&mut app, KeyCode::Right);
    assert_eq!(app.card_at(), Some(80));
    press(&mut app, KeyCode::Up);
    assert_eq!(app.card_at(), Some(80));
}

#[test]
fn every_one_of_forty_cards_is_reached_with_the_arrows() {
    let mut app = forty();
    on(&mut app, 97);
    let mut reached = Vec::new();
    loop {
        let top = app.card_at().expect("a card");
        reached.push(top);
        loop {
            let before = app.card_at();
            press(&mut app, KeyCode::Down);
            if app.card_at() == before {
                break;
            }
            reached.extend(app.card_at());
        }
        on(&mut app, top);
        press(&mut app, KeyCode::Right);
        if app.card_at() == Some(top) {
            break;
        }
    }
    assert_eq!(reached[..3], [97, 98, 99], "in the board's order");
    assert_eq!(reached[19..22], [79, 78, 77], "what was done last, first");
    let mut all: Vec<u64> = forty_cards().iter().map(|card| card.number).collect();
    all.sort_unstable();
    reached.sort_unstable();
    assert_eq!(reached, all, "each once");
}

/// There's nothing for the keys to be on in one.
#[test]
fn an_empty_column_is_passed_by_and_without_cards_the_keys_are_on_none() {
    let mut app = forty();
    change(&mut app, |cards| {
        cards.retain(|card| card.column != CardColumn::Review);
    });
    on(&mut app, 83);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.card_at(), Some(79));
    change(&mut app, Vec::clear);
    assert_eq!(app.card_at(), None);
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert_eq!((app.screen, app.card_at()), (Screen::Project, None));
}

#[test]
fn a_card_that_changes_column_keeps_the_keys_and_stays_open() {
    use CardColumn::{Backlog, Done, Review};
    let mut app = forty();
    let moves = |app: &mut App, to| {
        change(app, |cards| {
            let mut its = cards.iter_mut();
            its.find(|card| card.number == 83).expect("#83").column = to;
        });
    };
    on(&mut app, 83);
    for to in [Done, Review, Backlog] {
        moves(&mut app, to);
        assert_eq!(app.card_at(), Some(83), "{to:?}");
    }
    read(&mut app, 83);
    for focus in [Focus::Within, Focus::Typing] {
        app.put_keys(focus);
        for to in [Done, Review, Backlog] {
            moves(&mut app, to);
            assert_eq!((app.card_page(), app.focus()), (Some(83), focus), "{to:?}");
        }
    }
}

#[test]
fn a_card_that_is_made_above_yours_takes_nothing_from_it() {
    let mut app = forty();
    on(&mut app, 88);
    change(&mut app, |cards| {
        cards.insert(0, card(120, CardColumn::Ready, "Made just now"));
    });
    assert_eq!(app.card_at(), Some(88));
    press(&mut app, KeyCode::Up);
    assert_eq!(app.card_at(), Some(120));
}

#[test]
fn when_your_card_goes_the_keys_are_on_the_one_in_its_place() {
    let mut app = forty();
    let goes = |app: &mut App, number| {
        on(app, number);
        change(app, |cards| cards.retain(|card| card.number != number));
        app.card_at()
    };
    assert_eq!(goes(&mut app, 83), Some(84));
    assert_eq!(goes(&mut app, 86), Some(85), "it was last");
    change(&mut app, |cards| {
        cards.retain(|card| [84, 80].contains(&card.number));
    });
    assert_eq!(goes(&mut app, 80), Some(84), "its column is empty");
    assert_eq!(goes(&mut app, 84), None, "it was the only one");
}

/// What you were typing for the card that left must not be keys on the page.
#[test]
fn the_page_takes_no_key_until_youve_stopped_typing_for_the_card_that_left() {
    let mut app = forty();
    read(&mut app, 83);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "Keep the com");
    change(&mut app, |cards| cards.retain(|card| card.number != 83));
    let on_the_next = (Screen::Project, Some(84), Focus::Within);
    assert_eq!((app.screen, app.card_at(), app.focus()), on_the_next);
    let gone = |app: &App| screen(app, 80, 24).contains("── #83 is no longer in shop ──");
    assert!(gone(&app));

    type_text(&mut app, "mab");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.screen, app.card_at(), app.focus()), on_the_next);
    assert!(gone(&app), "until the page takes a key");
    assert_eq!(app.composer.text(), "");

    app.pages.left_you = Instant::now().checked_sub(CARD_SETTLE);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.card_at(), Some(85));
    assert!(!gone(&app));
}

/// Out of the page the keys stay where they are, and work at once.
#[test]
fn a_card_that_leaves_while_the_keys_are_out_of_the_page_doesnt_pull_them_in() {
    for (size, focus) in [
        ((120, 40), Focus::Navigating),
        (SMALL, Focus::Navigating),
        (SMALL, Focus::Places),
    ] {
        let mut app = forty();
        resize(&mut app, size);
        read(&mut app, 83);
        app.put_keys(focus);
        change(&mut app, |cards| cards.retain(|card| card.number != 83));
        assert_eq!((app.screen, app.focus()), (Screen::Project, focus));
        let before = app.place_lit();
        if app.panes.has_sidebar() || focus == Focus::Places {
            press(&mut app, KeyCode::Down);
            assert_ne!(app.place_lit(), before, "{size:?}");
        }
    }
}

/// On the page you weren't typing: the next key works.
#[test]
fn a_card_that_leaves_under_your_arrows_holds_no_key_back() {
    let mut app = forty();
    on(&mut app, 83);
    change(&mut app, |cards| cards.retain(|card| card.number != 83));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.card_at(), Some(85));
}

/// Each project keeps where the keys were, a card where you were on it, and
/// the chat its own place.
#[test]
fn where_you_were_waits_for_you() {
    let mut app = forty();
    let at = |lines| Place::At { spot: None, lines };
    app.go_to_chat("shop", Focus::Typing);
    app.go_to(at(7));
    read(&mut app, 85);
    app.go_to(at(3));
    press(&mut app, KeyCode::Esc);
    let its = SidebarPlace::Project("shop".into());
    for other in [
        SidebarPlace::Knowledge,
        SidebarPlace::Settings,
        SidebarPlace::Factory,
    ] {
        app.go_to_place(&other, Focus::Within);
        app.go_to_place(&its, Focus::Within);
        assert_eq!((app.screen, app.card_at()), (Screen::Project, Some(85)));
    }
    app.go_to_project("csv-export");
    assert_eq!(app.card_at(), None, "the other has its own");
    app.go_to_project("shop");
    assert_eq!(app.card_at(), Some(85), "before its board is loaded again");
    cards_of(&mut app, "shop", forty_cards());
    assert_eq!(app.card_at(), Some(85));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.place_here(), &at(3));
    app.go_to_chat("shop", Focus::Typing);
    assert_eq!(app.place_here(), &at(7));
}

#[test]
fn enter_asks_for_all_of_the_card() {
    let mut app = forty();
    crate::tui::messages::tests::none_said(&mut app, "shop");
    crate::tui::project_files::tests::listed(&mut app, Vec::new());
    on(&mut app, 83);
    let details = Effect::Request(Request::Board(BoardCall::Open(83)));
    let effects = press(&mut app, KeyCode::Enter);
    assert_eq!(effects, [details, App::read_card(83)]);
}

#[test]
fn a_cards_number_in_the_chat_opens_it_and_esc_leads_to_its_project() {
    let mut app = forty();
    app.go_to_chat("shop", Focus::Typing);
    app.update(posted(
        61,
        &message(61, "shop", "lead", "bot", "I put it on #90."),
    ));
    click_on(&mut app, "#90.");
    assert_eq!((app.card_page(), app.focus()), (Some(90), Focus::Within));
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, app.card_at()), (Screen::Project, Some(90)));
}

/// What a project is about is read on to its end and no further, so that the
/// way back moves at once.
#[test]
fn long_instructions_are_read_on_row_by_row() {
    let mut app = forty();
    for project in &mut app.projects.list {
        let lines: Vec<String> = (1..=40).map(|n| format!("- rule {n}")).collect();
        project.about = lines.join("\n");
    }
    app.show(Screen::About, Focus::Within);
    let shows = |app: &App, words: &str| screen(app, 80, 24).contains(words);
    assert!(shows(&app, "folder") && !shows(&app, "rule 40"));
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Down);
    assert!(shows(&app, "rule 40") && !shows(&app, "folder"));
    let end = screen(&app, 80, 24);
    press(&mut app, KeyCode::Up);
    assert_ne!(screen(&app, 80, 24), end);
    press(&mut app, KeyCode::Home);
    assert!(shows(&app, "folder"));
}
