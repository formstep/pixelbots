use super::*;
use crate::tui::app::{Focus, Msg, Screen};
use crate::tui::keys::asks::tests::ask;
use crate::tui::projects::tests::{listed, project};
use crate::tui::view::tests::bot;
use forge_proto::{BotStatus, LEAD_CHAT, ProjectInfo};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

const TEAM: [&str; 6] = ["lead", "developer", "mobile", "qa", "reviewer", "designer"];

/// The factory of the sketches: three projects, two of which ask you, and
/// six bots.
fn sketched() -> App {
    let mut app = App::default();
    let bots = TEAM.map(|id| bot(id, BotStatus::Idle, None));
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    app.update(Msg::Bots(bots.to_vec()));
    let asking = |name: &str| ProjectInfo {
        waits: true,
        ..project(name, &[])
    };
    let shop = ProjectInfo {
        main: true,
        ..asking("shop")
    };
    app.update(listed(vec![
        project("mobile till", &[]),
        asking("checkout"),
        shop,
    ]));
    let asks = (7..10).map(|id| ask(id, "shop", "cargo test", &["cargo test"]));
    app.update(Msg::Asks(asks.collect()));
    app.open("shop");
    app.show(Screen::Project, Focus::Navigating);
    app
}

fn drawn(app: &App, t: &Theme, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, height)).expect("a terminal");
    let draw = |frame: &mut Frame<'_>| sidebar(frame, app, t, frame.area());
    terminal.draw(draw).expect("drawn");
    terminal.backend().buffer().clone()
}

fn text(app: &App, height: u16) -> Vec<String> {
    let drawn = drawn(app, &Theme::color(), height);
    let rows = drawn.content().chunks(usize::from(WIDTH));
    rows.map(|row| {
        let cells = row.iter().map(ratatui::buffer::Cell::symbol);
        cells.collect::<String>().trim_end().to_string()
    })
    .collect()
}

#[test]
fn the_places_stand_in_the_cells_of_the_sketch() {
    let sketch = "    ◆  waiting             3

   projects
 ›  ◆  shop         asks you
    ◆  checkout     asks you
       mobile till
    +  new project

   bots
   ▟█▙ lead
   ▚▄▞ developer
   ▐▄▌ mobile
   ▞▀▚ qa
   ▚▀▞ reviewer
   ▜█▛ designer

       knowledge
       factory          acme
       settings";
    assert_eq!(text(&sketched(), 19).join("\n"), sketch);
}

/// It's quiet until the keys are on it, and then it alone is lit, though the
/// page is still the project's.
#[test]
fn new_project_is_muted_and_lit_as_a_place_is() {
    use ratatui::style::Modifier;
    let t = Theme::color();
    let mut app = sketched();
    app.update(Msg::Resized {
        width: 120,
        height: 24,
    });
    let quiet = drawn(&app, &t, 19);
    for (x, says) in [(4, "+"), (7, "n")] {
        let cell = &quiet[(x, 6)];
        assert_eq!((cell.symbol(), Some(cell.fg)), (says, t.muted.fg));
        assert!(!cell.modifier.contains(Modifier::BOLD));
    }
    // `←/→` change the view of a place, and this is none.
    let views_mark = |app: &App| {
        let shown = crate::tui::view::tests::buffer(app, &t, 120, 24);
        let cell = shown[(WIDTH + 2, 0)].clone();
        assert_eq!(cell.symbol(), "›");
        Some(cell.fg)
    };
    assert_eq!(views_mark(&app), t.accent.fg);
    for _ in 0..3 {
        app.step_place(1);
    }
    assert_eq!(views_mark(&app), t.muted.fg);
    let marks = |app: &App| {
        let rows = text(app, 19).into_iter();
        let marked = rows.filter(|row| row.starts_with(" ›"));
        marked.collect::<Vec<_>>()
    };
    assert_eq!(marks(&app), [" ›  +  new project"]);
    let lit = drawn(&app, &t, 19);
    assert!(lit[(7, 6)].modifier.contains(Modifier::BOLD));
    assert_eq!(Some(lit[(7, 6)].bg), t.picked.bg);
    app.put_keys(Focus::Within);
    assert_eq!(marks(&app), [" ›     mobile till"]);
}

#[test]
fn without_a_project_its_row_has_the_heading_and_without_a_bot_to_ask_none() {
    let mut app = sketched();
    app.update(listed(Vec::new()));
    app.show(Screen::Knowledge, Focus::Navigating);
    let shown = text(&app, 16);
    assert_eq!(shown[2..5], ["   projects", "    +  new project", ""]);
    for bot in &mut app.bots {
        bot.proposes_projects = false;
    }
    let shown = text(&app, 16).join("\n");
    assert!(!shown.contains("project"), "{shown}");
}

/// The gaps between bots are there or not, all of them, and the ones between
/// the groups outlast them.
#[test]
fn a_blank_row_parts_two_bots_only_where_all_of_it_fits() {
    let app = sketched();
    let apart = "   bots
   ▟█▙ lead

   ▚▄▞ developer

   ▐▄▌ mobile

   ▞▀▚ qa

   ▚▀▞ reviewer

   ▜█▛ designer

       knowledge
       factory          acme
       settings";
    let shown = text(&app, 24);
    assert_eq!(shown[8..].join("\n"), apart);
    assert_eq!(shown[..8], text(&app, 19)[..8], "projects stay together");

    let mut together = text(&app, 19);
    together.resize(23, String::new());
    assert_eq!(text(&app, 23), together, "a row too few");
}

