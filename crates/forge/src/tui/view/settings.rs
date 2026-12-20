//! The Settings screen (spec §17.2), part by part: This Mac, a line for
//! each of this Mac's display settings with what it is now, and with
//! details on the file that keeps them; then the factory's settings that
//! forged reports, read only, each part with where to change it
//! (`factory`, and `view::secrets` for the secrets and servers). What's
//! said of the selected line stands under its part, and the screen scrolls
//! to keep both in view, and so that moving through the lines shows the
//! text between them too.

mod factory;

use super::Theme;
use super::rows::{Row, paint};
use super::text::{cell, tail_cut, wrap};
use crate::tui::app::{App, Screen};
use crate::tui::panes::SIDEBAR_FROM;
use crate::tui::settings::Setting;
use crate::tui::settings::lines::Line;
use forge::columns::wide;
use forge::text::clean;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// Blank columns left and right of the list.
const MARGIN: u16 = 3;
/// The columns a setting's name takes, before what it is now.
const NAME: usize = 26;
/// Where what's said of a selected line starts.
pub(super) const UNDER: u16 = 2;

pub(super) fn settings(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let inner = Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2),
        ..area
    };
    let size = (usize::from(inner.width), usize::from(inner.height));
    let (page, top) = scrolled(app, t, &app.settings_line(), size);
    paint(frame, inner, &page.rows[top..]);
}

/// The whole screen at `width`, with `line` selected.
fn page(app: &App, t: &Theme, line: &Line, width: usize) -> Page {
    let mut page = Page::new(width);
    mac(&mut page, app, t, line);
    factory::projects(&mut page, app, t, line);
    factory::automations(&mut page, app, t, line);
    super::secrets::secrets(&mut page, app, t, line);
    super::secrets::servers(&mut page, app, t, line);
    factory::files(&mut page, app, t, line);
    page
}

/// The screen with `line` selected, and the row it's drawn from: the top,
/// or as far down as the line and what's said of it need to fit. No key
/// stops on the text between a part's last line and the next line, so
/// where the next line's view would leave some of it out, this line's goes
/// on to the text's end, as far as keeps the line in view.
fn scrolled(app: &App, t: &Theme, line: &Line, (width, height): (usize, usize)) -> (Page, usize) {
    let page = page(app, t, line, width);
    let Some((start, end)) = page.picked else {
        return (page, 0);
    };
    let top_for = |end: usize| end.saturating_sub(height).min(start);
    let Some(text) = page.text_after(start, end) else {
        return (page, top_for(end));
    };
    let mut after = app.settings_lines().into_iter().skip_while(|l| l != line);
    let above_next = after.nth(1).map_or(0, |next| {
        let (page, top) = scrolled(app, t, &next, (width, height));
        page.picked.map_or(0, |(start, _)| start - top)
    });
    let end = if text.len() > above_next {
        text.end
    } else {
        end
    };
    (page, top_for(end))
}

/// The screen's rows as its parts add them, and which of them hold the
/// selected line and what's said of it: the rows it scrolls to.
pub(super) struct Page {
    rows: Vec<Row>,
    width: usize,
    /// The rows that are lines the keys can be on, from the top.
    lines: Vec<usize>,
    /// The first of the selected line's rows, and the one after the last.
    picked: Option<(usize, usize)>,
}

impl Page {
    fn new(width: usize) -> Self {
        Self {
            rows: Vec::new(),
            width,
            lines: Vec::new(),
            picked: None,
        }
    }

    /// How many columns a row has.
    pub(super) fn width(&self) -> usize {
        self.width
    }

    /// `text` wrapped to the page, in `style`.
    pub(super) fn say(&mut self, text: &str, style: Style) {
        self.rows.extend(said(text, 0, self.width, style));
    }

    /// A part's heading after a blank line, and under it what the part is
    /// and where it's changed.
    pub(super) fn heading(&mut self, t: &Theme, title: &str, about: &str) {
        self.rows.push(Row::blank());
        self.rows.push(Row::text(0, title, t.strong));
        self.say(about, t.muted);
        self.rows.push(Row::blank());
    }

    /// One of a part's lines; the selected one starts the rows to show.
    pub(super) fn line(&mut self, row: Row, picked: bool) {
        self.lines.push(self.rows.len());
        if picked {
            self.picked = Some((self.rows.len(), self.rows.len() + 1));
        }
        self.rows.push(row);
    }

    /// What's said of the selected line, under its part, after a blank
    /// line: the rows to show go to its end.
    pub(super) fn under(&mut self, rows: Vec<Row>) {
        if rows.is_empty() {
            return;
        }
        self.rows.push(Row::blank());
        self.rows.extend(rows);
        if let Some((start, _)) = self.picked {
            self.picked = Some((start, self.rows.len()));
        }
    }

