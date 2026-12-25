//! What the page of all projects shows of each, and what it leaves out
//! where there's less room.

use super::super::tests::{bot, buffer, screen};
use super::*;
use crate::tui::app::{Msg, Screen};
use crate::tui::board::BoardMsg;
use crate::tui::keys::tests::{press, with_bots};
use crate::tui::mouse::tests::click_on;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::tabs::Tab;
use forge_proto::{BoardSummary, CardColumn, ColumnCount};
use ratatui::crossterm::event::KeyCode;

/// The board of `project` with this many cards in each of the five columns,
/// and the cards with these `numbers`.
fn board(project: &str, cards: [u64; 5], numbers: &[u64]) -> BoardSummary {
    let columns = CardColumn::ALL.iter().map(|column| (*column).into());
    BoardSummary {
        project: project.into(),
        cards: (columns.zip(cards))
            .map(|(column, cards)| ColumnCount { column, cards })
            .collect(),
        numbers: numbers.to_vec(),
    }
}

fn on(id: &str, status: BotStatus, card: u64) -> BotInfo {
    BotInfo {
        card: Some(card),
        ..bot(id, status, Some(card))
    }
}

/// Noon today, or `ago` days before.
fn noon(ago: i64) -> i64 {
    let today = jiff::Zoned::now().date();
    let on = today.checked_sub(jiff::Span::new().days(ago)).unwrap();
    let noon = on.at(12, 0, 0, 0).to_zoned(jiff::tz::TimeZone::system());
    noon.unwrap().timestamp().as_millisecond()
}

/// `csv-export`, with developer at work on a card and designer asking you
/// about another, `order-search` with a card and no bot, and `shop`, which
/// is idle and has no card.
fn factory() -> App {
    let mut app = with_bots();
    app.now_ms = noon(0);
    let about = |about: &str, last, project| ProjectInfo {
        about: about.into(),
        last_at_ms: last,
        ..project
    };
    app.update(listed(vec![
        about(
            "Find an order.",
            noon(1),
            project("order-search", &["lead"]),
        ),
        ProjectInfo {
            waits: true,
            ..about(
                "Customers can export their orders as CSV, so that their bookkeeping opens \
                 them without work by hand.",
                noon(0),
                project("csv-export", &["developer", "designer"]),
            )
        },
        about("What belongs\nto no feature.", 0, shop(&["developer"])),
    ]));
    app.update(Msg::Bots(vec![
        bot("lead", BotStatus::Idle, None),
        on("designer", BotStatus::Waiting, 62),
        on("developer", BotStatus::Running, 61),
    ]));
    app.update(Msg::Board(BoardMsg::Boards(vec![
        board("shop", [0; 5], &[]),
        board("csv-export", [0, 1, 2, 0, 1], &[58, 61, 62, 63]),
        board("order-search", [4, 0, 0, 0, 0], &[40]),
    ])));
    app.go_to_tab(Tab::Projects, Focus::Within);
    app
}

/// The page's rows in a terminal this big.
fn page(app: &App, width: u16, height: u16) -> Vec<String> {
    let shown = screen(app, width, height);
    let rows = shown.lines().skip(2);
    let rows = rows.take_while(|row| !row.starts_with('─'));
    rows.map(ToString::to_string).collect()
}

/// `app` in a terminal this big, drawn.
fn sized(mut app: App, width: u16, height: u16) -> App {
    app.update(Msg::Resized { width, height });
    screen(&app, width, height);
    app
}

#[test]
fn each_says_what_its_about_its_cards_and_who_works_on_what() {
    let rows = page(&factory(), 80, 24);
    let says = [
        " › shop",
        "   What belongs to no feature.",
        "   no cards yet",
        "",
        "   csv-export                                                      ◆ asks you",
        "   Customers can export their orders as CSV, so that their bookkeeping opens…",
        "   ready 1 · in progress 2 · done 1                        ✢ developer on #61",
        "",
        "   order-search",
        "   Find an order.",
        "   backlog 4                                                       no bot yet",
    ];
    assert_eq!(rows[..says.len()], says);
}

/// A blank row in its middle would read as the end of it.
#[test]
fn a_project_with_nothing_written_about_it_has_two_rows() {
    let mut app = factory();
    for project in &mut app.projects.list {
        if project.name != "order-search" {
            project.about = " \n ".into();
        }
    }
    let rows = page(&app, 80, 24);
    let says = [
        " › shop",
        "   no cards yet",
        "",
        "   csv-export                                                      ◆ asks you",
        "   ready 1 · in progress 2 · done 1                        ✢ developer on #61",
        "",
        "   order-search",
        "   Find an order.",
        "   backlog 4                                                       no bot yet",
    ];
    assert_eq!(rows[..says.len()], says);
}

