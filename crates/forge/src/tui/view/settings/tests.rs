use crate::tui::app::{App, Effect, Focus, Msg, Request, Screen};
use crate::tui::keys::tests::press;
use crate::tui::mouse::tests::click_on;
use crate::tui::secrets::SecretsMsg;
use crate::tui::secrets::tests::{secret, server};
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::{on_factory, select as select_line};
use crate::tui::settings::models::{Reply, Status};
use crate::tui::settings::tests::{on_settings, select};
use crate::tui::settings::{Display, Setting};
use crate::tui::theme::Theme;
use crate::tui::view::tests::{beside, flat, screen};
use forge_proto::McpConnect;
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

/// A factory with nothing Settings can change: This Mac's lines are all
/// there are.
pub(in crate::tui::view) fn fresh() -> App {
    let mut app = on_settings();
    app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
    app
}

/// A reason of `rows` rows in the value column of 60 columns.
fn long(rows: usize) -> String {
    let words: Vec<String> = (1..=rows)
        .map(|n| format!("part-{n:02}-of-the-reason"))
        .collect();
    words.join(" ")
}

/// A few of each, and why the last of this Mac's settings can't be read in
/// more rows than a small screen has.
fn tall() -> App {
    let mut app = on_factory();
    app.update(Msg::MacSettings(Err(long(30))));
    app
}

/// Where a click or reading on placed the page it stays, unless the line
/// the keys are on isn't whole there anymore.
#[test]
fn an_answer_moves_the_page_only_if_the_picked_line_isnt_whole_on_it() {
    for (why, stays) in [("no", true), (long(60).as_str(), false)] {
        let mut app = on_factory();
        sized(&mut app, 80, 24);
        app.settings.selected = Line::Mac(Setting::AfterLimit);
        app.settings.read = Some(0);
        app.update(Msg::MacSettings(Err(why.into())));
        assert_eq!(app.settings.read.is_some(), stays, "{why}");
        assert!(screen(&app, 80, 24).contains("× "), "{why}: on screen");
    }
}

#[test]
fn a_page_read_on_past_the_picked_line_stays_when_an_answer_comes() {
    let mut app = on_factory();
    let secrets = (1..=40).map(|n| secret(&format!("SECRET_{n}"), false));
    app.update(Msg::Secrets(SecretsMsg::Listed(
        secrets.collect(),
        Vec::new(),
    )));
    sized(&mut app, 80, 24);
    app.settings.selected = Line::Mac(Setting::AfterLimit);
    app.settings.read = Some(30);
    assert!(!crate::tui::view::settings_picked_shown(&app));
    app.update(Msg::MacSettings(Err(long(30))));
    assert_eq!(app.settings.read, Some(30));
}

/// 40 secrets at 80×24, the models as `status` says, after a click on the
/// secret `name`. What's said of it stands under them all, so one far from
/// the last is on the top row then, and the last one near the foot.
fn clicked(status: Status, name: &str) -> App {
    let mut app = on_factory();
    app.settings.models.status = status;
    click(app, name)
}

/// `app` with 40 secrets and a click on `name`, as in [`clicked`].
fn click(mut app: App, name: &str) -> App {
    app.update(secrets_numbered(1..=40));
    sized(&mut app, 80, 24);
    app.settings.selected = Line::Secret(name.into());
    let (rows, _) = page_text(&app);
    let named = |row: &String| row.trim_start().starts_with(name);
    let row = rows.iter().position(named).expect("on the page");
    app.settings.read = Some(row);
    click_on(&mut app, name);
    assert_eq!(app.settings_line(), Line::Secret(name.into()));
    assert!(app.settings.read.is_some() && whole(&app));
    app
}

/// Whether the lit line is whole on screen.
fn whole(app: &App) -> bool {
    crate::tui::view::settings_whole(app, &app.settings_line())
}

fn secrets_numbered(numbers: impl Iterator<Item = u32>) -> Msg {
    let secrets = numbers.map(|n| secret(&format!("SECRET_{n:02}"), false));
    Msg::Secrets(SecretsMsg::Listed(secrets.collect(), Vec::new()))
}