    /// The rows between the line at `start`, with what's said of it up to
    /// `end`, and the next line, if it's a part's last and one follows.
    fn text_after(&self, start: usize, end: usize) -> Option<Range<usize>> {
        let next = self.lines.iter().copied().find(|at| *at > start)?;
        (end < next).then_some(end..next)
    }
}

/// `text` wrapped to `width` after `indent` columns, in `style`.
pub(super) fn said(text: &str, indent: u16, width: usize, style: Style) -> Vec<Row> {
    let room = width.saturating_sub(usize::from(indent));
    wrap(text, room)
        .into_iter()
        .map(|l| Row::text(indent, l, style))
        .collect()
}

/// A line of the factory's parts: a mark if it's selected, `name`, and
/// `state` at the right edge in `state_style`; the name gives way first.
pub(super) fn marked(
    t: &Theme,
    name: &str,
    state: &str,
    state_style: Style,
    picked: bool,
    width: usize,
) -> Row {
    let state = tail_cut(&clean(state), width.saturating_sub(8));
    let name = tail_cut(&clean(name), width.saturating_sub(4 + wide(&state)));
    let gap = width.saturating_sub(2 + wide(&name) + wide(&state));
    let (mark, style) = if picked {
        ("› ", t.strong)
    } else {
        ("  ", t.text)
    };
    Row::new(
        0,
        vec![
            Span::styled(mark, t.accent),
            Span::styled(name, style),
            Span::raw(" ".repeat(gap)),
            Span::styled(state, state_style),
        ],
    )
}

/// This Mac's part: how the TUI shows things here.
fn mac(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    page.rows.push(Row::blank());
    page.rows.push(Row::text(0, "This Mac", t.strong));
    page.say(
        "How this TUI shows things on this Mac, kept for the next time it opens; \
         not shared with the team.",
        t.muted,
    );
    if app.details.shows(Screen::Settings)
        && let Some(file) = &app.settings.file
    {
        page.say(&format!("kept in {}", file.display()), t.muted);
    }
    page.rows.push(Row::blank());
    for setting in Setting::ALL {
        let picked = *line == Line::Mac(setting);
        page.line(self::line(app, t, setting, picked, page.width), picked);
    }
    if let Line::Mac(setting) = line {
        page.under(said(&about(app, *setting), 0, page.width, t.muted));
    }
}

/// One setting: a mark if it's selected, its name, and what it is now.
fn line(app: &App, t: &Theme, setting: Setting, picked: bool, width: usize) -> Row {
    let (mark, style) = if picked {
        ("› ", t.strong)
    } else {
        ("  ", t.text)
    };
    let room = width.saturating_sub(2);
    let name = cell(&name(setting), NAME.min(room));
    let value = cell(&value(app, setting), room.saturating_sub(NAME));
    Row::new(
        0,
        vec![
            Span::styled(mark, t.accent),
            Span::styled(name, style),
            Span::styled(value.trim_end().to_string(), t.text),
        ],
    )
}

fn name(setting: Setting) -> String {
    match setting {
        Setting::Details(screen) => format!("details on {}", place(screen)),
        Setting::Colors => "colors".into(),
        Setting::Mouse => "the mouse".into(),
        Setting::Sidebar => "the sidebar's width".into(),
    }
}

/// A screen as a setting's name says it.
fn place(screen: Screen) -> &'static str {
    match screen {
        Screen::Chat => "the chat",
        Screen::Board => "the board",
        Screen::Memory => "a bot's memory",
        Screen::Files | Screen::Runs | Screen::Settings | Screen::Waiting => screen.name(),
    }
}

/// What a setting is now, in words.
fn value(app: &App, setting: Setting) -> String {
    let on_off = |on: bool| if on { "on" } else { "off" }.to_string();
    match setting {
        Setting::Details(screen) => on_off(app.details.shows(screen)),
        Setting::Colors if app.settings.colors && app.settings.no_color => {
            "off while NO_COLOR is set".into()
        }
        Setting::Colors => on_off(app.settings.colors),
        Setting::Mouse if app.mouse_captured => "forge takes it".into(),
        Setting::Mouse => "the terminal has it".into(),
        Setting::Sidebar => match (app.panes.sidebar(), app.panes.wanted) {
            (0, _) => "hidden in this terminal".into(),
            (w, Some(_)) => format!("{w} columns, as you dragged it"),
            (w, None) => format!("{w} columns, by the terminal's width"),
        },
    }
}

