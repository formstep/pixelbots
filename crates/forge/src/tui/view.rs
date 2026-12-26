//! Drawing the TUI from its state (spec §17): a header, the screen, a footer
//! with the keys valid right now. Nothing here changes state. Each screen
//! and each part every screen shares has its own module.

mod ask;
mod avatar;
mod chat;
mod chrome;
mod compose;
mod confirm;
mod dialog;
#[cfg(test)]
mod drawn;
pub(super) mod factory;
mod field;
mod first_launch;
mod install;
mod knowledge;
mod links;
mod log;
mod memory;
mod new_factory;
mod on_rule;
mod overview;
mod page_prompt;
mod palette;
mod panes;
mod project;
mod reading;
mod routines;
mod rows;
mod runs;
mod secrets;
mod settings;
mod text;
mod waiting;
mod words;

pub use reading::Reading;
pub use settings::Walk as SettingsWalk;

pub(in crate::tui) use self::chat::Laid;
use self::rows::Row;
use super::app::{App, Focus, Screen};
use super::folds::Line as Steps;
use super::messages::{Place, Spot};
use super::selection::Taken;
use super::settings::lines::Line;
use super::theme::Theme;
use super::yours::Above;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Color;

/// The height from which a screen's parts get blank lines around them, as
/// on the design canvas; a shorter terminal gets every line for content.
const ROOMY: u16 = 30;

/// Whether the parts of a screen that has `area` get blank lines around
/// them. What you write in the prompt takes rows of the screen as it grows;
/// those count here, so that nothing on it jumps as you write on.
fn roomy(app: &App, area: Rect) -> bool {
    is_roomy(area.height + page_prompt::grown(app))
}

/// The same of a screen `height` rows tall, those that what you write takes
/// of it included.
pub fn is_roomy(height: u16) -> bool {
    height >= ROOMY
}

/// Blank columns left and right of a screen's text, the header's and the
/// footer's too, so every screen has one left edge. The row a list is on is
/// lit from the first of them, and its mark stands in the second: never
/// against the edge of what's lit.
const MARGIN: u16 = 3;
/// The mark of the row a list is on, in the [`MARGIN`].
const PICKED: &str = " ›";

/// `area` between its side [`MARGIN`]s: where a screen's text goes.
fn inside(area: Rect) -> Rect {
    Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2),
        ..area
    }
}

/// The width from which a screen's detail stands beside its list, not
/// under it or in its place.
const BESIDE: u16 = 110;

/// Whether a page's detail stands beside its list, as the screen is laid
/// out now.
pub fn beside(app: &App) -> bool {
    page(app).width >= BESIDE
}

