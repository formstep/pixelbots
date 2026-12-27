//! This Mac's display (spec §17.2, settings): whether the details show,
//! whether colors are on, whether the TUI takes the mouse,
//! and whether the prompt is at the foot of every screen. The TUI keeps it
//! in `tui.toml` in Forge's data
//! folder, never in forged's `local.toml`: it's read once when the TUI
//! starts and handed to the app, and the runtime writes it again whenever
//! it changes. A missing or broken file is the defaults. `NO_COLOR` still
//! wins over colors on. The Settings screen's state and its keys are here:
//! `⏎` acts on the selected line, and nothing acts on a line `↑`/`↓`
//! have read past. Its parts and lines are `lines`', and how it's drawn is
//! `view::settings`'s. The factory's settings that forged reports are read
//! only here, beyond what their own modules do: switching a routine on
//! this Mac (`routines`), a secret's value or a server's connection
//! (`secrets`), and what becomes of work that stopped at your Claude limit
//! (`after_limit`).

pub mod lines;
pub mod models;

use super::app::{App, Effect, Focus};
use super::details::Level;
use super::view::{self, SettingsWalk};
use anyhow::Context;
use forge::faces::Characters;
use lines::Line;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The file in Forge's data folder that keeps this Mac's display.
pub const FILE: &str = "tui.toml";

/// This Mac's display: what `tui.toml` keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    pub details: Level,
    /// Whether you want colors; `NO_COLOR` still wins.
    pub colors: bool,
    /// Whether the TUI takes the mouse.
    pub mouse: bool,
    /// Whether the prompt is drawn while you aren't writing in it.
    pub prompt: bool,
}

impl Default for Display {
    /// The details off, colors on, the mouse taken and the prompt
    /// shown.
    fn default() -> Self {
        Self {
            details: Level::default(),
            colors: true,
            mouse: true,
            prompt: true,
        }
    }
}

/// `tui.toml` as it's written, every key optional.
#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
struct File {
    colors: bool,
    mouse: bool,
    prompt: bool,
    details: Details,
}

/// Whether the details show, as `tui.toml` has it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum Details {
    OnEveryScreen(bool),
    /// From before there was one switch: one for each screen, which says
    /// nothing anymore.
    ByScreen(toml::Table),
}

impl Default for File {
    fn default() -> Self {
        Self::from(Display::default())
    }
}

impl From<Display> for File {
    fn from(d: Display) -> Self {
        Self {
            colors: d.colors,
            mouse: d.mouse,
            prompt: d.prompt,
            details: Details::OnEveryScreen(d.details.shown()),
        }
    }
}

impl From<File> for Display {
    fn from(f: File) -> Self {
        Self {
            details: match f.details {
                Details::OnEveryScreen(true) => Level::Details,
                Details::OnEveryScreen(false) | Details::ByScreen(_) => Level::Overview,
            },
            colors: f.colors,
            mouse: f.mouse,
            prompt: f.prompt,
        }
    }
}

impl Display {
    /// The display `path` keeps; the defaults if it's missing or can't be
    /// read as one.
    pub fn read(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str::<File>(&text).ok())
            .map_or_else(Self::default, Self::from)
    }

    /// Keep it in `path`, whole or not at all: a crash never leaves half
    /// a file.
    pub fn write(self, path: &Path) -> anyhow::Result<()> {
        let text = toml::to_string(&File::from(self)).context("can't write the display")?;
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir)
            .with_context(|| format!("can't make {} for {FILE}", dir.display()))?;
        let mut file = tempfile::NamedTempFile::new_in(dir)
            .with_context(|| format!("can't write in {}", dir.display()))?;
        file.write_all(text.as_bytes())
            .with_context(|| format!("can't write {}", path.display()))?;
        file.persist(path)
            .with_context(|| format!("can't write {}", path.display()))?;
        Ok(())
    }
}

/// Where the display is kept and what was last written there, for the
/// runtime: it writes the app's display whenever it changes.
#[derive(Debug)]
pub struct Kept {
    path: PathBuf,
    written: Display,
}