/// Else the gap after the last bot would be no wider than the one before it.
#[test]
fn two_blank_rows_part_the_groups_where_all_of_them_fit() {
    let app = sketched();
    let roomy = text(&app, 27);
    let gaps = |rows: &[String]| {
        let runs = rows.split(|row| !row.is_empty());
        let runs = runs.map(<[String]>::len).filter(|gap| *gap > 0);
        runs.collect::<Vec<_>>()
    };
    assert_eq!(gaps(&roomy), [2, 2, 1, 1, 1, 1, 1, 2], "{roomy:#?}");
    let tight = text(&app, 26);
    assert_eq!(gaps(&tight), [1, 1, 1, 1, 1, 1, 1, 1, 2], "{tight:#?}");
}

#[test]
fn a_click_on_the_blank_row_between_two_bots_does_nothing() {
    use crate::tui::mouse::tests::{click, click_on};
    use crate::tui::view::tests::screen;
    use ratatui::layout::Position;
    let mut app = sketched();
    let (width, height) = (164, 44);
    app.update(Msg::Resized { width, height });
    let shown = screen(&app, width, height);
    let qa = shown.lines().position(|row| row.contains("▞▀▚ qa"));
    let qa = u16::try_from(qa.expect("qa's row")).expect("on the screen");
    let lit = app.place_lit();
    for x in 0..WIDTH {
        assert!(click(&mut app, Position::new(x, qa + 1)).is_empty());
        assert_eq!(app.place_lit(), lit, "cell {x}");
    }
    click_on(&mut app, "▞▀▚ qa");
    assert_eq!(app.place_lit(), Place::Bot("qa".into()));
}

#[test]
fn where_nothing_waits_there_is_no_number() {
    let mut app = sketched();
    app.update(Msg::Asks(Vec::new()));
    assert_eq!(text(&app, 18)[0], "    ◆  waiting");
    let t = Theme::color();
    assert_eq!(Some(drawn(&app, &t, 18)[(4, 0)].fg), t.muted.fg);
}

/// First the blank rows go, then the projects and the bots scroll between
/// what waits and the last three.
#[test]
fn too_many_places_scroll_and_the_last_row_counts_the_rest() {
    let mut app = sketched();
    let bare = text(&app, 16);
    assert!(!bare.iter().any(String::is_empty), "no gaps");
    assert!(!bare.iter().any(|row| row.contains("more")), "all of it");
    let shown = text(&app, 9);
    let sketch = "    ◆  waiting             3
   projects
 ›  ◆  shop         asks you
    ◆  checkout     asks you
       mobile till
    ↓  6 more
       knowledge
       factory          acme
       settings";
    assert_eq!(shown.join("\n"), sketch);
    // The last bot is in view with the last places, and nothing is below.
    app.screen = Screen::Memory;
    app.work.bot = "designer".into();
    let shown = text(&app, 9);
    assert_eq!(shown[5], " › ▜█▛ designer", "{shown:?}");
    assert_eq!(shown[6], "       knowledge");
    // One in the middle has both out of view, and one of them asks you.
    app.work.bot = "lead".into();
    let shown = text(&app, 9);
    assert!(shown.contains(&" › ▟█▙ lead".to_string()), "{shown:?}");
    assert_eq!(shown[5], "    ↓  2 more       asks you", "{shown:?}");
}

#[test]
fn a_long_name_is_cut_before_what_the_project_says() {
    let mut app = sketched();
    app.projects.list[1].name = "a project with a long name".into();
    let shown = text(&app, 19);
    assert!(shown[4].starts_with("    ◆  a project w"), "{}", shown[4]);
    assert!(shown[4].ends_with("… asks you"), "{}", shown[4]);
    assert_eq!(wide(&shown[4]), usize::from(WIDTH) - 1);
}

#[test]
fn a_group_without_places_has_no_heading() {
    let mut app = App::default();
    app.open(LEAD_CHAT);
    let rows = text(&app, 18);
    let rows: Vec<&String> = rows.iter().filter(|row| !row.is_empty()).collect();
    assert_eq!(
        rows,
        [
            "    ◆  waiting",
            "       knowledge",
            " ›     factory",
            "       settings"
        ]
    );
}

/// Without color the place you're in is reversed only while the keys are
/// among the places.
#[test]
fn without_color_the_lit_place_says_whether_the_keys_are_there() {
    use ratatui::style::Modifier;
    let mut app = sketched();
    let (width, height) = (120, 24);
    app.update(Msg::Resized { width, height });
    app.put_keys(Focus::Navigating);
    let reversed = |app: &App| {
        let drawn = drawn(app, &Theme::plain(), 19);
        assert_eq!(drawn[(1, 3)].symbol(), "›");
        assert!(drawn[(7, 3)].modifier.contains(Modifier::BOLD));
        drawn[(3, 3)].modifier.contains(Modifier::REVERSED)
    };
    assert!(reversed(&app));
    app.put_keys(Focus::Within);
    assert!(!reversed(&app));
}
