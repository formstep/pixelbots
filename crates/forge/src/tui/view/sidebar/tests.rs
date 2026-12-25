use super::super::Theme;
use super::super::tests::{app, bot, buffer, screen, sidebars_edge};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::keys::tests::press;
use crate::tui::mouse::tests::click;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::wheel::Turn;
use forge_proto::{BotInfo, BotStatus, ProjectInfo};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Position;

/// The sidebar's rows of a screen this big: those between the header and
/// the prompt, or the footer where there's no prompt.
fn side(app: &App, width: u16, height: u16) -> Vec<String> {
    let text = screen(app, width, height);
    let divider = sidebars_edge(&text).expect("a sidebar");
    let rows = text.lines().skip(2);
    let rows = rows.take_while(|row| row.chars().nth(divider) == Some('│'));
    let rows = rows.map(|row| row.chars().take(divider).collect::<String>());
    rows.map(|row| row.trim_end().to_string()).collect()
}

fn with_cards(name: &str, open: u32) -> ProjectInfo {
    ProjectInfo {
        open,
        ..project(name, &["developer"])
    }
}

fn asking(name: &str) -> ProjectInfo {
    ProjectInfo {
        waits: true,
        ..with_cards(name, 2)
    }
}

/// `shop`, then `count - 1` more, the newest `p-1`; `asks` of them ask you.
/// Nine bots, all of them in each, and Travis, who leads.
fn crowded(count: usize, asks: &[usize]) -> App {
    let mut app = app();
    let ids: Vec<String> = (1..=9).map(|n| format!("bot-{n}")).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let others = (1..count).rev().map(|n| ProjectInfo {
        waits: asks.contains(&n),
        ..project(&format!("p-{n}"), &ids)
    });
    app.update(listed(others.chain([shop(&ids)]).collect()));
    let bots = ids.iter().map(|id| bot(id, BotStatus::Idle, None));
    let travis = [travis(BotStatus::Idle)];
    app.update(Msg::Bots(travis.into_iter().chain(bots).collect()));
    app
}

fn travis(status: BotStatus) -> BotInfo {
    BotInfo {
        name: "Travis".into(),
        ..bot("lead", status, None)
    }
}

/// 26 columns: the projects, then the bots of the one you're in, which keeps
/// its count, as its chat says what it asks.
#[test]
fn it_says_of_each_project_whats_left_and_of_each_bot_what_its_on() {
    let mut app = app();
    let old = ProjectInfo {
        quiet: true,
        ..project("old", &[])
    };
    let shop = ProjectInfo {
        main: true,
        bots: vec!["developer".into()],
        ..with_cards("shop", 8)
    };
    let none = with_cards("fresh", 0);
    app.update(listed(vec![
        old,
        none,
        asking("ios-pairing"),
        with_cards("csv-export", 3),
        shop,
    ]));
    let on = |id: &str, status, card| BotInfo {
        card,
        ..bot(id, status, Some(3))
    };
    app.update(Msg::Bots(vec![
        on("developer", BotStatus::Waiting, Some(83)),
        on("ios-developer", BotStatus::Running, Some(61)),
        on("qa", BotStatus::Queued, Some(84)),
        travis(BotStatus::Idle),
    ]));
    app.open("csv-export");
    let drawn = side(&app, 80, 24);
    let rows = [
        "   projects",
        "   shop          8 left",
        "   csv-export    3 left",
        "   ios-pairing asks you",
        "   fresh",
        "",
        "   its bots",
        "    ✢  developer  ◆ #83",
    ];
    assert_eq!(drawn[..rows.len()], rows);
    assert!(drawn.iter().all(|row| !row.contains("qa")), "{drawn:?}");
    app.open("ios-pairing");
    let drawn = side(&app, 80, 24);
    assert_eq!(drawn[3], "   ios-pairing   2 left");

    // A bot's chat is open over it: its row says it asks, in bold.
    app.open("@developer");
    let drawn = side(&app, 80, 24);
    assert_eq!(drawn[3], "   ios-pairing asks you");
    let cells = buffer(&app, &Theme::color(), 80, 24);
    let bold = ratatui::style::Modifier::BOLD;
    let is_bold = |y: u16| cells[(3, y)].modifier.contains(bold);
    assert_eq!([3, 4, 5].map(is_bold), [false, false, true]);
}