/// What happens to an app, by name.
type Change = (&'static str, fn(&mut App));

/// The models stand over the secrets: they grow and shrink as they load, and
/// so does why they can't be read.
#[test]
fn the_clicked_line_stays_on_screen_when_the_models_change() {
    let first = "SECRET_05";
    // On the top row, and what's over it gets shorter.
    let shrinks: [Change; 4] = [
        ("there's no factory", |app| {
            app.update(Msg::NoFactory(crate::tui::new_factory::tests::in_shop()));
        }),
        ("they load again", |app| {
            app.load_models();
        }),
        ("the connection is lost", |app| {
            app.update(Msg::Disconnected);
        }),
        ("there's a new connection", |app| {
            app.update(Msg::Connected {
                daemon: "1".into(),
                factory: "acme".into(),
            });
        }),
    ];
    for (what, change) in shrinks {
        let mut app = clicked(Status::Unavailable(long(12)), first);
        change(&mut app);
        assert!(whole(&app), "{what}");
    }
    // `loading…` has a row more than a short reason; near the foot, a long
    // one pushes the line out.
    for (name, why) in [(first, "no".to_string()), ("SECRET_40", long(30))] {
        let mut app = clicked(Status::Loading, name);
        let Effect::Request(Request::Models(call)) = app.load_models() else {
            panic!("it asks for the models");
        };
        assert!(app.settings.read.is_some(), "nothing moved yet");
        app.update(Msg::Models(call, Reply::Read(Err(why.clone()))));
        assert!(whole(&app), "{why}");
    }
    // The first factory brings the models, which push a line near the foot.
    let mut app = on_factory();
    app.update(Msg::NoFactory(crate::tui::new_factory::tests::in_shop()));
    let mut app = click(app, "SECRET_40");
    app.update(Msg::Connected {
        daemon: "1".into(),
        factory: "acme".into(),
    });
    assert!(whole(&app), "a factory is there");
}

#[test]
fn the_clicked_line_stays_on_screen_when_the_list_gets_shorter() {
    let name = "SECRET_20";
    for (what, left) in [
        ("over it", 11..=40),
        ("under it", 1..=20),
        ("on both sides", 18..=22),
    ] {
        let mut app = clicked(Status::Loading, name);
        app.update(secrets_numbered(left));
        assert_eq!(app.settings_line(), Line::Secret(name.into()), "{what}");
        assert!(whole(&app), "{what}");
    }
    // Its own line went: another has the keys, in view.
    let mut app = clicked(Status::Loading, name);
    app.update(secrets_numbered(1..=5));
    assert!(whole(&app));
}

/// Names come from the factory's files, and a reason or an address from a
/// server: none of them can draw anything but its words.
#[test]
fn no_control_codes_are_drawn_from_a_file_or_a_server() {
    const CODE: &str = "\u{1b}[2J\u{1b}[31m\u{7}";
    let named = |name: &str| format!("{name}{CODE}_X");
    let mut app = on_factory();
    let mut key = secret(&named("KEY"), true);
    key.used_by[0].bot = named("qa");
    key.used_by[0].commands = vec![named("npm test"), named("make")];
    let connect = McpConnect::Values(vec![named("DB_USER")]);
    let mut db = server(&named("db"), connect);
    db.reach = named("https://db.example/");
    db.last_error = Some(named("401"));
    app.update(Msg::Secrets(SecretsMsg::Listed(vec![key], vec![db])));
    let mut drawn = Vec::new();
    for line in app.settings_lines() {
        app.settings.selected = line.clone();
        drawn.push(sized(&mut app, 80, 60));
        if matches!(line, Line::Secret(_) | Line::Server(_)) {
            press(&mut app, KeyCode::Enter);
            drawn.push(screen(&app, 80, 60));
            press(&mut app, KeyCode::Esc);
            let why = named("refused");
            app.update(Msg::Secrets(SecretsMsg::Failed { line, why }));
            drawn.push(screen(&app, 80, 60));
        }
    }
    app.update(Msg::Secrets(SecretsMsg::Unlisted(named("unread"))));
    drawn.push(screen(&app, 80, 60));
    let all = drawn.join("\n");
    for name in [
        "KEY_X:",
        "qa_X · npm test_X",
        "for qa_X",
        "db_X DB_USER_X:",
        "https://db.example/_X",
        "× failed: 401_X",
        "× refused_X",
        "can't be read: unread_X",
    ] {
        assert!(all.contains(name), "{name}: {all}");
    }
    for code in ["\u{1b}", "\u{7}", "[2J", "[31m"] {
        assert!(!all.contains(code), "{code:?}: {all}");
    }
}

/// The factory with a secret that 40 commands get, between two others:
/// more rows under a line than two screens hold.
pub(in crate::tui::view) fn much_used() -> App {
    let mut app = on_factory();
    let mut used = secret("USED", true);
    used.used_by[0].commands = (1..=40).map(|n| format!("make step-{n}")).collect();
    let secrets = vec![secret("BEFORE", false), used, secret("ZULU", false)];
    let servers = app.secrets.servers.clone();
    app.update(Msg::Secrets(SecretsMsg::Listed(secrets, servers)));
    app
}

/// The page `app` shows, row by row as text without the selection's mark,
/// and the rows of it on screen.
fn page_text(app: &App) -> (Vec<String>, std::ops::Range<usize>) {
    let room = super::ground(app, crate::tui::view::page(app));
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
/// it, and ↑ from there back does too, at heights from 10
/// rows over the prompt, where only rows no line stands on lie between some lines.
#[test]
fn walking_down_and_back_up_shows_every_row_at_any_height() {
    for (name, fixture) in [
        ("loading", on_settings as fn() -> App),
        ("a few of each", on_factory),
        ("nothing to change but This Mac's", fresh),
        ("a secret 40 commands get", much_used),
        ("a failure taller than the screen", tall),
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
                        // ↑ on the first line reads up to the page's top.
                        seen(&app, &mut rows);
                        press(&mut app, KeyCode::Up);
                        seen(&app, &mut rows);
                    }
                    for _ in 0..200 {
                        seen(&app, &mut rows);
                        let before = (app.settings_line(), app.settings.read);
                        let (_, was) = page_text(&app);
                        press(&mut app, code);
                        if (app.settings_line(), app.settings.read) == before {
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
        app.update(Msg::MacSettings(Err(long(60))));
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        select(&mut app, Setting::AfterLimit);
        press(&mut app, KeyCode::Down);
        app
    };
    let mut app = read_past();
    assert!(app.settings.read.is_some(), "read on past its first row");
    assert!(!crate::tui::view::settings_picked_shown(&app));
    assert_eq!(hint_line(&app), "↑/↓ setting · tab ask · esc back");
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
        assert_eq!(pressed.settings.read, None, "{key:?}: the line again");
        assert!(crate::tui::view::settings_picked_shown(&pressed));
    }
    press(&mut app, KeyCode::Up);
    assert!(crate::tui::view::settings_picked_shown(&app), "back to it");
    assert_eq!(app.settings_line(), Line::Mac(Setting::AfterLimit));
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
    for (width, height) in [(80, 24), (130, 50), (60, 20)] {
        app.update(Msg::Resized { width, height });
        for line in app.settings_lines() {
            app.settings.selected = line.clone();
            let drawn = screen(&app, width, height);
            let rows: Vec<&str> = drawn.lines().collect();
            // But for the prompt under it.
            let page = crate::tui::view::page(&app);
            for r in &rows[usize::from(page.y)..usize::from(page.bottom())] {
                if let Err(why) = laid_out(beside(r)) {
                    wrong.push(format!("{width}×{height}, {line:?}: {why}: {r:?}"));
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
    let header = "   factory    chat    activity    used    knowledge  › settings";
    assert_eq!(text.lines().next(), Some(header), "{text}");
    for (mark, name, value) in [("›", "colors", "on"), (" ", "the mouse", "Forge takes it")] {
        assert!(has_row(&text, &row(mark, name, value)), "{name}: {text}");
    }
    assert!(!text.contains("details"), "v and /details switch them");
    press(&mut app, KeyCode::Enter);
    select(&mut app, Setting::Mouse);
    press(&mut app, KeyCode::Enter);
    let text = screen(&app, 80, 24);
    assert!(has_row(&text, &row(" ", "colors", "off")), "{text}");
    assert!(
        has_row(&text, &row("›", "the mouse", "the terminal has it")),
        "{text}"
    );
    assert!(
        has_row(&text, "  Given to the terminal, a drag selects text."),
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
    let mut app = App::with_display(Display::default(), false);
    assert!(colored(&app), "colors on");
    app.settings.colors = false;
    assert!(!colored(&app), "colors off: no color at all");

    let mut app = App::with_display(Display::default(), true);
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    assert!(!colored(&app), "NO_COLOR wins over colors on");
    app.show(Screen::Settings, Focus::Within);
    let text = screen(&app, 80, 24);
    assert!(has_row(&text, &row(" ", "colors", "off")), "{text}");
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
fn a_server_to_connect_says_why_it_failed_and_where_its_token_goes() {
    let mut app = on_factory();
    let text = drawn_on(&mut app, &Line::Server("github".into()));
    let state = row("›", "github", "needs connecting · ×\u{a0}failed");
    for said in [
        "  MCP servers",
        &state,
        "  × failed: 401 Unauthorized",
        "  https://github.example/mcp",
    ] {
        assert!(has_row(&text, said), "{said}: {text}");
    }
    assert!(!text.contains("files.example"), "it needs nothing: {text}");
    assert!(has_row(&text, FILES), "where the rest is: {text}");
}

/// Nobody types what they can't see: the value's row shows however many
/// commands get the secret, and wherever a click had placed the page.
#[test]
fn a_value_is_typed_in_view_however_much_is_said_over_it() {
    for (width, height) in [(60, 20), (80, 24), (164, 44)] {
        for read in [None, Some(4)] {
            let mut app = much_used();
            sized(&mut app, width, height);
            select_line(&mut app, &Line::Secret("USED".into()));
            app.settings.read = read;
            press(&mut app, KeyCode::Enter);
            app.paste("sk_test");
            let text = screen(&app, width, height);
            assert!(text.contains("USED: •••••••▏"), "{read:?}: {text}");
        }
    }
}

/// The page's last row.
const FILES: &str = "  Everything else is in the factory's files. Ask a bot to change it.";

#[test]
fn without_a_factory_only_this_macs_settings_are_there() {
    let mut app = on_settings();
    app.update(Msg::NoFactory(crate::tui::new_factory::tests::in_shop()));
    app.show(Screen::Settings, Focus::Within);
    let (page, _) = page_text(&app);
    for gone in ["factory's files", "Models", "bots at once"] {
        assert!(!page.join("\n").contains(gone), "{gone}: {page:?}");
    }
    let mac = [
        Setting::Colors,
        Setting::Mouse,
        Setting::Prompt,
        Setting::AfterLimit,
    ];
    let mac = mac.map(Line::Mac);
    assert_eq!(app.settings_lines(), mac, "and no key stops elsewhere");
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
        format!("{}not set here · for developer", " ".repeat(31)),
        "{text}"
    );
}