/// As on the lead's tab: a spark that turns says that its bot works.
#[test]
fn a_spark_turns_while_its_bot_works_and_is_still_while_it_asks_you() {
    let mut app = factory();
    let mut sparks = |frame| {
        app.frame = frame;
        let row = page(&app, 120, 40)[7].clone();
        ["developer", "designer"].map(|bot| {
            let before = row.split(&format!(" {bot} on #")).next();
            before.and_then(|before| before.chars().last())
        })
    };
    let [first, later] = [0, 2].map(&mut sparks);
    assert_ne!(first[0], later[0], "developer works");
    assert_eq!(
        [first[1], later[1]],
        [Some('❋'); 2],
        "designer asks you: its own spark"
    );
}

/// A block isn't as wide as the screen then, and has room for each bot and
/// for when the project was last used.
#[test]
fn from_120_columns_it_says_every_bot_and_when() {
    let rows = page(&factory(), 120, 40);
    let ends = |row: usize, end: &str| {
        let row = &rows[row];
        assert!(row.ends_with(end), "{row}");
        assert_eq!(row.chars().count(), 103, "{row}");
    };
    assert_eq!(rows[..2], ["", " › shop"], "a blank row on top");
    ends(5, "◆ asks you");
    ends(7, "✢ developer on #61 · ❋ designer on #62 · 12:00");
    ends(11, "no bot yet · yesterday");
    assert_eq!(rows[3], "   no cards yet", "nobody has used it");
}

/// The time goes first, then the bots from the last, then the columns of
/// cards from theirs; under 64 columns the cards push the bot out.
#[test]
fn where_theres_less_room_whole_facts_go() {
    let mut app = factory();
    let mut boards = app.board.boards.clone();
    boards[1] = board("csv-export", [11, 113, 114, 111, 9_137], &[61, 62]);
    app.update(Msg::Board(BoardMsg::Boards(boards)));
    let row = |app: &App, width: u16, height, at: usize| page(app, width, height)[at].clone();
    let all = "   backlog 11 · ready 113 · in progress 114 · review 111 · done 9137";
    let wide = row(&app, 120, 40, 7);
    assert!(wide.starts_with(all), "{wide}");
    assert!(wide.ends_with(" ✢ developer on #61"), "{wide}");
    let small = row(&app, 80, 24, 6);
    let kept = "   backlog 11 · ready 113 · in progress 114 · review 111   ";
    assert!(
        small.starts_with(kept) && small.ends_with("on #61"),
        "{small}"
    );
    let narrow = row(&app, 60, 20, 6);
    assert_eq!(narrow, kept.trim_end());
    // With few cards there's room for both.
    app.update(Msg::Board(BoardMsg::Boards(vec![board(
        "csv-export",
        [0, 1, 0, 0, 0],
        &[61, 62],
    )])));
    let narrow = row(&app, 60, 20, 6);
    assert!(narrow.starts_with("   ready 1   "), "{narrow}");
    assert!(narrow.ends_with("✢ developer on #61"), "{narrow}");
}

/// Nothing is said of cards that aren't loaded: not that there are none.
#[test]
fn before_its_board_is_loaded_nothing_is_said_of_a_projects_cards() {
    let mut app = factory();
    app.update(Msg::Board(BoardMsg::Boards(Vec::new())));
    let rows = page(&app, 80, 24);
    assert_eq!(rows[2], "");
    assert!(rows.iter().all(|row| !row.contains("no cards")), "{rows:?}");
}

/// `shop` and thirteen more, the ninth of which asks you, and four quiet.
fn many() -> App {
    let mut app = with_bots();
    let quiet = (1..=4).map(|n| ProjectInfo {
        quiet: true,
        last_at_ms: noon(n + 1),
        ..project(&format!("old-{n}"), &[])
    });
    let others = (1..=13).rev().map(|n| ProjectInfo {
        waits: n == 9,
        about: format!("What {n} is about."),
        ..project(&format!("p-{n}"), &["developer"])
    });
    let shop = ProjectInfo {
        about: "What the shop is about.".into(),
        ..shop(&["developer"])
    };
    app.update(listed(quiet.chain(others).chain([shop]).collect()));
    app.go_to_tab(Tab::Projects, Focus::Within);
    app
}

/// What's in view of `many`, by name, and the last rows.
fn in_view(app: &App) -> (Vec<String>, Vec<String>) {
    let rows = page(app, 80, 24);
    let names = rows.iter().step_by(4).take(4);
    let names = names.map(|row| {
        let name = row.trim_start_matches([' ', '›']);
        name.split("  ").next().unwrap_or_default().to_string()
    });
    (names.collect(), rows[16..].to_vec())
}

