//! What's lit in a project's list and what becomes of it, on the forty cards
//! of the sketch (docs/design/project-page-screens.md, part 1), which
//! `view::drawn::project` prints.

use super::*;
use crate::tui::app::Msg;
use crate::tui::app::tests::{message, posted};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{card, five, running, written_on};
use crate::tui::keys::tests::{ctrl, press, type_text};
use crate::tui::messages::Place;
use crate::tui::mouse::tests::click_on;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::tabs::Tab;
use crate::tui::view::tests::{bot, screen};
use forge_proto::{Actor, BoardInfo, BotInfo, BotStatus, CardColumn, CardInfo, RunStatus};
use ratatui::crossterm::event::KeyCode;

pub(crate) const SMALL: (u16, u16) = (80, 24);
pub(crate) const BIG: (u16, u16) = (120, 40);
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
        cards: cards.into_iter().map(its).collect(),
    })));
}

fn at_work(id: &str, card: u64) -> BotInfo {
    BotInfo {
        card: Some(card),
        ..bot(id, BotStatus::Running, Some(card))
    }
}

/// The page of `shop`, with `csv-export` beside it, and the keys on its
/// name in the list.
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
    app.go_to_chat("shop", Focus::Within);
    cards_of(&mut app, "shop", forty_cards());
    app
}

/// forged sends `shop`'s board with its cards as `how` leaves them.
fn change(app: &mut App, how: impl FnOnce(&mut Vec<CardInfo>)) {
    let mut cards = app.board.info.clone().expect("its board").cards;
    how(&mut cards);
    cards_of(app, "shop", cards);
}

pub(crate) fn column(id: &str) -> Group {
    Group::Column(id.into())
}

/// The cards the list has rows for, from its top.
fn listed_cards(app: &App) -> Vec<u64> {
    let listing = app.listing();
    let cards = listing.lit_rows().filter_map(|lit| match lit {
        Lit::Card(number) => Some(number),
        Lit::Name | Lit::More(_) => None,
    });
    cards.collect()
}

/// The first row of the list under the project's name, as it's drawn.
fn top_row(app: &App) -> String {
    let (width, height) = SMALL;
    let shot = screen(app, width, height);
    let row = shot.lines().nth(3).expect("a row");
    row.split('│').next().expect("the list").trim().into()
}

/// The keys go to card `number` in the list, and what was said on it is
/// here.
pub(crate) fn on(app: &mut App, number: u64) {
    app.light(Lit::Card(number));
    written_on(
        app,
        number,
        &[("developer", "bot", "I'll start with the writer.")],
    );
}

/// What's cut is one row away, and what goes on is never cut.
#[test]
fn every_one_of_forty_cards_is_reached_with_the_arrows() {
    let mut app = forty();
    resize(&mut app, SMALL);
    let cut = listed_cards(&app);
    assert_eq!(cut[..3], [97, 98, 99], "the backlog in the board's order");
    assert_eq!(cut[3..11], [88, 90, 91, 83, 84, 85, 86, 80]);
    assert_eq!(cut[11..], [79, 78, 77], "what was done last, first");

    let mut reached = Vec::new();
    loop {
        let before = app.lit().clone();
        press(&mut app, KeyCode::Down);
        if let Lit::More(group) = app.lit().clone() {
            press(&mut app, KeyCode::Enter);
            assert!(app.is_opened(&group));
        }
        match *app.lit() {
            _ if *app.lit() == before => break,
            Lit::Card(number) => reached.push(number),
            _ => panic!("no card is lit after {before:?}"),
        }
    }
    let mut all: Vec<u64> = forty_cards().iter().map(|card| card.number).collect();
    all.sort_unstable();
    reached.sort_unstable();
    assert_eq!(reached, all, "each once");
    press(&mut app, KeyCode::Home);
    assert_eq!(app.lit(), &Lit::Name);
}

#[test]
fn what_stands_at_the_right_is_the_lit_ones_and_nothing_on_other_pages() {
    let mut app = forty();
    resize(&mut app, SMALL);
    assert_eq!(app.right(), Some(Right::Chat));
    on(&mut app, 83);
    assert_eq!(app.right(), Some(Right::Card(83)));
    app.light(Lit::More(column("backlog")));
    assert_eq!(app.right(), Some(Right::Chat));
    on(&mut app, 83);
    press(&mut app, KeyCode::Char('b'));
    assert_eq!((app.screen, app.right()), (Screen::Board, None));
    app.go_to_chat(LEAD_CHAT, Focus::Within);
    assert_eq!((app.screen, app.right()), (Screen::Chat, None));
}