impl Kept {
    /// The display `path` keeps, read once, and the keeper of it.
    pub fn read(path: PathBuf) -> (Self, Display) {
        let display = Display::read(&path);
        let kept = Self {
            path,
            written: display,
        };
        (kept, display)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether `now` isn't what was last written.
    pub fn differs(&self, now: Display) -> bool {
        now != self.written
    }

    /// Write `now` if it changed. A write that failed isn't tried again
    /// until the display changes again, so its error is said once.
    pub fn keep(&mut self, now: Display) -> anyhow::Result<()> {
        if !self.differs(now) {
            return Ok(());
        }
        self.written = now;
        self.written.write(&self.path)
    }
}

/// Whether `NO_COLOR` is set, which turns color off whatever the display
/// says (no-color.org: set and not empty).
pub fn no_color_set() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty())
}

/// What the terminal Forge runs in draws small faces with.
pub fn characters_here() -> Characters {
    Characters::of_terminal(|name| std::env::var(name).ok())
}

/// One line of the Settings screen's This Mac part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// Whether every screen shows its details.
    Details,
    Colors,
    Mouse,
    /// Whether the prompt is drawn while you aren't writing in it.
    Prompt,
    /// Whether work goes on by itself after your Claude limit. forged keeps
    /// this one, not `tui.toml`.
    AfterLimit,
}

impl Setting {
    /// The lines in the order they stand.
    pub const ALL: [Self; 5] = [
        Self::Details,
        Self::Colors,
        Self::Mouse,
        Self::Prompt,
        Self::AfterLimit,
    ];
}

/// The Settings screen: what only it holds, and where its list is.
#[derive(Debug, Clone)]
pub struct Settings {
    pub models: models::Models,
    /// Whether you want colors; `NO_COLOR` still wins.
    pub colors: bool,
    /// Whether `NO_COLOR` was set when the TUI started.
    pub no_color: bool,
    /// What small faces are drawn with in this terminal. Nothing sets it but
    /// the terminal itself.
    pub characters: Characters,
    /// Where the display is kept, once the runtime said: a detail.
    pub file: Option<PathBuf>,
    /// The line selected; `App::settings_line` is the one the keys are on.
    pub selected: Line,
    /// Whether `/secrets` opened the screen, to land on the secrets once
    /// they're listed.
    pub to_secrets: bool,
    /// The page's top row while `↑`/`↓` read past rows no line stands on;
    /// `None` while the page shows the selected line's view.
    pub read: Option<usize>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            models: models::Models::default(),
            colors: Display::default().colors,
            no_color: false,
            characters: Characters::Quadrants,
            file: None,
            selected: Line::default(),
            to_secrets: false,
            read: None,
        }
    }
}

impl Settings {
    /// Whether the TUI draws in color: you want it, and `NO_COLOR` isn't
    /// set.
    pub fn colored(&self) -> bool {
        self.colors && !self.no_color
    }
}

impl App {
    /// An app that shows `display`, kept in `file`, with `NO_COLOR` set or
    /// not.
    pub fn with_display(display: Display, no_color: bool, file: PathBuf) -> Self {
        let mut app = Self::default();
        app.details = display.details;
        app.mouse_captured = display.mouse;
        app.prompt_off = !display.prompt;
        if app.prompt_off {
            // The keys in it would have it drawn.
            app.put_keys(Focus::Navigating);
        }
        app.settings = Settings {
            colors: display.colors,
            no_color,
            file: Some(file),
            ..Settings::default()
        };
        app
    }

    /// The display as it is now, to keep.
    pub fn display(&self) -> Display {
        Display {
            details: self.details,
            colors: self.settings.colors,
            mouse: self.mouse_captured,
            prompt: !self.prompt_off,
        }
    }

    /// Take the mouse from the terminal, or give it back.
    pub(in crate::tui) fn switch_mouse(&mut self) -> Effect {
        self.mouse_captured = !self.mouse_captured;
        if self.mouse_captured {
            Effect::CaptureMouse
        } else {
            Effect::ReleaseMouse
        }
    }

