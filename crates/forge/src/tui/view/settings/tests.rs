pub(in crate::tui::view) mod results;

use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::keys::tests::press;
use crate::tui::routines::{RoutineCall, RoutinesMsg};
use crate::tui::secrets::SecretsMsg;
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::{on_factory, project, select as select_line};
use crate::tui::settings::tests::{on_settings, select};
use crate::tui::settings::{Display, Setting};
use crate::tui::theme::Theme;
use crate::tui::view::tests::{flat, screen};
use forge_proto::RoutineList;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

/// A row as drawn at the page's left: its mark, its name, and its value
/// in the value column.
fn row(mark: &str, name: &str, value: &str) -> String {
    format!("{mark} {name:<28}{value}")
}

/// `app` in a terminal `width`×`height`, as the runtime says it, drawn.
pub(super) fn sized(app: &mut App, width: u16, height: u16) -> String {
    app.update(Msg::Resized { width, height });
    screen(app, width, height)
}

/// Whether `drawn` has a row that is `wanted` after the page's margin.
fn has_row(drawn: &str, wanted: &str) -> bool {
    drawn.lines().any(|r| r.strip_prefix(" ") == Some(wanted))
}

/// A factory with a project and nothing Settings can change: This Mac's
/// lines are all there are.
pub(in crate::tui::view) fn fresh() -> App {
    let mut app = on_settings();
    app.update(Msg::Projects(Ok(vec![project("shop", true)])));
    app.update(Msg::Routines(RoutinesMsg::Listed(RoutineList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        routines: Vec::new(),
    })));
    app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
    app
}

/// The factory with 12 projects: rows no line stands on.
fn twelve_projects() -> App {
    let mut app = on_factory();
    let projects = (1..=12).map(|n| project(&format!("project-{n}"), n == 1));
    app.update(Msg::Projects(Ok(projects.collect())));
    app
}

/// The factory with 40 servers that need nothing between two to connect:
/// more rows between two lines than two screens hold.
pub(in crate::tui::view) fn idle_servers() -> App {
    use crate::tui::secrets::tests::server;
    use forge_proto::McpConnect;
    let mut app = on_factory();
    let idle = (1..=40).map(|n| server(&format!("files-{n}"), McpConnect::Nothing));
    let mut servers = vec![server("github", McpConnect::Token)];
    servers.extend(idle);
    servers.push(server("sentry", McpConnect::Token));
    app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), servers)));
    app
}

/// The page `app` shows, row by row as text without the selection's mark,
/// and the rows of it on screen.
fn page_text(app: &App) -> (Vec<String>, std::ops::Range<usize>) {
    let room = crate::tui::view::page(app);
    let (page, top) = super::shown(app, &Theme::plain(), super::size(room));
    let rows = page.rows.iter().map(|row| {
        let text = row.line.to_string().replace('›', " ");
        text.trim_end().to_string()
    });
    let end = (top + usize::from(room.height)).min(page.rows.len());
    (rows.collect(), top..end)
}

/// Adds the rows `app` has on screen to `seen`.
fn seen(app: &App, seen: &mut std::collections::HashSet<String>) {
    let (rows, shown) = page_text(app);
    seen.extend(rows[shown].iter().cloned());
}

/// Spec §17.2: ↓ from the first line to the page's end shows every row of
/// it, and ↑ from there back to the header does too, at heights from 10
/// rows over the prompt, where only rows no line stands on lie between some lines.
#[test]
fn walking_down_and_back_up_shows_every_row_at_any_height() {
    for (name, fixture) in [
        ("loading", on_settings as fn() -> App),
        ("a few of each", on_factory),
        ("nothing to change but This Mac's", fresh),
        ("12 projects", twelve_projects),
        ("40 idle servers", idle_servers),
        ("results taller than the screen", results::tall),
    ] {
        for width in [60, 80, 130] {
            for height in 12..=62 {
                let mut app = fixture();
                app.update(Msg::Resized {
                    width,
                    height: height + 4,
                });
                let at = format!("{name}, {width}×{}", height + 4);
                for code in [KeyCode::Down, KeyCode::Up] {
                    // The page as it is where the walk starts.
                    let (page, _) = page_text(&app);
                    let mut rows = std::collections::HashSet::new();
                    if code == KeyCode::Down {
                        // ↑ on the first line reads up to the page's top,
                        // then leaves for the header; ↓ comes back.
                        seen(&app, &mut rows);
                        press(&mut app, KeyCode::Up);
                        seen(&app, &mut rows);
                        if app.focus != Focus::Within {
                            press(&mut app, KeyCode::Down);
                        }
                    }
                    for _ in 0..200 {
                        seen(&app, &mut rows);
                        let before = (app.settings_line(), app.settings.read, app.focus);
                        let (_, was) = page_text(&app);
                        press(&mut app, code);
                        if (app.settings_line(), app.settings.read, app.focus) == before
                            || app.focus != Focus::Within
                        {
                            break;
                        }
                        if app.settings.read.is_some() && app.settings.read != before.1 {
                            let (page, now) = page_text(&app);
                            read_on_by_a_screen_less_two(&was, &now, page.len(), code)
                                .unwrap_or_else(|why| panic!("{at}: {why}"));
                        }
                        if app.settings.read.is_none() {
                            assert!(
                                crate::tui::view::settings_picked_shown(&app),
                                "{at}: moved to a line off screen"
                            );
                        }
                    }
                    let missed: Vec<&String> = page.iter().filter(|r| !rows.contains(*r)).collect();
                    assert!(missed.is_empty(), "{at}, {code:?}: {missed:?} unseen");
                }
            }
        }
    }
}