#[test]
fn a_card_you_go_to_has_a_row_and_its_column_is_cut_again_once_you_leave() {
    let mut app = forty();
    resize(&mut app, SMALL);
    app.open_card(5);
    assert_eq!((app.card_page(), app.lit()), (Some(5), &Lit::Card(5)));
    assert!(listed_cards(&app).contains(&5));
    assert!(!listed_cards(&app).contains(&103), "the backlog stays cut");

    app.light(Lit::Name);
    app.go_to_chat("csv-export", Focus::Within);
    app.go_to_chat("shop", Focus::Within);
    assert!(!listed_cards(&app).contains(&5));
}

/// A column with one card more than it's cut to shows it: the row that
/// counted it would take as much room.
#[test]
fn a_row_never_counts_one_card() {
    let mut app = forty();
    resize(&mut app, SMALL);
    change(&mut app, |cards| {
        cards.retain(|card| !(104..=108).contains(&card.number) && card.number != 103);
        cards.retain(|card| card.number != 102);
    });
    assert_eq!(listed_cards(&app)[..4], [97, 98, 99, 101]);
    change(&mut app, |cards| {
        cards.push(card(110, CardColumn::Backlog, "One more"));
    });
    assert_eq!(listed_cards(&app)[..4], [97, 98, 99, 88]);
}

#[test]
fn a_card_that_changes_column_stays_lit_with_the_keys_where_they_were() {
    let mut app = forty();
    resize(&mut app, SMALL);
    on(&mut app, 83);
    for focus in [Focus::Within, Focus::Reading, Focus::Typing] {
        app.focus = focus;
        for to in [CardColumn::Done, CardColumn::Review, CardColumn::Backlog] {
            change(&mut app, |cards| {
                let mut its = cards.iter_mut();
                its.find(|card| card.number == 83).expect("#83").column = to;
            });
            let at = (app.lit(), app.card_page(), app.focus);
            assert_eq!(at, (&Lit::Card(83), Some(83), focus), "{to:?}");
            assert!(listed_cards(&app).contains(&83), "{to:?} isn't cut there");
        }
    }
}

#[test]
fn a_card_that_is_made_above_the_lit_one_takes_nothing_from_it() {
    let mut app = forty();
    resize(&mut app, SMALL);
    on(&mut app, 88);
    change(&mut app, |cards| {
        cards.insert(0, card(120, CardColumn::Ready, "Made just now"));
    });
    assert!(listed_cards(&app).contains(&120));
    assert_eq!((app.lit(), app.card_page()), (&Lit::Card(88), Some(88)));
    press(&mut app, KeyCode::Up);
    assert_eq!(app.lit(), &Lit::Card(120));
}

#[test]
fn when_the_lit_card_goes_the_one_in_its_place_is_lit() {
    let mut app = forty();
    resize(&mut app, SMALL);
    let goes = |app: &mut App, number| {
        on(app, number);
        change(app, |cards| cards.retain(|card| card.number != number));
        (app.lit().clone(), app.card_page())
    };
    assert_eq!(goes(&mut app, 83), (Lit::Card(84), Some(84)));
    change(&mut app, |cards| {
        cards.retain(|card| [84, 80].contains(&card.number));
    });
    assert_eq!(goes(&mut app, 80), (Lit::Card(84), Some(84)), "it was last");
    assert_eq!(goes(&mut app, 84), (Lit::Name, None), "it was the only one");
}

/// What you were typing for the card that left must not be keys on the next.
#[test]
fn the_list_takes_no_key_until_youve_stopped_typing_for_the_card_that_left() {
    let mut app = forty();
    resize(&mut app, SMALL);
    on(&mut app, 83);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "Keep the com");
    change(&mut app, |cards| cards.retain(|card| card.number != 83));
    assert_eq!((app.lit(), app.focus), (&Lit::Card(84), Focus::Within));
    let gone = |app: &App| screen(app, 80, 24).contains("── #83 is no longer in shop ──");
    assert!(gone(&app));

    type_text(&mut app, "mab");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let at = (app.screen, app.lit(), app.focus);
    assert_eq!(at, (Screen::Chat, &Lit::Card(84), Focus::Within));
    assert!(gone(&app), "until the list takes a key");
    assert_eq!(app.composer.text(), "");

    app.lists.left_you = Instant::now().checked_sub(CARD_SETTLE);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.lit(), &Lit::Card(85));
    assert!(!gone(&app));
}