/// The bots listed are those of what's picked, so its name says so when
/// its own row isn't the lit one.
#[test]
fn whats_picked_is_bold_while_a_bots_row_is_lit() {
    for t in [Theme::color(), Theme::plain()] {
        let mut app = app();
        app.update(listed(vec![
            with_cards("csv-export", 3),
            shop(&["developer"]),
        ]));
        let bold = |app: &App| -> Vec<&str> {
            let drawn = side(app, 80, 24);
            let cells = buffer(app, &t, 80, 24);
            let is_bold = |name: &&str| {
                let y = drawn.iter().position(|row| row.contains(*name));
                let y = u16::try_from(y.expect("its row")).expect("a row") + 2;
                let cell = &cells[(6, y)];
                cell.modifier.contains(ratatui::style::Modifier::BOLD)
            };
            ["shop", "csv-export"].into_iter().filter(is_bold).collect()
        };
        app.open("csv-export");
        assert!(bold(&app).is_empty(), "its own row is lit");
        app.open("@developer");
        assert_eq!(bold(&app), ["csv-export"]);
    }
}

/// Beside the chat of a bot that's open while there's no project.
#[test]
fn a_factory_without_projects_or_before_theyre_loaded() {
    let mut app = app();
    app.update(listed(Vec::new()));
    app.open("@developer");
    let drawn = side(&app, 80, 24);
    assert_eq!(drawn[..2], ["", "   bots"]);
    app.projects = crate::tui::projects::Projects::default();
    let drawn = side(&app, 80, 24);
    assert_eq!(drawn[..2], ["   projects", "   loading…"]);
}

/// Fifteen projects and nine bots at 24 rows: half for each, and each
/// counts what it leaves out.
#[test]
fn the_projects_and_the_bots_are_cut_each_by_itself() {
    let mut app = crowded(15, &[9]);
    app.open("shop");
    let drawn = side(&app, 80, 24);
    let rows = [
        "   projects",
        "   shop",
        "   p-1",
        "   p-2",
        "   p-3",
        "   p-4",
        "   p-5",
        "   p-6",
        "   ↓ 8 more    asks you",
        "",
        "   its bots",
    ];
    assert_eq!(drawn[..rows.len()], rows, "{drawn:#?}");
    assert_eq!(drawn.len(), 18);
    assert_eq!(drawn[17], "   ↓ 3 more");

    // On both sides, the counts give way to that one asks.
    app.open("p-8");
    let drawn = side(&app, 80, 24);
    assert_eq!(drawn[7], "   p-8");
    assert_eq!(drawn[8], "   ↑ 2 · ↓ 6   asks you");
    app.open("p-9");
    let drawn = side(&app, 80, 24);
    assert_eq!(drawn[8], "   ↑ 3 more · ↓ 5 more", "it's in view");
    // The bots follow theirs, and the projects stay where they are.
    app.open("@bot-9");
    let drawn = side(&app, 80, 24);
    assert!(drawn[16].ends_with("bot-9"), "{drawn:#?}");
    assert_eq!(drawn[17], "   ↑ 3 more");
}

#[test]
fn what_one_list_doesnt_use_the_other_has() {
    let mut app = crowded(3, &[]);
    app.open("shop");
    let drawn = side(&app, 80, 24);
    assert!(drawn.iter().all(|row| !row.contains("more")), "{drawn:#?}");
    let last = drawn.iter().rfind(|row| !row.is_empty());
    assert!(last.is_some_and(|row| row.ends_with("bot-9")), "{drawn:#?}");
    app = crowded(15, &[]);
    app.bots.truncate(3);
    app.open("shop");
    let drawn = side(&app, 80, 24);
    assert_eq!(drawn[13], "   ↓ 3 more", "{drawn:#?}");
    assert!(drawn[17].ends_with("bot-2"), "{drawn:#?}");
}