/// Whether reading on from the rows `was` on screen to `now` with `code`
/// kept the old view's last 2 rows as the new one's first (`↑`: its first
/// 2 as the new one's last), or stopped at the page's end of `len` rows
/// with at least those 2 still in sight.
fn read_on_by_a_screen_less_two(
    was: &std::ops::Range<usize>,
    now: &std::ops::Range<usize>,
    len: usize,
    code: KeyCode,
) -> Result<(), String> {
    let kept = if code == KeyCode::Down {
        now.start == was.end - 2 || (now.end == len && now.start <= was.end - 2)
    } else {
        now.end == was.start + 2 || (now.start == 0 && now.end >= was.start + 2)
    };
    if kept {
        Ok(())
    } else {
        Err(format!("{code:?} read from {was:?} to {now:?} of {len}"))
    }
}

#[test]
fn nothing_acts_on_a_line_read_past_and_the_footer_says_only_how_to_move() {
    use crate::tui::keys::tests::hint_line;
    let read_past = || {
        let mut app = fresh();
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        select(&mut app, Setting::ListWidth);
        press(&mut app, KeyCode::Down);
        app
    };
    let mut app = read_past();
    assert!(app.settings.read.is_some(), "read on past the last line");
    assert!(!crate::tui::view::settings_picked_shown(&app));
    assert_eq!(
        hint_line(&app),
        "↑/↓ setting · tab ask · ⇧tab hide · esc screens · / commands · ! shell"
    );
    for key in [
        KeyCode::Enter,
        KeyCode::Char('d'),
        KeyCode::Char(' '),
        KeyCode::Char('s'),
    ] {
        let mut pressed = read_past();
        let display = pressed.display();
        assert_eq!(press(&mut pressed, key), [], "{key:?}");
        assert_eq!(pressed.display(), display, "{key:?} changed nothing");
        assert_eq!(pressed.settings.resizing, None, "{key:?}");
        assert_eq!(pressed.settings.read, None, "{key:?}: the line again");
        assert!(crate::tui::view::settings_picked_shown(&pressed));
    }
    press(&mut app, KeyCode::Up);
    assert!(crate::tui::view::settings_picked_shown(&app), "back to it");
    assert_eq!(app.settings_line(), Line::Mac(Setting::ListWidth));
}

