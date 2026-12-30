//! `⏎` goes into a page exactly where the footer names it, and it does both
//! unless the page is here and has nothing to do in it.

use super::*;
use crate::tui::about::tests::{listed as routines_listed, routines, told, used};
use crate::tui::app::{Build, Focus, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{arrives, board as every_board, shop_board};
use crate::tui::keys::nav::tests::on_shop;
use crate::tui::keys::tests::{press, run};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::knowledge;
use crate::tui::memory::tests::{dropped, listed as memories, listed_with, memory};
use crate::tui::places::{Place, View};
use crate::tui::project_files::tests::{four, listed as files_listed, unlisted as files_unlisted};
use crate::tui::projects::tests::{listed, shop};
use crate::tui::view::factory::tests::{limits, noon, usage};
use forge_proto::{BoardInfo, ProjectInfo, RunStatus};
use jiff::civil::date;
use ratatui::crossterm::event::KeyCode;

/// A page, what `shop`'s board turns into it, and whether `⏎` goes into it.
type Page = (&'static str, fn(&mut App), bool);

fn view(app: &mut App, place: &Place, view: View) {
    app.go_to_view(place, Some(view), Focus::Navigating);
}

fn without_cards(board: BoardInfo) -> BoardInfo {
    BoardInfo {
        cards: Vec::new(),
        ..board
    }
}

/// What `shop` is about, all but what it used.
fn about(app: &mut App) {
    view(app, &Place::Project("shop".into()), View::About);
    routines_listed(app, routines());
}

fn work(app: &mut App) {
    view(app, &Place::Bot("developer".into()), View::Work);
}

fn used_view(app: &mut App) {
    view(app, &Place::Factory, View::Used);
}

fn limits_read(app: &mut App) {
    let limits = limits(date(2026, 12, 19), noon());
    app.update(Msg::Limits(Ok(limits)));
}

const PAGES: &[Page] = &[
    ("a board that loads", |_| {}, true),
    (
        "a board that can't be read",
        |app| {
            app.update(Msg::Board(BoardMsg::Failed("no such project".into())));
        },
        true,
    ),
    (
        "a board without cards",
        |app| arrives(app, without_cards(shop_board())),
        false,
    ),
    (
        "one without cards, and the next one loads",
        |app| {
            arrives(app, without_cards(shop_board()));
            app.board.turn_to("checkout");
        },
        true,
    ),
    ("a board", |app| arrives(app, shop_board()), true),
    (
        "a project's chat",
        |app| view(app, &Place::Project("shop".into()), View::Chat),
        true,
    ),
    (
        "a project's files",
        |app| {
            files_listed(app, four());
            view(app, &Place::Project("shop".into()), View::Files);
        },
        true,
    ),
    (
        "files that can't be listed",
        |app| {
            files_unlisted(app, "can't reach forged");
            view(app, &Place::Project("shop".into()), View::Files);
        },
        true,
    ),
    (
        "an open card",
        |app| {
            arrives(app, shop_board());
            app.open_card(61);
            app.put_keys(Focus::Navigating);
        },
        true,
    ),
    ("what a project is about, loading", about, true),
    (
        "what a project is about",
        |app| {
            about(app);
            told(app, Ok(used(&[0, 84_000])));
        },
        false,
    ),
    (
        "the same, when what it used can't be read",
        |app| {
            about(app);
            app.connection = Connection::Connected {
                daemon: "0.1.0".into(),
                factory: "acme".into(),
                build: Build::This,
            };
            told(app, Err("the database is locked".into()));
        },
        false,
    ),
    (
        "a long text on what it's about",
        |app| {
            let shop = ProjectInfo {
                about: "It sells things.\n\n".repeat(40),
                ..shop(&[])
            };
            app.update(listed(vec![shop]));
            about(app);
            told(app, Ok(used(&[0, 84_000])));
        },
        true,
    ),
    ("a bot's work, loading", work, true),
    (
        "a bot without work",
        |app| {
            work(app);
            arrives(app, without_cards(every_board()));
        },
        false,
    ),
    (
        "a bot's work",
        |app| {
            work(app);
            arrives(app, every_board());
        },
        true,
    ),
    (
        "a bot's memory, loading",
        |app| view(app, &Place::Bot("developer".into()), View::Memory),
        true,
    ),
    (
        "a bot without memories",
        |app| {
            view(app, &Place::Bot("developer".into()), View::Memory);
            app.update(memories(Vec::new()));
        },
        false,
    ),
    (
        "a bot's memory with only what went",
        |app| {
            view(app, &Place::Bot("developer".into()), View::Memory);
            let gone = dropped(memory(1, "Port 8080."));
            app.update(listed_with(Vec::new(), vec![gone]));
        },
        true,
    ),
    (
        "nothing waits",
        |app| {
            app.go_to_place(&Place::Waiting, Focus::Navigating);
        },
        false,
    ),
    (
        "a run waits",
        |app| {
            app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
            app.go_to_place(&Place::Waiting, Focus::Navigating);
        },
        true,
    ),
    (
        "documents that load",
        |app| {
            view(app, &Place::Factory, View::Knowledge);
        },
        true,
    ),
    (
        "no documents",
        |app| {
            view(app, &Place::Factory, View::Knowledge);
            app.update(Msg::Knowledge(KnowledgeMsg::Listed(Vec::new())));
        },
        false,
    ),
    (
        "documents",
        |app| {
            view(app, &Place::Factory, View::Knowledge);
            app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        },
        true,
    ),
    (
        "the factory's chat",
        |app| view(app, &Place::Factory, View::Chat),
        true,
    ),
    (
        "what goes on",
        |app| view(app, &Place::Factory, View::Activity),
        true,
    ),
    (
        "what was used, without your limits yet",
        |app| {
            used_view(app);
            app.update(Msg::Usage(Ok(usage())));
        },
        true,
    ),
    (
        "your limits, while one is read the first time",
        |app| {
            used_view(app);
            app.update(Msg::Usage(Ok(usage())));
            let mut limits = limits(date(2026, 12, 19), noon());
            limits.providers[0].read = None;
            app.update(Msg::Limits(Ok(limits)));
        },
        true,
    ),
    (
        "what was used",
        |app| {
            used_view(app);
            app.update(Msg::Usage(Ok(usage())));
            limits_read(app);
        },
        false,
    ),
    (
        "limits that can't be read",
        |app| {
            used_view(app);
            app.update(Msg::Usage(Ok(usage())));
            app.update(Msg::Limits(Err("Claude Code isn't signed in".into())));
        },
        false,
    ),
    (
        "what was used, in a terminal too low for it",
        |app| {
            used_view(app);
            app.update(Msg::Usage(Ok(usage())));
            limits_read(app);
            let width = app.panes.width;
            app.update(Msg::Resized { width, height: 14 });
        },
        true,
    ),
    (
        "settings",
        |app| {
            view(app, &Place::Factory, View::Settings);
        },
        true,
    ),
];

#[test]
fn enter_goes_into_a_page_exactly_where_the_footer_names_it() {
    for width in [80, 120] {
        for (name, page, goes) in PAGES {
            let mut app = on_shop(width);
            page(&mut app);
            let was = app.focus();
            assert!(app.out_of_the_page(), "{name} at {width}: {was:?}");
            let named = hints(&app).iter().any(|hint| hint.key == "⏎");
            press(&mut app, KeyCode::Enter);
            let went = app.focus() != was;
            assert_eq!(named, went, "{name} at {width}: named, and it goes in");
            // From the places over the whole screen it opens any page.
            let opens = was == Focus::Places;
            assert_eq!(went, *goes || opens, "{name} at {width}");
        }
    }
}

#[test]
fn on_new_project_the_footer_names_it_and_no_view() {
    for (width, focus) in [(80, Focus::Places), (120, Focus::Navigating)] {
        let mut app = on_shop(width);
        app.go_to_place(&Place::Project("checkout".into()), focus);
        press(&mut app, KeyCode::Down);
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
        let keys = hints(&app).into_iter();
        let keys: Vec<_> = keys
            .map(|hint| (hint.key.to_string(), hint.does.to_string()))
            .collect();
        let named = [
            ("↑/↓", "project or bot"),
            ("⏎", "new project"),
            ("^o", "what waits"),
        ];
        let named = named.map(|(key, does)| (key.to_string(), does.to_string()));
        assert_eq!(keys, named, "at {width}");
    }
}

/// In a narrow terminal the header says it.
#[test]
fn a_bots_work_names_what_waits_beside_the_sidebar() {
    for (width, waiting) in [(80, "tab"), (120, "^o")] {
        let mut app = on_shop(width);
        work(&mut app);
        let last = |app: &App| hints(app).last().expect("a hint").key.to_string();
        assert_eq!(last(&app), "tab", "at {width}");
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
        assert_eq!(last(&app), waiting, "at {width}");
    }
}