/// A list `width` columns wide, the rule after it and the detail beside
/// them, in a screen's `area`. The list starts where the screen's `body`
/// does, under its name; the detail higher, under the `pad` on top.
fn list_and_detail(area: Rect, body: Rect, pad: u16, width: u16) -> [Rect; 3] {
    let [list, rule, detail] = Layout::horizontal([
        Constraint::Length(width),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    let list = Rect {
        y: body.y,
        height: body.height,
        ..list
    };
    let detail = Rect {
        y: detail.y + pad,
        height: detail.height.saturating_sub(pad),
        ..detail
    };
    [list, rule, detail]
}

/// `rows` as those of what a page's keys are on, `width` columns wide; the
/// first is marked, but not while you write under them.
fn lit(app: &App, t: &Theme, rows: Vec<Row>, width: u16) -> Vec<Row> {
    let marked = app.focus != Focus::Typing;
    let rows = rows.into_iter().enumerate().map(|(at, row)| {
        let row = if marked && at == 0 {
            row.marked(PICKED, t.accent)
        } else {
            row
        };
        row.fill(0, width, t.picked)
    });
    rows.collect()
}

/// Where scrolling the chat `by` rows ends up, as it's laid out now.
pub fn scroll_chat(app: &App, by: isize) -> chat::Scrolled {
    chat::scrolled(app, page(app), by)
}

/// The chat's place now, by the message on top even at the newest, so that
/// it stays there while more comes.
pub fn held_place(app: &App) -> Place {
    chat::held(app, page(app))
}

/// The place with `spot`'s message at the top of the chat, as it's laid out
/// now.
pub fn place_of(app: &App, spot: &Spot) -> Place {
    chat::place_of(app, page(app), spot)
}

/// The row of the chat's pane the `line` about a run's steps is on, from
/// its top; less than 0 above it. None where it isn't in the chat.
pub fn row_of_steps(app: &App, line: &Steps) -> Option<isize> {
    chat::row_of_steps(app, page(app), line)
}

/// The place with the `line` about a run's steps on `row` of the chat's
/// pane, or the last such line of its run if that one isn't there anymore.
pub fn place_with_steps(app: &App, line: &Steps, row: isize) -> Option<Place> {
    chat::place_with_steps(app, page(app), line, row)
}

/// The place with the first row of what's loaded at the top of the chat.
pub fn first_place(app: &App) -> Place {
    chat::first_place(app, page(app))
}

/// The place with what's said of older messages at the top of the chat.
pub fn place_of_older(app: &App) -> Place {
    chat::place_of_older(app, page(app))
}

/// What there is of yours above what the chat shows, as it's laid out now;
/// none where nothing goes through your messages.
pub fn above_of_yours(app: &App) -> Option<Above> {
    chat::above_of_yours(app, page(app))
}

/// The place with your next message at the top of the chat, or the newest;
/// none where nothing goes through your messages.
pub fn next_of_yours(app: &App) -> Option<Place> {
    chat::next_of_yours(app, page(app))
}

/// Whether the chat has more rows than it shows, so pgup/pgdn scroll them.
pub fn chat_scrolls(app: &App) -> bool {
    chat::scrolls(app, page(app))
}

/// Whether the first row of message `id` is in view in the open chat.
pub fn message_starts_in_view(app: &App, id: &str) -> bool {
    chat::message_starts_in_view(app, page(app), id)
}

/// The chat's place without blank rows above its first one, if it has any.
pub fn without_blanks(app: &App) -> Option<Place> {
    chat::without_blanks(app, page(app))
}

/// `/install`'s form as the chat shows it now: all its rows, and how many
/// the chat has room for. The keys scroll it and know its end by it, so
/// what's read is what was drawn.
pub fn install_window(app: &App) -> (usize, usize) {
    chat::install_window(app, page(app))
}

/// Which rows of what the open project is about show, as it's laid out now.
pub fn about_reading(app: &App) -> Reading {
    project::about::reading(app, page(app))
}

/// Which rows of the lit file of the open project show, as it's laid out now.
pub fn project_file_reading(app: &App) -> Reading {
    project::files::reading(app, page(app))
}

/// How many projects the page of them all shows, as it's laid out now.
pub fn overview_shown(app: &App) -> usize {
    overview::shown(app, page(app))
}

/// Whether the runs' page shows the selected run's steps only in part, so
/// pgup/pgdn scroll them.
pub fn steps_scroll(app: &App) -> bool {
    runs::window(app, page(app)).is_some_and(|w| !w.fits())
}

/// Which rows of what's picked in the factory page's list show beside it or
/// in its place, as it's laid out now; none where it doesn't show.
pub fn factory_reading(app: &App) -> Option<Reading> {
    factory::reading(app, page(app))
}

/// Which rows of the selected document on the Knowledge screen show, as it's
/// laid out now.
pub fn document_reading(app: &App) -> Reading {
    knowledge::reading(app, page(app))
}

/// The columns your text has in the composer, as the screen is laid out
/// now: `↑` and `↓` move by the rows it makes there.
pub fn composer_width(app: &App) -> usize {
    page_prompt::columns(body(app))
}

/// Whether the prompt is drawn, empty, and names the commands itself, as
/// it's laid out now.
pub fn prompt_names_commands(app: &App) -> bool {
    app.prompt_shown() && compose::names_commands(app, composer_width(app))
}

/// The columns your text has in a form's field, as it's laid out now: `↑`
/// and `↓` move by the rows it makes there.
pub fn form_width(app: &App) -> usize {
    dialog::form_width(body(app))
}

/// The first of the selected run's steps shown a page on (`down`) or
/// back, as the runs' page is laid out now; `None` for the newest at the
/// bottom, which then follows new steps.
pub fn steps_paged(app: &App, down: bool) -> Option<usize> {
    runs::window(app, page(app)).and_then(|w| w.paged(down))
}

/// The first of the selected run's steps shown `by` steps on, or back when
/// it's less than 0, as the runs' page is laid out now; `None` as in
/// [`steps_paged`].
pub fn steps_moved(app: &App, by: isize) -> Option<usize> {
    runs::window(app, page(app)).and_then(|w| w.moved(by))
}

/// What `↓` (`down`) or `↑` does on the Settings screen as it's laid out
/// now: move to the next line, or read on past rows no line stands on.
pub fn settings_walk(app: &App, down: bool) -> SettingsWalk {
    settings::walk(app, page(app), down)
}

/// The Settings page's row on top once `line`, clicked on row `y`, is
/// selected, so that it stays under the pointer.
pub fn settings_top_for(app: &App, line: &Line, y: u16) -> usize {
    settings::top_for(app, page(app), line, y)
}

/// Whether the Settings screen's selected line is on screen now, so that
/// keys can act on it.
pub fn settings_picked_shown(app: &App) -> bool {
    settings::picked_shown(app, page(app))
}

/// Whether every row of the Settings screen's selected line is on screen
/// now, what came of `⏎` on it included.
pub fn settings_picked_whole(app: &App) -> bool {
    settings::picked_whole(app, page(app))
}

/// The screen's body in the terminal as it is now.
fn body(app: &App) -> Rect {
    let all = Rect::new(0, 0, app.panes.width, app.panes.height);
    let [_, _, body, _, _] = parts(all);
    body
}

/// The body without the prompt under it: what a page has of the terminal
/// as it is now.
fn page(app: &App) -> Rect {
    page_prompt::page(app, body(app))
}

/// The header and its rule, the screen's body, the footer's rule and the
/// footer.
fn parts(area: Rect) -> [Rect; 5] {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area)
}

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let t = Theme::shown(app.settings.colored());
    draw_in(frame, app, &t);
    solid(frame.buffer_mut());
    if let Some(selection) = app.selection.as_ref().filter(|s| !s.is_click()) {
        // What's lit is what's copied.
        for Taken { y, columns, .. } in selection.cells(frame.buffer_mut(), &app.spots) {
            let row = Rect::new(columns.start, y, columns.len().try_into().unwrap_or(0), 1);
            let row = row.intersection(frame.area());
            frame.buffer_mut().set_style(row, t.picked);
        }
    }
}