/// With the keys on the list you weren't typing: the next one works.
#[test]
fn a_card_that_leaves_the_list_under_your_arrows_holds_no_key_back() {
    let mut app = forty();
    resize(&mut app, SMALL);
    on(&mut app, 83);
    change(&mut app, |cards| cards.retain(|card| card.number != 83));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.lit(), &Lit::Card(85));
}

/// Each project keeps its card, where you were on it, and the list's place,
/// and the chat its own.
#[test]
fn what_is_lit_and_where_you_scrolled_wait_for_you() {
    let mut app = forty();
    resize(&mut app, SMALL);
    let at = |lines| Place::At { spot: None, lines };
    app.go_to(at(7));
    on(&mut app, 83);
    app.go_to(at(3));
    app.open_rest(column("backlog"));
    app.light(Lit::Card(83));
    let top = top_row(&app);
    assert_ne!(top, "backlog 11", "it's scrolled");
    let is_as_left = |app: &App, by: &str| {
        assert_eq!((app.lit(), app.focus), (&Lit::Card(83), Focus::Within));
        assert_eq!(app.place_here(), &at(3), "{by}");
    };
    for tab in [Tab::Files, Tab::Settings, Tab::Factory] {
        app.go_to_tab(tab, Focus::Within);
        app.go_to_tab(Tab::Projects, Focus::Within);
        is_as_left(&app, "another tab");
        assert_eq!(top_row(&app), top);
    }
    ctrl(&mut app, 'j');
    assert_eq!(app.project_page(), Some("csv-export"));
    assert_eq!(app.lit(), &Lit::Name, "the other has its own");
    ctrl(&mut app, 'k');
    cards_of(&mut app, "shop", forty_cards());
    is_as_left(&app, "another project");
    app.light(Lit::Name);
    assert_eq!(app.place_here(), &at(7), "the chat has its own");
}

#[test]
fn the_list_stands_where_you_turned_it_when_you_come_back_to_its_project() {
    let mut app = forty();
    resize(&mut app, SMALL);
    on(&mut app, 97);
    press(&mut app, KeyCode::Enter);
    screen(&app, 80, 24);
    app.turn_list(3);
    let top = top_row(&app);
    assert_eq!(top, "#99 Print a recei…");
    ctrl(&mut app, 'j');
    screen(&app, 80, 24);
    ctrl(&mut app, 'k');
    cards_of(&mut app, "shop", forty_cards());
    assert_eq!(top_row(&app), top);
}

/// Going past ten cards asks forged for none of them.
#[test]
fn a_card_is_read_once_the_keys_rest_on_it_or_at_once_with_enter() {
    let read = |number| {
        let details = Effect::Request(Request::Board(BoardCall::Open(number)));
        vec![details, App::read_card(number)]
    };
    let mut app = forty();
    resize(&mut app, SMALL);
    for _ in 0..6 {
        assert_eq!(press(&mut app, KeyCode::Down), []);
    }
    let Lit::Card(number) = *app.lit() else {
        panic!("{:?} is lit", app.lit());
    };
    assert!(app.rested_at().is_some_and(|at| at > Instant::now()));
    assert!(screen(&app, 80, 24).contains("loading what was said…"));
    assert_eq!(app.update(Msg::Rested), read(number));
    assert_eq!(app.rested_at(), None);
    assert_eq!(app.update(Msg::Rested), [], "once");

    press(&mut app, KeyCode::Down);
    let Lit::Card(next) = *app.lit() else {
        panic!("{:?} is lit", app.lit());
    };
    assert_eq!(press(&mut app, KeyCode::Enter), read(next));
    // Opened by its number it's read at once too.
    assert!(app.open_card(83).ends_with(&read(83)));
}

#[test]
fn a_cards_number_in_the_chat_lights_that_card_in_the_list() {
    let mut app = forty();
    resize(&mut app, SMALL);
    app.update(posted(
        61,
        &message(61, "shop", "lead", "bot", "I put it on #90."),
    ));
    click_on(&mut app, "#90.");
    let at = (app.lit(), app.card_page(), app.focus);
    assert_eq!(at, (&Lit::Card(90), Some(90), Focus::Reading));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Home);
    assert!(screen(&app, 80, 24).contains("I put it on #90."));
}
