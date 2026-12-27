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

/// The rows as they're drawn, a bot's spark as `*`: which it has is card
/// #195's to change.
fn text(app: &App, height: u16) -> Vec<String> {
    let drawn = drawn(app, &Theme::color(), height);
    let rows = drawn.content().chunks(usize::from(WIDTH));
    rows.map(|row| {
        let cells = row.iter().enumerate().map(|(x, cell)| match cell.symbol() {
            spark if x == 4 && row[7].symbol() != " " && !spark.is_ascii() => "*",
            symbol => symbol,
        });
        cells.collect::<String>().trim_end().to_string()
    })
    .collect()
}

#[test]
fn the_places_stand_in_the_cells_of_the_sketch() {
    let sketch = "   ◆ waiting               3

   projects
 › shop           ◆ asks you
   checkout       ◆ asks you
   mobile till

   bots
    *  lead
    *  developer
    *  mobile
    *  qa
    *  reviewer
    *  designer

   knowledge
   factory              acme
   settings";
    assert_eq!(text(&sketched(), 18).join("\n"), sketch);
}

#[test]
fn where_nothing_waits_there_is_no_number() {
    let mut app = sketched();
    app.update(Msg::Asks(Vec::new()));
    assert_eq!(text(&app, 18)[0], "   ◆ waiting");
    let t = Theme::color();
    assert_eq!(Some(drawn(&app, &t, 18)[(3, 0)].fg), t.muted.fg);
}

/// First the blank rows go, then the projects and the bots scroll between
/// what waits and the last three.
#[test]
fn too_many_places_scroll_and_the_last_row_counts_the_rest() {
    let mut app = sketched();
    assert!(!text(&app, 15).iter().any(String::is_empty), "all, no gaps");
    assert_eq!(text(&app, 15).len(), 15);
    let shown = text(&app, 9);
    let sketch = "   ◆ waiting               3
   projects
 › shop           ◆ asks you
   checkout       ◆ asks you
   mobile till
   ↓ 6 more
   knowledge
   factory              acme
   settings";
    assert_eq!(shown.join("\n"), sketch);
    // The last bot is in view with the last places, and nothing is below.
    app.screen = Screen::Memory;
    app.work.bot = "designer".into();
    let shown = text(&app, 9);
    assert_eq!(shown[5], " ›  *  designer", "{shown:?}");
    assert_eq!(shown[6], "   knowledge");
    // One in the middle has both out of view, and one of them asks you.
    app.work.bot = "lead".into();
    let shown = text(&app, 9);
    assert!(shown.contains(&" ›  *  lead".to_string()), "{shown:?}");
    assert_eq!(shown[5], "   ↓ 2 more         asks you", "{shown:?}");
}

#[test]
fn a_long_name_is_cut_before_what_the_project_says() {
    let mut app = sketched();
    app.projects.list[1].name = "a project with a long name".into();
    let shown = text(&app, 18);
    assert!(shown[4].starts_with("   a project w"), "{}", shown[4]);
    assert!(shown[4].ends_with("… ◆ asks you"), "{}", shown[4]);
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
        ["   ◆ waiting", "   knowledge", " › factory", "   settings"]
    );
}

/// Without color the lit place is reversed only while the keys are there.
#[test]
fn without_color_the_lit_place_says_whether_the_keys_are_there() {
    use ratatui::style::Modifier;
    let mut app = sketched();
    app.settings.colors = false;
    let reversed = |app: &App| {
        let drawn = drawn(app, &Theme::plain(), 18);
        assert_eq!(drawn[(1, 3)].symbol(), "›");
        assert!(drawn[(3, 3)].modifier.contains(Modifier::BOLD));
        drawn[(3, 3)].modifier.contains(Modifier::REVERSED)
    };
    assert!(reversed(&app));
    app.put_keys(Focus::Within);
    assert!(!reversed(&app));
}