#[test]
fn many_projects_scroll_by_whole_blocks_and_the_last_rows_count_the_rest() {
    let mut app = sized(many(), 80, 24);
    let under = |counts: &str| vec![counts.to_string(), "   4 quiet".to_string()];
    let (names, last) = in_view(&app);
    assert_eq!(names, ["shop", "p-1", "p-2", "p-3"]);
    assert_eq!(last, under("   ↓ 10 more   asks you"));
    for _ in 0..3 {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(in_view(&app).0[0], "shop", "it's in view: nothing moves");
    press(&mut app, KeyCode::Down);
    let (names, last) = in_view(&app);
    assert_eq!(names, ["p-1", "p-2", "p-3", "p-4"]);
    assert_eq!(last, under("   ↑ 1 more · ↓ 9 more   asks you"));
    for _ in 0..9 {
        press(&mut app, KeyCode::Down);
    }
    let (names, last) = in_view(&app);
    assert_eq!(names, ["p-10", "p-11", "p-12", "p-13"]);
    assert_eq!(last, under("   ↑ 10 more   asks you"));
    press(&mut app, KeyCode::Down);
    let (names, last) = in_view(&app);
    assert_eq!(names[3], "p-13");
    assert_eq!(last[1], " › 4 quiet");
    // The one that asks is in view: its own row says it.
    app.go_to_chat("p-9", Focus::Navigating);
    press(&mut app, KeyCode::Esc);
    let (names, last) = in_view(&app);
    assert!(names.contains(&"p-9".to_string()), "{names:?}");
    assert!(!last[0].contains("asks you"), "{last:?}");
}

/// Listed, they stand in the row's place and scroll with the rest.
#[test]
fn the_quiet_ones_listed_have_a_row_each_with_the_day() {
    let mut app = sized(many(), 80, 24);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::End);
    let rows = page(&app, 80, 24);
    let at = rows.iter().position(|row| row == "   4 quiet");
    let quiet = &rows[at.expect("their heading") + 1..][..4];
    assert!(quiet[0].starts_with("   old-1 "), "{rows:#?}");
    assert!(quiet[3].starts_with(" › old-4 "), "{rows:#?}");
    for row in quiet {
        assert_eq!(row.chars().count(), 77, "its day at the edge: {row}");
    }
    assert!(rows.last().unwrap().starts_with("   ↑ "), "{rows:#?}");
}

/// Wherever the light goes, in the lowest terminal too, one entry is lit and
/// marked, and nothing runs over the page's end.
#[test]
fn whats_lit_is_in_view_at_every_height() {
    for height in 9..=30 {
        let mut app = sized(many(), 60, height);
        let count = app.overview_entries().len();
        for key in [KeyCode::Down, KeyCode::Up] {
            for _ in 0..count {
                press(&mut app, key);
                let rows = page(&app, 60, height);
                let marked: Vec<&String> =
                    rows.iter().filter(|row| row.starts_with(" › ")).collect();
                let Some(Entry::Project(lit)) =
                    app.overview_at().map(|at| app.overview_entries()[at])
                else {
                    continue;
                };
                assert_eq!(marked.len(), 1, "{height}: {rows:#?}");
                let name = marked[0][" › ".len()..].split("  ").next();
                assert_eq!(name, Some(&*lit.name), "{height}: {rows:#?}");
            }
        }
    }
}

#[test]
fn a_click_on_the_count_goes_on_and_one_on_a_card_opens_it() {
    let mut app = sized(many(), 80, 24);
    click_on(&mut app, "↓ 10 more");
    assert_eq!(app.overview_at(), Some(4));
    assert_eq!(app.screen, Screen::Projects);

    let mut app = sized(factory(), 80, 24);
    click_on(&mut app, "#61");
    assert_eq!(app.card_page(), Some(61), "its page, and no other card's");
}

/// The three rows are lit to the block's edge, and marked only while the
/// keys are on them.
#[test]
fn the_lit_block_is_marked_while_the_keys_are_on_the_list() {
    let mut app = factory();
    let t = Theme::color();
    let lit = |app: &App| {
        let drawn = buffer(app, &t, 120, 24);
        let filled = |x, y| Some(drawn[(x, y)].bg) == t.picked.bg;
        assert!((2..5).all(|y| filled(0, y) && filled(105, y)));
        assert!(!filled(106, 2) && !filled(0, 5));
        drawn[(1, 2)].symbol().to_string()
    };
    assert_eq!(lit(&app), "›");
    press(&mut app, KeyCode::Tab);
    assert_eq!(lit(&app), " ");
}

#[test]
fn without_a_project_it_says_why() {
    let first = |app: &App| page(app, 80, 24).join(" ").trim().to_string();
    let mut app = with_bots();
    app.update(listed(Vec::new()));
    app.show(Screen::Projects, Focus::Within);
    assert_eq!(first(&app), "no projects yet");
    app.projects.asked = None;
    assert_eq!(first(&app), "loading the projects…");
    app.update(Msg::Projects(Err("the database is busy".into())));
    assert_eq!(first(&app), "× the database is busy");
    app.update(Msg::Disconnected);
    let says = "Forge stopped, and is starting again. The projects come back with it.";
    assert_eq!(first(&app), says);
}

#[test]
fn why_they_didnt_load_wraps_under_its_first_word_and_is_whole() {
    let mut app = with_bots();
    app.update(listed(Vec::new()));
    app.show(Screen::Projects, Focus::Within);
    let why = "the database is busy, as another program has had it open for the last minute";
    app.update(Msg::Projects(Err(why.into())));
    let rows = page(&app, 60, 20);
    let says = [
        "   × the database is busy, as another program has had it",
        "     open for the last minute",
    ];
    assert_eq!(rows[..2], says);
}