    /// A key in the Settings screen's list: a value being typed takes it
    /// first; then the arrows move, `⏎` acts on the selected line as its
    /// footer says, and `space` and `s` are the same as `⏎` where they
    /// switch or set.
    pub(in crate::tui) fn settings_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if let Some(effects) = self.secrets_entering_key(key) {
            return effects;
        }
        // You've moved on: a late list doesn't take you to the secrets.
        self.settings.to_secrets = false;
        let line = self.settings_line();
        let acting = matches!(key.code, KeyCode::Enter | KeyCode::Char(' ' | 's' | 'd'));
        // Nothing acts on a line you can't see: the page shows it again.
        if acting && !crate::tui::view::settings_picked_shown(self) {
            self.settings.read = None;
            return Vec::new();
        }
        match (key.code, &line) {
            (KeyCode::Up | KeyCode::Char('k'), _) => self.walk_on(false),
            (KeyCode::Down | KeyCode::Char('j'), _) => self.walk_on(true),
            (KeyCode::Home, _) => self.walk_to_the_end(false),
            (KeyCode::End, _) => self.walk_to_the_end(true),
            (KeyCode::Enter | KeyCode::Char(' '), Line::Models) => return self.open_models(),
            (KeyCode::Enter | KeyCode::Char(' '), Line::Mac(setting)) => {
                return self.switch_setting(*setting);
            }
            (KeyCode::Enter | KeyCode::Char(' '), Line::Routine(name)) => {
                return self.keep_line_shown(|app| app.routines.switch(name));
            }
            (KeyCode::Enter | KeyCode::Char('s'), Line::Secret(_) | Line::Server(_)) => {
                return self.set_secret(&line);
            }
            (KeyCode::Char('d'), Line::Secret(_) | Line::Server(_)) => self.ask_to_delete(&line),
            (KeyCode::Esc, _) => self.go_out(),
            _ => {}
        }
        Vec::new()
    }

    /// Do `change`, which may add rows to the page, take some off or move
    /// the keys. Where a click or reading on placed the page it stays,
    /// unless the line the keys are on was on screen before and isn't
    /// whole there now, what came of `⏎` on it included: the page then
    /// shows that line's view again.
    pub(super) fn keep_line_shown<R>(&mut self, change: impl FnOnce(&mut Self) -> R) -> R {
        let shown = self.settings.read.is_some() && view::settings_picked_shown(self);
        let done = change(self);
        if shown && !view::settings_picked_whole(self) {
            self.settings.read = None;
        }
        done
    }

    /// `↓` (`down`) or `↑`: the next line or the one before, or on through
    /// rows no line stands on that haven't been shown yet.
    fn walk_on(&mut self, down: bool) {
        let walk = view::settings_walk(self, down);
        self.walk(walk, if down { 1 } else { -1 });
    }

    /// `end` (`down`) or `home`: the last line or the first, and past it what
    /// the arrows would still read.
    fn walk_to_the_end(&mut self, down: bool) {
        self.settings_step(if down { isize::MAX } else { isize::MIN });
        self.settings.read = None;
        while let walk @ SettingsWalk::Read(_) = view::settings_walk(self, down) {
            self.walk(walk, 0);
        }
    }

    /// Do what `walk` says, one line on (`1`) or back (`-1`).
    pub(super) fn walk(&mut self, walk: SettingsWalk, way: isize) {
        match walk {
            SettingsWalk::Move => {
                self.settings_step(way);
                self.settings.read = None;
            }
            SettingsWalk::Read(top) => self.settings.read = Some(top),
            SettingsWalk::Stay => {}
        }
    }

    fn switch_setting(&mut self, setting: Setting) -> Vec<Effect> {
        match setting {
            Setting::Details => self.switch_details(),
            Setting::Colors => self.settings.colors = !self.settings.colors,
            Setting::Mouse => return vec![self.switch_mouse()],
            Setting::Prompt if self.prompt_off => self.show_prompt(),
            Setting::Prompt => self.hide_prompt(),
            Setting::AfterLimit => return self.switch_after_limit(),
        }
        Vec::new()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::Screen;
    use crate::tui::keys::tests::{press, type_text, with_bots};

    /// A display unlike the defaults in every way.
    fn changed() -> Display {
        Display {
            details: Level::Details,
            colors: false,
            mouse: false,
            prompt: false,
        }
    }

    #[test]
    fn a_display_written_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forge").join(FILE);
        changed().write(&path).unwrap();
        assert_eq!(Display::read(&path), changed());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("details = true"), "one switch: {text}");

        Display::default().write(&path).unwrap();
        assert_eq!(Display::read(&path), Display::default());
    }

    #[test]
    fn a_missing_or_broken_file_is_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        assert_eq!(Display::read(&path), Display::default(), "missing");
        for broken in ["colors = [", "colors = \"yes\"", "\u{0}\u{ff}"] {
            std::fs::write(&path, broken).unwrap();
            assert_eq!(Display::read(&path), Display::default(), "{broken:?}");
        }
        std::fs::write(&path, "mouse = false\n").unwrap();
        let read = Display::read(&path);
        assert!(!read.mouse);
        assert!(read.colors, "a key it doesn't name is the default");
        assert!(read.prompt, "from before the prompt could be hidden");
    }

    /// Also with a width that was never one. What it says of the details of
    /// each screen counts for nothing.
    #[test]
    fn a_file_from_before_there_was_one_switch_is_read_and_loses_what_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        for width in ["34", "-3", "\"wide\""] {
            let kept = format!(
                "colors = false\nmouse = false\nprompt = false\nsidebar = {width}\n\
                 [details]\nchat = true\nwaiting = true\nruns = false\nfiles = true\n\
                 board = true\ngit = true\nsecrets = true\n"
            );
            std::fs::write(&path, kept).unwrap();
            let read = Display::read(&path);
            let still_there = Display {
                details: Level::Overview,
                ..changed()
            };
            assert_eq!(read, still_there, "{width}: its other settings kept");

            read.write(&path).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            for gone in [
                "[details]",
                "chat",
                "sidebar",
                "waiting",
                "runs",
                "files",
                "board",
                "git",
                "secrets",
            ] {
                assert!(!text.contains(gone), "{gone}: {text}");
            }
        }
    }

    #[test]
    fn a_change_is_written_at_once_and_only_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let (mut kept, display) = Kept::read(path.clone());
        assert_eq!(display, Display::default());
        kept.keep(Display::default()).unwrap();
        assert!(!path.exists(), "nothing changed, nothing written");

        let mut app = App::with_display(display, false, path.clone());
        app.show(Screen::Knowledge, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(kept.differs(app.display()));
        kept.keep(app.display()).unwrap();
        let read = Display::read(&path);
        assert!(read.details.shown(), "the switch is kept");
        assert!(!kept.differs(app.display()));

        let again = App::with_display(read, false, path);
        assert!(again.details.shown(), "and comes back");
    }

    /// A prompt you've hidden stays hidden: the chat, where Forge opens, has
    /// the keys on the screen and not in it.
    #[test]
    fn a_hidden_prompt_is_kept_and_hidden_when_forge_opens_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let (mut kept, display) = Kept::read(path.clone());
        let mut app = App::with_display(display, false, path.clone());
        assert!(app.prompt_shown());
        assert_eq!(app.focus(), Focus::Typing);
        press(&mut app, KeyCode::BackTab);
        kept.keep(app.display()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("prompt = false"), "{text}");

        let mut again = App::with_display(Display::read(&path), false, path);
        assert!(!again.prompt_shown());
        assert!(!kept.differs(again.display()));
        press(&mut again, KeyCode::BackTab);
        assert!(again.prompt_shown() && kept.differs(again.display()));
    }

    #[test]
    fn settings_hides_the_prompt_and_shows_it_and_says_which() {
        let mut app = on_settings();
        select(&mut app, Setting::Prompt);
        for key in [KeyCode::Enter, KeyCode::Char(' ')] {
            assert!(hint_line(&app).contains("⏎ hide it"), "{}", hint_line(&app));
            press(&mut app, key);
            assert!(!app.prompt_shown() && !app.display().prompt);
            assert_eq!(app.settings_line(), Line::Mac(Setting::Prompt));
            assert!(hint_line(&app).contains("⏎ show it"), "{}", hint_line(&app));
            press(&mut app, key);
            assert!(app.prompt_shown() && app.display().prompt);
        }
    }

    /// Hidden, the prompt still says what came of a message: this line goes
    /// by what's kept, and `⇧tab` by what you see.
    #[test]
    fn settings_shows_a_prompt_thats_hidden_and_there_for_what_it_says() {
        use crate::tui::page_prompt::tests::sent_from;
        let there = || {
            let mut app = on_settings();
            press(&mut app, KeyCode::BackTab);
            let mut app = sent_from(app);
            select(&mut app, Setting::Prompt);
            assert!(app.prompt_shown() && app.prompt_off);
            app
        };
        let mut app = there();
        press(&mut app, KeyCode::BackTab);
        assert!(!app.prompt_shown(), "it hides the one you see");
        let mut app = there();
        let keys = crate::tui::keys::tests::hint_line(&app);
        assert!(keys.contains("⏎ show it"), "{keys}");
        press(&mut app, KeyCode::Enter);
        assert!(app.prompt_shown() && app.display().prompt, "it stays");
    }

    #[test]
    fn the_app_shows_the_display_it_is_given_and_no_color_wins() {
        let app = App::with_display(changed(), false, "/t/tui.toml".into());
        assert_eq!(app.display(), changed());
        assert!(!app.mouse_captured);
        assert!(!app.settings.colored(), "colors off");

        let on = Display::default();
        let app = App::with_display(on, false, "/t/tui.toml".into());
        assert!(app.settings.colored());
        let app = App::with_display(on, true, "/t/tui.toml".into());
        assert!(!app.settings.colored(), "NO_COLOR wins over colors on");
        assert_eq!(app.display(), on, "and isn't kept as colors off");
    }

    /// The app on the Settings screen's list, opened as you would.
    pub(crate) fn on_settings() -> App {
        let mut app = with_bots();
        app.settings.file = Some("/Users/erik/Library/Application Support/forge/tui.toml".into());
        app.update(crate::tui::after_limit::tests::goes_on());
        type_text(&mut app, "/settings");
        press(&mut app, KeyCode::Enter);
        app
    }

    /// Down to `setting`'s line.
    pub(crate) fn select(app: &mut App, setting: Setting) {
        while app.settings_line() != Line::Mac(setting) {
            press(app, KeyCode::Down);
        }
    }

    /// What `key` does on `line` of a fresh `fixture`: what it asks of
    /// forged, and the app after it, as its `Debug` prints it.
    fn after(fixture: fn() -> App, line: &Line, key: KeyCode) -> (Vec<Effect>, String) {
        let mut app = fixture();
        crate::tui::settings::lines::tests::select(&mut app, line);
        let effects = press(&mut app, key);
        (effects, format!("{app:?}"))
    }

    /// The app before any key on `line`, as [`after`] prints it.
    fn before(fixture: fn() -> App, line: &Line) -> String {
        let mut app = fixture();
        crate::tui::settings::lines::tests::select(&mut app, line);
        format!("{app:?}")
    }

    #[test]
    fn enter_changes_something_on_every_line_you_can_pick() {
        use crate::tui::settings::lines::tests::on_factory;
        for line in on_factory().settings_lines() {
            let (effects, now) = after(on_factory, &line, KeyCode::Enter);
            assert!(
                !effects.is_empty() || now != before(on_factory, &line),
                "⏎ did nothing on {line:?}"
            );
        }
        let mut app = on_settings();
        assert_eq!((app.screen, app.focus()), (Screen::Settings, Focus::Within));
        press(&mut app, KeyCode::Enter);
        assert!(app.details.shown());
        select(&mut app, Setting::Colors);
        press(&mut app, KeyCode::Enter);
        assert!(!app.display().colors);
        select(&mut app, Setting::Mouse);
        assert_eq!(press(&mut app, KeyCode::Enter), [Effect::ReleaseMouse]);
        assert!(!app.display().mouse);
        assert_eq!(press(&mut app, KeyCode::Enter), [Effect::CaptureMouse]);
        while app.settings_line() != Line::default() {
            press(&mut app, KeyCode::Up);
        }
        for (key, focus) in [(KeyCode::Up, Focus::Within), (KeyCode::Esc, Focus::Places)] {
            press(&mut app, key);
            assert_eq!((app.screen, app.focus()), (Screen::Settings, focus));
            assert_eq!(app.settings_line(), Line::default(), "it stays there");
        }
    }

    #[test]
    fn space_and_s_do_as_enter_where_they_switch_or_set_and_nothing_else() {
        use crate::tui::settings::lines::tests::on_factory;
        for line in on_factory().settings_lines() {
            let enter = after(on_factory, &line, KeyCode::Enter);
            let second = match line {
                Line::Mac(_) | Line::Routine(_) | Line::Models => KeyCode::Char(' '),
                Line::Secret(_) | Line::Server(_) => KeyCode::Char('s'),
            };
            assert_eq!(after(on_factory, &line, second), enter, "{line:?}");
        }
    }

    /// The footer's keys as drawn, without the commands, the shell and the
    /// prompt's `⇧tab` every list has.
    fn hint_line(app: &App) -> String {
        crate::tui::keys::tests::hint_line(app)
            .replace(" · / commands · ! shell", "")
            .replace(" · ⇧tab hide", "")
            .replace(" · ", "   ")
    }

    #[test]
    fn the_footer_says_what_enter_does_on_each_line() {
        use crate::tui::settings::lines::tests::on_factory;
        let mut app = on_factory();
        let mut said = |line: Line| {
            crate::tui::settings::lines::tests::select(&mut app, &line);
            let said = hint_line(&app);
            while app.settings_line() != Line::default() {
                press(&mut app, KeyCode::Up);
            }
            said
        };
        let rows = [
            (
                Line::Mac(Setting::Details),
                "↑/↓ setting   tab ask   ⏎ switch on   esc back",
            ),
            (
                Line::Mac(Setting::Colors),
                "↑/↓ setting   tab ask   ⏎ switch off   esc back",
            ),
            (
                Line::Mac(Setting::Mouse),
                "↑/↓ setting   tab ask   ⏎ give it back   esc back",
            ),
            (
                Line::Routine("review-on-commit".into()),
                "↑/↓ setting   tab ask   ⏎ switch off   esc back",
            ),
            (
                Line::Routine("heal-incident".into()),
                "↑/↓ setting   tab ask   ⏎ switch on   esc back",
            ),
            (
                Line::Secret("STRIPE_TEST_KEY".into()),
                "↑/↓ setting   tab ask   ⏎ replace   d delete   esc back",
            ),
            (
                Line::Server("github".into()),
                "↑/↓ setting   tab ask   ⏎ connect   esc back",
            ),
        ];
        for (line, footer) in rows {
            assert_eq!(said(line.clone()), footer, "{line:?}");
        }

        let mut app = on_settings();
        select(&mut app, Setting::Mouse);
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            hint_line(&app),
            "↑/↓ setting   tab ask   ⏎ take it   esc back"
        );

        let mut app = crate::tui::secrets::tests::on_secrets();
        assert_eq!(hint_line(&app), "↑/↓ setting   tab ask   ⏎ set   esc back");
        crate::tui::settings::lines::tests::select(&mut app, &Line::Server("docs".into()));
        assert_eq!(
            hint_line(&app),
            "↑/↓ setting   tab ask   ⏎ connect again   d disconnect   esc back"
        );
    }
}