/// Leave out the characters drawn in the color they stand on, as those of
/// a [`Theme::solid`] bar are: all that could show of one is where the font
/// draws it past its cell, a notch in the bar.
fn solid(buffer: &mut Buffer) {
    for cell in &mut buffer.content {
        if cell.fg == cell.bg && cell.fg != Color::Reset {
            cell.set_symbol(" ");
        }
    }
}

fn draw_in(frame: &mut Frame<'_>, app: &App, t: &Theme) {
    draw_page(frame, app, t);
    if let Some(open) = &app.dialog {
        let [_, _, body, _, _] = parts(frame.area());
        dialog::dialog(frame, app, open, t, body);
    }
}

fn draw_page(frame: &mut Frame<'_>, app: &App, t: &Theme) {
    app.spots.clear();
    // The TUI's own background, whatever the terminal's theme is.
    let area = frame.area();
    frame.buffer_mut().set_style(area, t.canvas);
    let [header, under, body, over, footer] = parts(area);
    chrome::header(frame, app, t, header, under);
    chrome::hrule(frame, t, over);
    draw_body(frame, app, t, [body, over]);
    // Last, as it says of the bots what the page doesn't.
    chrome::footer(frame, app, t, footer);
}

/// The screen in its `body`, over the `footer`'s rule.
fn draw_body(frame: &mut Frame<'_>, app: &App, t: &Theme, [body, footer]: [Rect; 2]) {
    if app.nothing_to_show() {
        let pad = u16::from(body.height >= ROOMY);
        let mut rows = vec![Row::blank(); usize::from(pad)];
        rows.push(Row::text(MARGIN, "No factory yet.", t.strong));
        rows.push(Row::text(
            MARGIN,
            "The first tab asks what it needs to make one.",
            t.muted,
        ));
        rows::paint(frame, body, &rows);
        return;
    }
    if let Some(form) = app.new_factory_form() {
        return new_factory::new_factory(frame, app, form, t, body);
    }
    let parts = [body, footer];
    page_prompt::over(frame, app, t, parts, |frame, page| match app.screen {
        Screen::Chat | Screen::Card => chat::chat(frame, app, t, page),
        Screen::Project => project::project(frame, app, t, page),
        Screen::ProjectFiles => project::files::files(frame, app, t, page),
        Screen::About => project::about::about(frame, app, t, page),
        Screen::Factory => factory::factory(frame, app, t, page),
        Screen::Knowledge => knowledge::knowledge(frame, app, t, page),
        Screen::Waiting => waiting::waiting(frame, app, t, page),
        Screen::Projects => overview::overview(frame, app, t, page),
        Screen::Memory => memory::memory(frame, app, t, page),
        Screen::Settings => settings::settings(frame, app, t, page),
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::replies::tests::piece;
    use crate::tui::activity::tests::{call, called, event};
    use crate::tui::app::tests::{message, posted};
    use crate::tui::app::{Msg, Part};
    use crate::tui::keys::asks::tests::{ask, budget_ask, show, trust_ask};
    use crate::tui::keys::tests::run;
    use crate::tui::projects::tests::{listed, project, shop};
    use crate::tui::spots::Target;
    use forge_proto::{
        Ask, BotInfo, BotStatus, Keep, RunDelta, RunDetail, RunStatus, StepInfo, StepKind,
        StepStatus,
    };
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;

    pub(crate) fn buffer(app: &App, t: &Theme, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw_in(f, app, t)).unwrap();
        terminal.backend().buffer().clone()
    }

    pub(crate) fn screen(app: &App, width: u16, height: u16) -> String {
        buffer(app, &Theme::color(), width, height)
            .content()
            .chunks(usize::from(width))
            .map(|row| {
                row.iter()
                    .map(ratatui::buffer::Cell::symbol)
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Where the cursor is in `app` drawn `width` by `height`, if it shows
    /// one.
    pub(crate) fn cursor(app: &App, width: u16, height: u16) -> Option<Position> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw_in(f, app, &Theme::color())).unwrap();
        // Hidden, it stays where it began, and nothing is written there.
        let at = terminal.get_cursor_position().unwrap();
        (at != Position::ORIGIN).then_some(at)
    }

    /// Where the composer is in `app` drawn `width` by `height`, if it has
    /// one: the cells a click on goes to it.
    pub(crate) fn composer_area(app: &App, width: u16, height: u16) -> Option<Rect> {
        buffer(app, &Theme::color(), width, height);
        let its = |at: &Position| matches!(app.spots.at(*at), Some(Target::Composer { .. }));
        let cells: Vec<Position> = Rect::new(0, 0, width, height)
            .positions()
            .filter(its)
            .collect();
        let (first, last) = (cells.first()?, cells.last()?);
        let (wide, tall) = (last.x - first.x + 1, last.y - first.y + 1);
        Some(Rect::new(first.x, first.y, wide, tall))
    }

    /// The words of a drawn screen on one line, however they wrapped: those
    /// right of its list where that has some beside it.
    pub(crate) fn flat(text: &str) -> String {
        let under = text.lines().nth(2).unwrap_or_default();
        let edge = under.chars().position(|c| c == '│');
        let right = |row: &'_ str| -> usize {
            let at = edge.and_then(|edge| row.char_indices().nth(edge));
            at.filter(|(_, c)| *c == '│').map_or(0, |(at, _)| at)
        };
        let rows = text.lines().map(|row| &row[right(row)..]);
        let words: Vec<&str> = rows
            .flat_map(|row| row.split(|c: char| c.is_whitespace() || "│├┬┴─━".contains(c)))
            .filter(|w| !w.is_empty())
            .collect();
        words.join(" ")
    }

    pub(crate) fn bot(id: &str, status: BotStatus, run: Option<u64>) -> BotInfo {
        BotInfo {
            id: id.into(),
            name: id.into(),
            description: "writes and fixes the code".into(),
            status,
            run,
            card: None,
            notes: 0,
        }
    }

    /// developer at work, qa and Travis, who leads, with `shop` the one
    /// project.
    pub(super) fn app() -> App {
        let mut app = App::default();
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        app.update(listed(vec![shop(&["developer", "qa"])]));
        let travis = BotInfo {
            name: "Travis".into(),
            ..bot("lead", BotStatus::Idle, None)
        };
        app.update(Msg::Bots(vec![
            bot("developer", BotStatus::Running, Some(3)),
            bot("qa", BotStatus::Idle, None),
            travis,
        ]));
        app
    }

    /// The same in `shop`'s chat.
    pub(super) fn in_shop() -> App {
        let mut app = app();
        app.open("shop");
        app
    }

    #[test]
    fn an_ask_shows_in_place_with_its_five_answers() {
        let mut app = app();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Waiting)]));
        show(
            &mut app,
            vec![ask(
                7,
                "all",
                "npx playwright test web/tests/orders.spec.ts \u{1b}[2J; rm -rf build/cache",
                &["npx playwright test …"],
            )],
        );
        for (width, height) in [(80, 24), (90, 26), (164, 40)] {
            let text = screen(&app, width, height);
            let flat = flat(&text);
            assert!(flat.contains("developer wants to run a command"), "{text}");
            assert!(
                !text.contains('\u{1b}'),
                "escapes from a bot never reach the terminal"
            );
            assert!(
                flat.contains("rm -rf build/cache"),
                "the whole command shows:\n{text}"
            );
            assert!(
                flat.contains("in /code/shop reason check the fix as you, on this Mac"),
                "{text}"
            );
            for answer in [
                "1 allow once",
                "2 allow for this run · recommended",
                "3 always allow `npx playwright test …` for developer, on this Mac",
                "4 always allow, and share with the team · proposes developer's bot.toml",
                "n deny",
                "e edit the command first",
            ] {
                assert!(
                    flat.contains(answer),
                    "{answer} missing at {width}x{height}:\n{text}"
                );
            }
            let footer = text.lines().last().expect("a footer");
            let same = footer.contains("y allow for this run");
            assert!(same == (width > 90), "`2` on the card does it: {footer}");
            let keys = "n deny   e edit   esc later  ";
            assert!(footer.contains(keys), "{footer}");
            let end = "e edit the command first Answer developer's request above";
            assert!(flat.replace("▌ ", "").contains(end), "{text}");
        }
    }

    #[test]
    fn a_capped_ask_offers_only_once_and_deny() {
        let mut app = app();
        let mut capped = ask(7, "all", "curl x", &["curl …"]);
        if let Ask::Permission(p) = &mut capped.ask {
            p.keep = Keep::OnlyOnce("a factory policy asks each time for `curl x`".into());
        }
        show(&mut app, vec![capped]);
        let flat = flat(&screen(&app, 80, 24));
        assert!(
            flat.contains("only once or deny: a factory policy asks each time"),
            "{flat}"
        );
        for kept in ["this run", "always allow", "share with the team", "1–4"] {
            assert!(!flat.contains(kept), "{kept} isn't offered: {flat}");
        }
    }

    #[test]
    fn chat_fits_80_by_24_with_header_messages_and_footer() {
        let mut app = in_shop();
        app.update(listed(vec![
            project("web", &[]),
            shop(&["developer", "qa"]),
        ]));
        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
        app.update(posted(
            1,
            &message(1, "shop", "you", "you", "fix the build"),
        ));
        app.update(Msg::Delta(RunDelta {
            channel: "shop".into(),
            ..piece("run-1", 0, "On it, looking at")
        }));
        let text = screen(&app, 80, 24);
        let rows: Vec<&str> = text.lines().collect();
        assert!(
            rows[0].starts_with("   ✹ Travis  projects  knowledge  factory  settings"),
            "{}",
            rows[0]
        );
        assert!(rows[0].ends_with("◆ 0 waiting   acme"), "{}", rows[0]);
        assert!(
            rows[1].starts_with("─────────────━━━━━━━━──"),
            "the current screen is underlined: {}",
            rows[1]
        );
        assert_eq!(rows[2], "   shop · chat");
        assert_eq!(text.matches("✹ Travis").count(), 1, "its tab says it");
        assert!(text.contains("fix the build"));
        assert!(text.contains("developer  ● writing\n"), "{text}");
        assert!(!text.contains("run #"), "run numbers are details: {text}");
        assert!(text.contains("On it, looking at▍"));
        let asks = "\n   Ask Travis for something · @ another bot · / commands\n";
        assert!(text.contains(asks), "{text}");
        assert!(
            rows[23].starts_with("   ⏎ send   esc back   ^c stop run  "),
            "a narrow footer has its keys, then the state: {}",
            rows[23]
        );
        let wide = screen(&app, 180, 40);
        let all = "   ⏎ send   esc back   ^c stop run   ↑ reuse your last message   ⇧tab hide  ";
        let wide_footer = wide.lines().last().unwrap();
        assert!(wide_footer.starts_with(all), "{wide}");
        assert!(rows[23].contains("● Forge is on"), "{}", rows[23]);
        app.switch_details();
        let text = screen(&app, 80, 24);
        assert!(text.contains("developer  ● writing · run #1"), "{text}");
    }

    #[test]
    fn the_tui_paints_its_own_background_unless_color_is_off() {
        let mut chat = app();
        chat.update(posted(1, &message(1, "all", "you", "you", "fix the build")));
        show(
            &mut chat,
            vec![ask(7, "all", "cargo test", &["cargo test"])],
        );
        let mut runs = app();
        runs.open_part(Part::Runs);
        runs.update(Msg::Runs(vec![run(1, "all", RunStatus::Interrupted)]));
        let board = crate::tui::keys::project::tests::on_board();
        for app in [&chat, &runs, &board] {
            let colored = buffer(app, &Theme::color(), 120, 32);
            assert!(
                colored.content().iter().all(|c| c.bg != Color::Reset),
                "no cell is left to the terminal's theme"
            );
            let plain = buffer(app, &Theme::plain(), 120, 32);
            assert!(
                plain
                    .content()
                    .iter()
                    .all(|c| c.bg == Color::Reset && c.fg == Color::Reset),
                "NO_COLOR sets no color at all"
            );
        }
    }

    #[test]
    fn a_bots_message_has_its_avatar_its_run_and_what_it_did() {
        let mut app = in_shop();
        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
        let mut first = message(10, "shop", "developer", "bot", "I'll run the tests.");
        first.run_id = Some("r1".into());
        let mut second = message(30, "shop", "developer", "bot", "Fixed.");
        second.run_id = Some("r1".into());
        app.update(posted(10, &first));
        app.update(posted(30, &second));
        app.update(Msg::Activity(vec![
            called(1, 20, "r1", "run_command", "cargo test"),
            called(2, 40, "r1", "read_file", "src/lib.rs"),
        ]));
        app.switch_details();
        let text = screen(&app, 120, 32);
        let rows: Vec<&str> = text.lines().collect();
        let at = |needle: &str| rows.iter().position(|r| r.contains(needle)).unwrap();
        assert!(text.contains("\n   ✢ developer "), "{text}");
        assert!(text.contains("\n   │ I'll run the tests."), "{text}");
        assert!(text.contains(" · run #1"), "{text}");
        assert!(text.contains("\n     run      cargo test"), "{text}");
        assert!(
            at("run      cargo test") < at("Fixed.") && at("Fixed.") < at("read     src/lib.rs"),
            "each call is under the message before it:\n{text}"
        );
    }

    #[test]
    fn notices_are_one_muted_line_and_a_card_isnt_repeated() {
        let mut app = app();
        let asked = "developer asks to run `cargo test` (reason: check the fix). It waits for \
                     your answer: in the TUI, or `forge approval show 7`, then `forge \
                     approval resolve 7 once|deny` (only once: it's a test).";
        let mut notice = message(1, "all", "forge", "forge", asked);
        notice.run_id = Some("r1".into());
        notice.approval = Some(forge_proto::ApprovalNotice::Asks {
            id: 7,
            what: "developer asks to run `cargo test`".into(),
        });
        app.update(posted(1, &notice));
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        let text = screen(&app, 120, 32);
        assert!(!text.contains("forge approval resolve"), "{text}");
        assert!(!text.contains("asks to run"), "the card says it: {text}");

        let mut answer = message(2, "all", "forge", "forge", "You allowed `cargo test` once.");
        answer.run_id = Some("r1".into());
        answer.approval = Some(forge_proto::ApprovalNotice::Answers { id: 7 });
        app.update(posted(2, &answer));
        app.update(Msg::Asks(Vec::new()));
        app.update(Msg::Answered {
            id: 7,
            reply: Ok(()),
        });
        let text = screen(&app, 120, 32);
        assert!(text.contains(" · you allowed `cargo test` once"), "{text}");
        assert!(
            !text.contains("asks to run"),
            "one line for ask and answer:\n{text}"
        );
        assert!(!text.contains("is approved"), "{text}");
    }

    #[test]
    fn a_shell_command_shows_in_a_block_with_how_it_ended() {
        let mut app = app();
        let ran = message(
            1,
            "all",
            "you",
            "shell",
            "$ cargo test\nrunning 1 test\n[exit code 101]",
        );
        app.update(posted(1, &ran));
        let text = screen(&app, 120, 32);
        assert!(text.contains("· ! shell"), "{text}");
        assert!(text.contains("▌ $ cargo test"), "{text}");
        assert!(text.contains("  │ running 1 test"), "{text}");
        assert!(text.contains("exit 101"), "{text}");
        assert!(!text.contains("[exit code"), "{text}");
    }

    #[test]
    fn a_bot_chat_says_what_the_bot_does() {
        let mut app = app();
        app.open("@developer");
        app.focus = Focus::Navigating;
        let text = screen(&app, 120, 32);
        let top = "\n   developer\n   writes and fixes the code\n";
        assert!(text.contains(top), "over the whole width: {text}");
    }

    /// What you write in a bot's own chat goes to it without its name.
    #[test]
    fn an_empty_chat_says_who_reads_what_you_write() {
        let mut app = app();
        for (chat, asks) in [
            ("all", "Ask Travis for something · @ another bot"),
            ("shop", "Ask Travis for something · @ another bot"),
            ("@developer", "Ask developer for something · /"),
        ] {
            app.open(chat);
            let text = flat(&screen(&app, 120, 32));
            assert!(text.contains("loading what was said…"), "{text}");
            assert!(!text.contains("Nothing here yet."), "{text}");
            crate::tui::messages::tests::none_said(&mut app, chat);
            let text = flat(&screen(&app, 120, 32));
            assert!(text.contains("Nothing here yet."), "{text}");
            assert!(!text.contains("every bot"), "{text}");
            assert!(text.contains(asks), "{text}");
        }
    }

    #[test]
    fn a_bar_is_a_background_with_no_character_on_it() {
        let mut app = in_shop();
        app.update(posted(1, &message(1, "shop", "developer", "bot", "Done.")));
        app.update(posted(2, &message(2, "shop", "you", "you", "Thanks.")));
        let marked = buffer(&app, &Theme::color(), 120, 32);
        let mut shown = marked.clone();
        solid(&mut shown);
        let mut bars = 0;
        for (before, after) in marked.content().iter().zip(shown.content()) {
            assert_eq!((before.fg, before.bg), (after.fg, after.bg));
            if "│▌".contains(before.symbol()) {
                bars += 1;
                assert_eq!(after.symbol(), " ", "a line of its own background");
            } else {
                assert_eq!(after.symbol(), before.symbol(), "nothing else goes");
            }
        }
        assert_eq!(bars, 3, "a bot's bar, and yours beside your name too");
        let plain = buffer(&app, &Theme::plain(), 120, 32);
        let mut kept = plain.clone();
        solid(&mut kept);
        assert_eq!(plain, kept, "without color the characters are all there is");
    }

    pub(crate) fn step(
        n: u32,
        kind: StepKind,
        tool: Option<&str>,
        summary: &str,
        status: StepStatus,
    ) -> StepInfo {
        StepInfo {
            n,
            kind,
            tool: tool.map(String::from),
            status,
            started_at_ms: 0,
            finished_at_ms: None,
            summary: Some(summary.into()),
            secrets: Vec::new(),
        }
    }

    /// A run's three steps: one finished, one failed, one whose outcome is
    /// unknown.
    pub(crate) fn detail(run: &forge_proto::RunSummary) -> RunDetail {
        RunDetail {
            run: run.clone(),
            steps: vec![
                step(
                    1,
                    StepKind::ModelCall,
                    None,
                    "Claude Code (sonnet)",
                    StepStatus::Finished,
                ),
                step(
                    2,
                    StepKind::ToolCall,
                    Some("run_command"),
                    "run_command cargo test\u{1b}[2J",
                    StepStatus::Failed,
                ),
                step(
                    3,
                    StepKind::ToolCall,
                    Some("write_file"),
                    "write_file src/lib.rs",
                    StepStatus::Unknown,
                ),
            ],
            config_snapshot: "a1c4e02".into(),
            workspace: Some("/code/shop".into()),
            said: None,
        }
    }

    #[test]
    fn a_budget_ask_shows_what_going_on_grants() {
        let mut app = app();
        show(&mut app, vec![budget_ask(5, "all")]);
        let text = screen(&app, 90, 24);
        assert!(
            flat(&text).contains("developer reached its tool-call budget (2 calls) · run #1"),
            "{text}"
        );
        assert!(text.contains("y  go on with 2 more tool calls"), "{text}");
        assert!(text.contains("n  stop the run"), "{text}");
    }

    #[test]
    fn a_trust_ask_says_which_file_and_what_each_key_does() {
        let mut app = app();
        show(
            &mut app,
            vec![trust_ask(6, forge_proto::TrustChange::Deleted)],
        );
        let text = screen(&app, 90, 24);
        assert!(
            flat(&text).contains("bots/developer/bot.toml was deleted outside Forge"),
            "{text}"
        );
        assert!(text.contains("y  accept the deletion"), "{text}");
        assert!(text.contains("n  keep it"), "{text}");
    }

    #[test]
    fn the_log_tab_shows_events_in_words() {
        let mut app = app();
        app.open_part(Part::Runs);
        app.factory.part = Part::Log;
        assert!(screen(&app, 80, 24).contains("Loading the log"));
        let failed = forge_proto::ToolCalled {
            run: 3,
            status: forge_proto::StepStatus::Failed,
            ..call("r3", "run_command", "cargo test")
        };
        let tool = event(9, 0, &failed);
        let granted = forge_proto::EventRecord {
            seq: 10,
            kind: "run.granted".into(),
            data: serde_json::json!({
                "run_id": "r3",
                "grant": r#"{"kind":"files","op":"read","mode":"always"}"#,
            }),
            ..tool.clone()
        };
        app.update(Msg::Log {
            search: String::new(),
            events: vec![tool, granted],
        });
        let text = screen(&app, 90, 24);
        assert!(
            text.contains("tool.called         run #3        run cargo test · failed"),
            "{text}"
        );
        assert!(
            text.contains("run.granted         run #3        may read files for the rest"),
            "{text}"
        );
        assert!(!text.contains('{'), "no JSON: {text}");
        app.log.typing = Some("cargo".into());
        assert!(screen(&app, 90, 24).contains("find: cargo▍"));
    }
}
