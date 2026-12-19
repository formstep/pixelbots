//! The Settings screen (spec §17.2): its This Mac part, a line for each of
//! this Mac's display settings with what it is now, the selected one's
//! explanation under them, and with details on the file that keeps them.
//! The factory's settings that forged reports aren't drawn here yet.

use super::Theme;
use super::rows::{Row, paint};
use super::text::{cell, wrap};
use crate::tui::app::{App, Screen};
use crate::tui::panes::SIDEBAR_FROM;
use crate::tui::settings::Setting;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// Blank columns left and right of the list.
const MARGIN: u16 = 3;
/// The columns a setting's name takes, before what it is now.
const NAME: usize = 26;

pub(super) fn settings(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let inner = Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2),
        ..area
    };
    let width = usize::from(inner.width);
    let muted = |text: &str| -> Vec<Row> {
        wrap(text, width)
            .into_iter()
            .map(|l| Row::text(0, l, t.muted))
            .collect()
    };
    let mut rows = vec![Row::blank(), Row::text(0, "This Mac", t.strong)];
    rows.extend(muted(
        "How this TUI shows things on this Mac, kept for the next time it opens; \
         not shared with the team.",
    ));
    if app.details.shows(Screen::Settings)
        && let Some(file) = &app.settings.file
    {
        rows.extend(muted(&format!("kept in {}", file.display())));
    }
    rows.push(Row::blank());
    let current = app.settings.current();
    for setting in Setting::ALL {
        rows.push(line(app, t, setting, setting == current, width));
    }
    rows.push(Row::blank());
    rows.extend(muted(&about(app, current)));
    rows.truncate(usize::from(inner.height));
    paint(frame, inner, &rows);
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
        Screen::Files
        | Screen::Git
        | Screen::Runs
        | Screen::Settings
        | Screen::Waiting
        | Screen::Secrets => screen.name(),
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
    use crate::tui::app::{App, Focus, Msg, Screen};
    use crate::tui::keys::tests::press;
    use crate::tui::settings::tests::{on_settings, select};
    use crate::tui::settings::{Display, Setting};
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
    fn the_settings_screen_lists_this_macs_display() {
        let mut app = on_settings();
        let text = screen(&app, 80, 24);
        assert!(
            text.starts_with("  forge   chat  board  files  git  runs  settings"),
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
        // The tabs close up, so what waits on you fits.
        for (focus, tabs) in [
            (
                Focus::Within,
                "  forge   chat board files git runs settings   ◆ 0 waiting",
            ),
            (
                Focus::Navigating,
                "  forge   chat board files git runs‹settings›  ◆ 0 waiting",
            ),
        ] {
            app.focus = focus;
            let narrow = screen(&app, 60, 20);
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
}