/// What the selected setting does, and how to change it.
fn about(app: &App, setting: Setting) -> String {
    match setting {
        Setting::Details(_) => "Details are each step, run and step numbers, ids, paths and \
                                tokens; v shows or hides them on their screen too."
            .into(),
        Setting::Colors if app.settings.no_color => "NO_COLOR is set where forge started: it \
                                                      wins over colors on until it isn't."
            .into(),
        Setting::Colors => "Off, the screen has no color at all; a status still has its \
                            glyph and its word."
            .into(),
        Setting::Mouse => "Taken, forge drags the sidebar's edge and scrolls with the wheel; \
                           given back, a drag selects text. /mouse switches it too."
            .into(),
        Setting::Sidebar => format!(
            "Drag the line beside the chat's sidebar to change it; under {SIDEBAR_FROM} \
             columns the sidebar hides."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::scrolled;
    use crate::tui::app::{App, Focus, Msg, Screen};
    use crate::tui::automations::{AutomationCall, AutomationsMsg};
    use crate::tui::keys::tests::press;
    use crate::tui::settings::lines::Line;
    use crate::tui::settings::lines::tests::{on_factory, select as select_line};
    use crate::tui::settings::tests::{on_settings, select};
    use crate::tui::settings::{Display, Setting};
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::{flat, screen};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyCode;
    use ratatui::style::Color;

    /// A setting's line as drawn: its mark, its name in its column, and
    /// what it is now.
    fn line(mark: &str, name: &str, value: &str) -> String {
        format!("{mark} {name:<26}{value}")
    }

    #[test]
    fn each_row_between_two_lines_shows_with_one_of_them_at_any_height() {
        let t = Theme::plain();
        for app in [on_settings(), on_factory()] {
            let lines = app.settings_lines();
            for height in 10..60 {
                for pair in lines.windows(2) {
                    let (page, top) = scrolled(&app, &t, &pair[0], (74, height));
                    let (start, end) = page.picked.expect("the selected line");
                    let Some(text) = page.text_after(start, end) else {
                        continue;
                    };
                    let (after, next_top) = scrolled(&app, &t, &pair[1], (74, height));
                    let (next, _) = after.picked.expect("the selected line");
                    let below = (top + height).saturating_sub(end);
                    let shown = below + (next - next_top);
                    // With the line on the top row, no more can show.
                    assert!(
                        shown >= text.len() || top == start,
                        "{height} rows, after {:?}: {shown} of {}",
                        pair[0],
                        text.len()
                    );
                }
            }
        }
    }

    #[test]
    fn the_settings_screen_lists_this_macs_display() {
        let mut app = on_settings();
        let text = screen(&app, 80, 24);
        assert!(
            text.starts_with("  forge   chat  board  files  runs  settings"),
            "a tab after runs: {text}"
        );
        assert!(text.contains("This Mac"), "{text}");
        for (mark, name, value) in [
            ("›", "details on the chat", "off"),
            (" ", "details on runs", "off"),
            (" ", "details on a bot's memory", "off"),
            (" ", "colors", "on"),
            (" ", "the mouse", "forge takes it"),
            (
                " ",
                "the sidebar's width",
                "26 columns, by the terminal's width",
            ),
        ] {
            assert!(text.contains(&line(mark, name, value)), "{name}: {text}");
        }
        assert!(!text.contains("tui.toml"), "where it's kept is a detail");
        // At 60 columns the five tabs fit 2 apart beside what waits on
        // you; narrower, they close up so that it still fits.
        for (focus, width, tabs) in [
            (
                Focus::Within,
                60,
                "  forge   chat  board  files  runs  settings   ◆ 0 waiting",
            ),
            (
                Focus::Navigating,
                60,
                "  forge   chat  board  files  runs ‹settings›  ◆ 0 waiting",
            ),
            (
                Focus::Within,
                58,
                "  forge   chat board files runs settings     ◆ 0 waiting",
            ),
            (
                Focus::Navigating,
                58,
                "  forge   chat board files runs‹settings›    ◆ 0 waiting",
            ),
        ] {
            app.focus = focus;
            let narrow = screen(&app, width, 20);
            assert_eq!(narrow.lines().next(), Some(tabs), "{narrow}");
        }
        app.focus = Focus::Within;

        press(&mut app, KeyCode::Char(' '));
        select(&mut app, Setting::Mouse);
        press(&mut app, KeyCode::Char(' '));
        app.panes.wanted = Some(34);
        let text = screen(&app, 80, 24);
        assert!(
            text.contains(&line(" ", "details on the chat", "on")),
            "{text}"
        );
        assert!(
            text.contains(&line("›", "the mouse", "the terminal has it")),
            "{text}"
        );
        assert!(
            text.contains(&line(
                " ",
                "the sidebar's width",
                "34 columns, as you dragged it"
            )),
            "{text}"
        );
        assert!(
            flat(&text).contains("given back, a drag selects text"),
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
            text.contains(&line(" ", "details on settings", "on")),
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
        app.show(Screen::Settings, crate::tui::app::Focus::Within);
        select(&mut app, Setting::Colors);
        let text = screen(&app, 80, 24);
        assert!(
            text.contains(&line("›", "colors", "off while NO_COLOR is set")),
            "{text}"
        );
        assert!(
            flat(&text).contains("NO_COLOR is set where forge started"),
            "{text}"
        );
    }

    /// Each of the factory's parts at 80×24, scrolled to the selected line.
    fn drawn_on(app: &mut App, on: &Line) -> String {
        select_line(app, on);
        screen(app, 80, 24)
    }

    #[test]
    fn settings_shows_the_factorys_settings_in_words_and_where_to_change_them() {
        let mut app = on_factory();
        let text = drawn_on(&mut app, &Line::Project("shop".into()));
        let words = flat(&text);
        assert!(text.contains("Projects"), "{text}");
        assert!(
            words.contains("`forge project link <id> <folder>` links one"),
            "{text}"
        );
        assert!(text.contains("› shop"), "{text}");
        assert!(text.trim_end().contains("default"), "{text}");
        assert!(text.contains("  docs"), "{text}");
        assert!(!text.contains("/code/"), "a folder is a detail: {text}");
        assert!(
            words.contains("Interactive runs work here unless"),
            "{text}"
        );

        let text = drawn_on(&mut app, &Line::Automation("heal-incident".into()));
        let words = flat(&text);
        assert!(text.contains("Automations on this Mac"), "{text}");
        assert!(
            words.contains("space switches the selected one on or off on this Mac only"),
            "{text}"
        );
        assert!(words.contains("review-on-commit on"), "{text}");
        assert!(
            words.contains("heal-incident off after failing"),
            "what went wrong never folds: {text}"
        );
        assert!(
            words.contains("on a commit to main, it starts reviewer."),
            "{text}"
        );
        assert!(!text.contains(".toml"), "its file is a detail: {text}");

        let text = drawn_on(&mut app, &Line::Server("github".into()));
        let words = flat(&text);
        assert!(text.contains("MCP servers"), "{text}");
        assert!(words.contains("mcp/servers.toml"), "{text}");
        assert!(text.contains("STRIPE_TEST_KEY"), "{text}");
        assert!(text.contains("token · not connected · × failed"), "{text}");
        assert!(
            words.contains("× it failed: 401 Unauthorized"),
            "why never folds: {text}"
        );
        assert!(text.contains("needs nothing"), "{text}");
        assert!(
            text.contains("https://github.example/mcp"),
            "where its token goes never folds: {text}"
        );
        assert!(!text.contains("not running"), "how it runs folds: {text}");
        let text = drawn_on(&mut app, &Line::Server("files".into()));
        assert!(
            !text.contains("https://"),
            "where a server that needs nothing is, is a detail: {text}"
        );

        let text = drawn_on(&mut app, &Line::Bot("developer".into()));
        assert!(text.contains("In the factory's files"), "{text}");
        for (what, file) in [
            ("the default model and budgets", "forge.toml"),
            (
                "developer's model and permissions",
                "bots/developer/bot.toml",
            ),
            (
                "product-owner's model and permissions",
                "bots/product-owner/bot.toml",
            ),
        ] {
            let row = text.lines().find(|r| r.contains(what));
            assert!(
                row.is_some_and(|r| r.trim_end().ends_with(file)),
                "{what}: {text}"
            );
        }
        assert!(!text.contains("[permissions]"), "{text}");
    }

    #[test]
    fn with_details_on_settings_shows_folders_files_and_how_servers_run() {
        let mut app = on_factory();
        press(&mut app, KeyCode::Char('v'));
        assert!(app.details.shows(Screen::Settings));

        let text = drawn_on(&mut app, &Line::Project("shop".into()));
        assert!(text.contains("default · /code/shop"), "{text}");
        assert!(text.contains("/code/docs"), "{text}");

        let text = drawn_on(&mut app, &Line::Automation("heal-incident".into()));
        assert!(
            flat(&text).contains("automations/heal-incident.toml"),
            "{text}"
        );
        assert!(
            flat(&text).contains("heal-incident off after failing"),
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

        let text = drawn_on(&mut app, &Line::Bot("developer".into()));
        assert!(
            flat(&text).contains("bots/developer/bot.toml: [model] model"),
            "{text}"
        );
        assert!(flat(&text).contains("[permissions]"), "{text}");
    }

    #[test]
    fn a_part_that_cant_be_listed_says_why() {
        let mut app = on_factory();
        app.update(Msg::Projects(Err("no factory `acme`".into())));
        app.update(Msg::Automations(AutomationsMsg::Failed(
            AutomationCall::Load,
            "forge: refused".into(),
        )));
        app.automations.list = None;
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
}