/// The counts say whether one they count asks you, and go first.
#[test]
fn a_name_of_40_columns_gives_way_to_what_its_row_says() {
    let mut app = app();
    let name = "a".repeat(40);
    let mut long = asking(&name);
    long.bots = vec![name.clone()];
    app.update(listed(vec![long, shop(&[&name])]));
    app.open("shop");
    let on = |status, card, notes| BotInfo {
        card,
        notes,
        ..bot(&name, status, None)
    };
    for (width, wide) in [(80, 23), (120, 27)] {
        app.update(Msg::Bots(vec![on(BotStatus::Running, Some(12_345), 2)]));
        let drawn = side(&app, width, 24);
        let row = |says: &str| {
            let row = drawn.iter().find(|row| row.ends_with(says));
            let row = row.unwrap_or_else(|| panic!("no {says} in {drawn:#?}"));
            assert_eq!(row.chars().count(), wide, "{row}");
            assert!(row.contains("a… "), "{row}");
        };
        row("asks you");
        row("on #12345");
        app.update(Msg::Bots(vec![on(BotStatus::Running, None, 2)]));
        let drawn = side(&app, width, 24);
        assert!(drawn.iter().all(|row| !row.contains("working")));
    }
}

#[test]
fn a_bots_words_give_way_to_its_name_the_notes_first() {
    for (id, status, width, row) in [
        ("qa", BotStatus::Running, 120, "qa  working · 1 note"),
        ("qa", BotStatus::Running, 80, "qa       working"),
        ("qa", BotStatus::Idle, 80, "qa        1 note"),
        ("developer", BotStatus::Running, 80, "developer worki…"),
        ("dev-frontend", BotStatus::Running, 80, "dev-frontend wo…"),
        ("dev-frontends", BotStatus::Running, 80, "dev-frontends"),
        ("dev-frontends", BotStatus::Idle, 80, "dev-frontends"),
    ] {
        let mut app = app();
        let bot = BotInfo {
            notes: 1,
            ..bot(id, status, Some(3))
        };
        app.update(listed(vec![shop(&[id])]));
        app.update(Msg::Bots(vec![bot]));
        app.open("shop");
        let drawn = side(&app, width, 24);
        let last = drawn.iter().rfind(|row| !row.is_empty()).expect("a bot");
        let said: String = last.chars().skip(7).collect();
        assert_eq!(said, row);
    }
}

/// The wheel turns the list it's over, and a click on its count turns it
/// further.
#[test]
fn each_list_turns_by_itself() {
    let mut app = crowded(15, &[]);
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    app.open("shop");
    screen(&app, 80, 24);
    let turn = |app: &mut App, y, notches| {
        let at = Position::new(5, y);
        app.wheel(Turn { at, notches });
        side(app, 80, 24)
    };
    let drawn = turn(&mut app, 8, 1);
    assert_eq!(drawn[1], "   p-3");
    assert_eq!(drawn[8], "   ↑ 3 more · ↓ 5 more");
    assert!(drawn[11].ends_with("bot-1"), "{drawn:#?}");
    let drawn = turn(&mut app, 15, 9);
    assert_eq!(drawn[1], "   p-3");
    assert!(drawn[16].ends_with("bot-9"), "{drawn:#?}");
    click(&mut app, Position::new(5, 10));
    assert_eq!(side(&app, 80, 24)[1], "   p-8");
    assert_eq!(app.current, "shop", "the chat stays");
    // Going to one follows it again.
    app.open("p-1");
    assert!(side(&app, 80, 24).contains(&"   p-1".to_string()));
}

#[test]
fn a_click_on_each_row_goes_there() {
    let mut app = crowded(3, &[]);
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    app.open("shop");
    for (row, current) in [("p-2", "p-2"), ("bot-4", "@bot-4"), ("shop", "shop")] {
        let y = side(&app, 80, 24).iter().position(|r| r.contains(row));
        let y = u16::try_from(y.unwrap_or_else(|| panic!("no {row}"))).expect("a row");
        click(&mut app, Position::new(5, y + 2));
        assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, current));
    }
}