/// Spec §17.2's one layout: headings, sentences, names and what's said of
/// a line start at column 3, the selected line's mark at 1, and values at
/// 31, beside a name or under it.
#[test]
fn every_part_starts_at_the_text_edge_and_every_value_in_one_column() {
    let mut app = on_factory();
    app.update(Msg::Secrets(crate::tui::secrets::SecretsMsg::Listed(
        vec![
            crate::tui::secrets::tests::secret("GITHUB_PERSONAL_ACCESS_TOKEN_FOR_CI", true),
            crate::tui::secrets::tests::secret("STRIPE_TEST_KEY", false),
        ],
        app.secrets.servers.clone(),
    )));
    let mut wrong = Vec::new();
    for details in [false, true] {
        if details != app.details.shows(Screen::Settings) {
            app.switch_details_of(Screen::Settings);
        }
        for (width, height) in [(80, 24), (130, 50), (60, 20)] {
            app.update(Msg::Resized { width, height });
            for line in app.settings_lines() {
                app.settings.selected = line.clone();
                let drawn = screen(&app, width, height);
                let rows: Vec<&str> = drawn.lines().collect();
                // But for the prompt under it.
                let page = crate::tui::view::page(&app);
                for r in &rows[usize::from(page.y)..usize::from(page.bottom())] {
                    if let Err(why) = laid_out(r) {
                        wrong.push(format!("{width}×{height}, {line:?}: {why}: {r:?}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Whether a row of the page starts where the layout says, and its value
/// too, if it has one beside its name.
fn laid_out(row: &str) -> Result<(), String> {
    let chars: Vec<char> = row.chars().collect();
    let Some(first) = chars.iter().position(|c| *c != ' ') else {
        return Ok(());
    };
    match first {
        3 | 31 => {}
        1 if chars[1] == '›' && chars.get(3).is_some_and(|c| *c != ' ') => {}
        at => return Err(format!("starts at {at}")),
    }
    let after = chars[first..]
        .windows(2)
        .position(|w| w == [' ', ' '])
        .map(|at| at + first);
    if first == 3 || first == 1 {
        let text = first + 2 * usize::from(first == 1);
        if let Some(gap) = after.filter(|at| *at > text) {
            let value = (gap..chars.len()).find(|at| chars[*at] != ' ');
            if value != Some(31) {
                return Err(format!("a value at {value:?}"));
            }
        }
    }
    Ok(())
}

#[test]
fn the_settings_screen_lists_this_macs_display() {
    let mut app = on_settings();
    let text = screen(&app, 80, 24);
    assert!(
        text.starts_with("   forge   ✹ lead  projects  board  files  factory  settings"),
        "a tab after the factory: {text}"
    );
    assert!(has_row(&text, "  This Mac"), "{text}");
    for (mark, name, value) in [
        ("›", "details on the chat", "off"),
        (" ", "details on files", "off"),
        (" ", "details on a bot's memory", "off"),
        (" ", "colors", "on"),
        (" ", "the mouse", "Forge takes it"),
        (
            " ",
            "the list's width",
            "26 columns, by the terminal's width",
        ),
    ] {
        assert!(has_row(&text, &row(mark, name, value)), "{name}: {text}");
    }
    assert!(
        !text.contains("details on runs"),
        "the runs always show them"
    );
    assert!(!text.contains("tui.toml"), "where it's kept is a detail");
    // At 77 columns the six tabs fit 2 apart beside what waits on you;
    // narrower, they close up, then `forge` goes, then the count's word.
    for (focus, width, tabs) in [
        (
            Focus::Within,
            77,
            "   forge   ✹ lead  projects  board  files  factory  settings   ◆ 0 waiting",
        ),
        (
            Focus::Navigating,
            77,
            "   forge   ✹ lead  projects  board  files  factory ‹settings›  ◆ 0 waiting",
        ),
        (
            Focus::Within,
            71,
            "   forge   ✹ lead projects board files factory settings  ◆ 0 waiting",
        ),
        (
            Focus::Navigating,
            71,
            "   forge   ✹ lead projects board files factory‹settings› ◆ 0 waiting",
        ),
        (
            Focus::Within,
            63,
            "   ✹ lead projects board files factory settings  ◆ 0 waiting",
        ),
        (
            Focus::Within,
            60,
            "   ✹ lead projects board files factory settings       ◆ 0",
        ),
    ] {
        app.focus = focus;
        let narrow = screen(&app, width, 20);
        assert_eq!(narrow.lines().next(), Some(tabs), "{narrow}");
    }
    app.focus = Focus::Within;

    press(&mut app, KeyCode::Enter);
    select(&mut app, Setting::Mouse);
    press(&mut app, KeyCode::Enter);
    app.panes.wanted = Some(34);
    let text = screen(&app, 80, 24);
    assert!(
        has_row(&text, &row(" ", "details on the chat", "on")),
        "{text}"
    );
    assert!(
        has_row(&text, &row("›", "the mouse", "the terminal has it")),
        "{text}"
    );
    assert!(
        has_row(
            &text,
            &row(" ", "the list's width", "34 columns, as you set it")
        ),
        "{text}"
    );
    assert!(
        flat(&text).contains("Given back, a drag selects text. /mouse switches it too."),
        "{text}"
    );
}

#[test]
fn changing_the_lists_width_shows_it_between_the_arrows_that_still_move_it() {
    let mut app = on_settings();
    select(&mut app, Setting::ListWidth);
    let text = sized(&mut app, 80, 24);
    let words = flat(&text);
    assert!(
        words
            .contains("A project's cards, beside its chat; under 64 columns one of the two shows."),
        "{text}"
    );
    assert!(
        words.contains("Dragging its edge changes it too."),
        "{text}"
    );
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    let text = screen(&app, 80, 24);
    assert!(
        has_row(&text, &row("›", "the list's width", "‹ 28 columns ›")),
        "{text}"
    );
    assert!(
        flat(&text)
            .contains("The right side keeps 51 columns in this terminal; 16 to 35 fit here."),
        "{text}"
    );
    for _ in 0..40 {
        press(&mut app, KeyCode::Left);
    }
    let text = screen(&app, 80, 24);
    assert!(
        has_row(&text, &row("›", "the list's width", "  16 columns ›")),
        "the closed side's arrow left blank: {text}"
    );
    for _ in 0..40 {
        press(&mut app, KeyCode::Right);
    }
    let text = screen(&app, 80, 24);
    assert!(
        text.contains(&row("›", "the list's width", "‹ 35 columns")),
        "{text}"
    );

    // Under 64 columns it can't be changed, and says why.
    let mut app = on_settings();
    let text = sized(&mut app, 60, 20);
    assert!(
        flat(&text).contains("the list's width hidden under 64 columns"),
        "{text}"
    );
}

#[test]
fn with_details_on_it_says_where_the_display_is_kept() {
    let mut app = on_settings();
    press(&mut app, KeyCode::Char('v'));
    assert!(app.details.shows(Screen::Settings));
    let text = screen(&app, 80, 24);
    assert!(
        flat(&text).contains("kept in /Users/erik/Library/Application Support/forge/tui.toml"),
        "{text}"
    );
    assert!(
        has_row(&text, &row(" ", "details on settings", "on")),
        "{text}"
    );
}

#[test]
fn no_color_wins_over_colors_on_and_the_screen_says_so() {
    let drawn = |app: &App| {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| crate::tui::view::draw(f, app)).unwrap();
        terminal.backend().buffer().clone()
    };
    let colored = |app: &App| {
        drawn(app)
            .content()
            .iter()
            .any(|c| c.fg != Color::Reset || c.bg != Color::Reset)
    };
    let file = std::path::PathBuf::from("/t/tui.toml");
    let mut app = App::with_display(Display::default(), false, file.clone());
    assert!(colored(&app), "colors on");
    app.settings.colors = false;
    assert!(!colored(&app), "colors off: no color at all");

    let mut app = App::with_display(Display::default(), true, file);
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    assert!(!colored(&app), "NO_COLOR wins over colors on");
    app.show(Screen::Settings, Focus::Within);
    let text = screen(&app, 80, 24);
    assert!(
        has_row(&text, &row(" ", "colors", "off while NO_COLOR is set")),
        "{text}"
    );
    assert!(
        flat(&text).contains("Colors stay off: NO_COLOR is set where Forge started."),
        "{text}"
    );
}

/// Each of the factory's parts at 80×24, scrolled to the selected line.
fn drawn_on(app: &mut App, on: &Line) -> String {
    select_line(app, on);
    screen(app, 80, 24)
}

#[test]
fn settings_shows_the_factorys_settings_in_words_and_where_they_are_changed() {
    let mut app = on_factory();
    select_line(&mut app, &Line::Routine("review-on-commit".into()));
    let text = sized(&mut app, 80, 40);
    let words = flat(&text);
    assert!(has_row(&text, "  Projects"), "{text}");
    assert!(
        words.contains("When a message or a card names no project, it goes to the main one."),
        "{text}"
    );
    assert!(has_row(&text, &row(" ", "shop", "main")), "{text}");
    assert!(has_row(&text, "  docs"), "{text}");
    assert!(!text.contains("/code/"), "a folder is a detail: {text}");

    let text = drawn_on(&mut app, &Line::Routine("heal-incident".into()));
    let words = flat(&text);
    assert!(has_row(&text, "  Routines on this Mac"), "{text}");
    assert!(
        words.contains("switching one here changes this Mac only."),
        "{text}"
    );
    assert!(
        has_row(&text, &row(" ", "review-on-commit", "on")),
        "{text}"
    );
    assert!(
        has_row(&text, &row("›", "heal-incident", "off after failing")),
        "what went wrong never folds: {text}"
    );
    assert!(
        words.contains("On a commit to main, it starts reviewer. The factory page"),
        "{text}"
    );
    assert!(!text.contains(".toml"), "its file is a detail: {text}");

    let text = drawn_on(&mut app, &Line::Server("github".into()));
    let words = flat(&text);
    assert!(has_row(&text, "  MCP servers"), "{text}");
    assert!(words.contains("mcp/servers.toml"), "{text}");
    assert!(
        has_row(
            &text,
            &row("›", "github", "token · not connected · × failed")
        ),
        "{text}"
    );
    assert!(
        has_row(&text, &row(" ", "files", "needs nothing")),
        "{text}"
    );
    assert!(words.contains("⏎ asks for its token."), "{text}");
    assert!(
        words.contains("× it failed: 401 Unauthorized"),
        "why never folds: {text}"
    );
    assert!(
        text.contains("https://github.example/mcp"),
        "where its token goes never folds: {text}"
    );
    assert!(!text.contains("not running"), "how it runs folds: {text}");
    assert!(
        !text.contains("https://files"),
        "where a server that needs nothing is, is a detail: {text}"
    );
    assert!(has_row(&text, "  In the factory's files"), "{text}");
    assert!(
        words.contains(
            "The rest of the factory's settings, and the file that holds each. Edit them in \
             the factory's folder; a change to permissions waits for your yes."
        ),
        "where they're changed: {text}"
    );
    for (name, file) in [
        ("the factory", "forge.toml · default model, budgets"),
        ("lead", "bots/lead/bot.toml · model, permissions"),
        ("developer", "bots/developer/bot.toml · model, permissions"),
    ] {
        assert!(has_row(&text, &row(" ", name, file)), "{name}: {text}");
    }
    assert!(!text.contains("[permissions]"), "{text}");
}

#[test]
fn with_details_on_settings_shows_folders_files_and_how_servers_run() {
    let mut app = on_factory();
    press(&mut app, KeyCode::Char('v'));
    assert!(app.details.shows(Screen::Settings));

    let text = drawn_on(&mut app, &Line::Routine("heal-incident".into()));
    assert!(text.contains("main · /code/shop"), "{text}");
    assert!(text.contains("/code/docs"), "{text}");
    assert!(
        flat(&text).contains("routines/heal-incident.toml"),
        "{text}"
    );

    let text = drawn_on(&mut app, &Line::Server("github".into()));
    let words = flat(&text);
    assert!(text.contains("https://github.example/mcp"), "{text}");
    assert!(
        text.contains("shared · not running · tools not listed yet"),
        "{text}"
    );
    assert!(words.contains("× it failed: 401 Unauthorized"), "{text}");
    assert!(
        words.contains("files needs nothing https://files.example/mcp shared · not running"),
        "its address and how it runs follow in its column: {text}"
    );
    assert!(
        has_row(
            &text,
            &row(
                " ",
                "the factory",
                "forge.toml · [defaults] model, [budgets]"
            )
        ),
        "{text}"
    );
    assert!(
        words.contains("lead bots/lead/bot.toml · [model] model, [permissions]"),
        "a value wraps in its column: {text}"
    );
}

#[test]
fn a_server_that_needs_nothing_and_failed_keeps_why_in_its_row() {
    let mut app = on_factory();
    let mut servers = app.secrets.servers.clone();
    servers[1].last_error = Some("spawn failed: no such file".into());
    let secrets = app.secrets.list.clone().unwrap_or_default();
    app.update(Msg::Secrets(crate::tui::secrets::SecretsMsg::Listed(
        secrets, servers,
    )));
    let text = drawn_on(&mut app, &Line::Server("github".into()));
    assert!(
        has_row(
            &text,
            &row(" ", "files", "needs nothing · × failed: spawn failed: no")
        ),
        "{text}"
    );
    assert!(flat(&text).contains("× failed: spawn failed: no such file"));
}

#[test]
fn a_long_name_takes_its_own_row_and_its_value_the_next() {
    let mut app = on_factory();
    let name = "GITHUB_PERSONAL_ACCESS_TOKEN_FOR_CI";
    app.update(Msg::Secrets(crate::tui::secrets::SecretsMsg::Listed(
        vec![crate::tui::secrets::tests::secret(name, false)],
        Vec::new(),
    )));
    let text = drawn_on(&mut app, &Line::Secret(name.into()));
    let rows: Vec<&str> = text.lines().collect();
    let at = rows
        .iter()
        .position(|r| *r == format!(" › {name}"))
        .unwrap_or_else(|| panic!("{text}"));
    assert_eq!(
        rows[at + 1],
        format!("{}not set here", " ".repeat(31)),
        "{text}"
    );
}

#[test]
fn a_part_that_cant_be_listed_says_why() {
    let mut app = on_factory();
    app.update(Msg::Projects(Err("no factory `acme`".into())));
    app.update(Msg::Routines(RoutinesMsg::Failed(
        RoutineCall::Load,
        "forge: refused".into(),
    )));
    app.routines.list = None;
    let text = drawn_on(&mut app, &Line::Secret("STRIPE_TEST_KEY".into()));
    let words = flat(&text);
    assert!(
        words.contains("× can't list them: no factory `acme`"),
        "{text}"
    );
    assert!(
        words.contains("× can't list them: forge: refused"),
        "{text}"
    );
}