/// One that gets quiet while you're in it keeps its row until you leave,
/// and one that wakes has its row again.
#[test]
fn a_project_leaves_when_its_quiet_and_comes_back_when_it_wakes() {
    let mut app = app();
    let old = |quiet| {
        let old = ProjectInfo {
            quiet,
            ..project("old", &[])
        };
        listed(vec![old, shop(&[])])
    };
    app.update(old(false));
    app.open("old");
    app.update(old(true));
    let has = |app: &App, row: &str| side(app, 80, 24).iter().any(|r| r == row);
    assert!(has(&app, "   old"));
    app.open("shop");
    assert!(!has(&app, "   old"));
    app.update(old(false));
    assert!(has(&app, "   old"));
}

#[test]
fn moving_through_every_row_always_draws_the_open_one() {
    for height in [9, 10, 12, 24] {
        let mut app = crowded(15, &[9]);
        app.open("shop");
        app.focus = Focus::Navigating;
        let rows = app.sidebar_rows();
        assert_eq!(rows.len(), 24);
        for (key, count) in [(KeyCode::Down, 14), (KeyCode::Up, 14)] {
            for _ in 0..count {
                press(&mut app, key);
                for t in [Theme::color(), Theme::plain()] {
                    let drawn = buffer(&app, &t, 80, height);
                    let marked: Vec<u16> = (2..height - 1)
                        .filter(|y| drawn[(1, *y)].symbol() == "›")
                        .collect();
                    assert_eq!(marked.len(), 1, "{height}: {key:?} to {}", app.current);
                    let words: String = (3..26).map(|x| drawn[(x, marked[0])].symbol()).collect();
                    assert_eq!(words.trim_end(), app.current, "{height}, {key:?}");
                }
            }
        }
        app.open("@bot-9");
        let text = screen(&app, 80, height);
        assert!(text.contains("  bot-9 "), "{height}:\n{text}");
    }
}

/// Neither the lead's chat nor what waits has a list beside it.
#[test]
fn the_leads_tab_has_the_whole_width() {
    let mut app = crowded(3, &[]);
    assert!(sidebars_edge(&screen(&app, 80, 24)).is_none());
    app.open("shop");
    assert!(sidebars_edge(&screen(&app, 80, 24)).is_some());
    app.open_waiting();
    assert!(sidebars_edge(&screen(&app, 80, 24)).is_none());
}

#[test]
fn a_narrow_terminal_drops_the_sidebar_and_keeps_the_chat() {
    let mut app = app();
    app.update(listed(vec![
        project("web", &[]),
        shop(&["developer", "qa"]),
    ]));
    app.update(posted(1, &message(1, "shop", "developer", "bot", "Done.")));
    app.open("shop");
    let text = screen(&app, 60, 20);
    assert!(
        sidebars_edge(&text).is_none() && !text.contains("\n   projects"),
        "{text}"
    );
    assert!(
        text.contains("\n   shop   with Travis, developer, qa\n"),
        "{text}"
    );
    let last = text.lines().last().unwrap();
    assert!(
        last.starts_with("   ⏎ send   esc screens, projects"),
        "how to send and to move stay: {text}"
    );
    assert!(
        text.trim_end().ends_with("● Forge is on"),
        "the state, without the bots: {text}"
    );
    assert!(text.contains("Done."), "{text}");
    assert!(text.contains("✢ developer"), "its spark stays: {text}");
}

#[test]
fn it_says_working_or_queued_and_the_run_only_with_details_on() {
    let mut app = app();
    app.update(Msg::Bots(vec![
        bot("developer", BotStatus::Running, Some(3)),
        bot("qa", BotStatus::Queued, Some(4)),
        BotInfo {
            card: Some(61),
            ..bot("ops", BotStatus::Running, Some(5))
        },
    ]));
    app.update(listed(vec![shop(&["developer", "qa", "ops"])]));
    app.open("shop");
    let ends = |app: &App, words: &str| {
        let drawn = side(app, 120, 40);
        assert!(drawn.iter().any(|row| row.ends_with(words)), "{drawn:#?}");
    };
    ends(&app, "  working");
    ends(&app, "  queued");
    ends(&app, " on #61");
    app.switch_details();
    ends(&app, " run #3");
    ends(&app, " run #4 queued");
    ends(&app, " on #61");
}
