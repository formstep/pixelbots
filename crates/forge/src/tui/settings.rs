//! This Mac's display (spec §17.2, settings): which screens show their
//! details, whether colors are on, whether the TUI takes the mouse,
//! whether the prompt is at the foot of every screen, and the sidebar's
//! width. The TUI keeps it in `tui.toml` in Forge's data
//! folder, never in forged's `local.toml`: it's read once when the TUI
//! starts and handed to the app, and the runtime writes it again whenever
//! it changes. A missing or broken file is the defaults. `NO_COLOR` still
//! wins over colors on. The Settings screen's state and its keys are here:
//! `⏎` acts on the selected line, the sidebar's width changes with `⏎` and
//! `←`/`→` and is kept only on `⏎`, and nothing acts on a line `↑`/`↓`
//! have read past. Its parts and lines are `lines`', and how it's drawn is
//! `view::settings`'s. The factory's settings that forged reports are read
//! only here, beyond what their own modules do: switching an automation on
//! this Mac (`automations`), which project is the default (`projects`) and
//! a secret's value or a server's connection (`secrets`).

pub mod lines;
pub mod projects;

use super::app::{App, Effect, Focus, Screen};
use super::details::Details;
use super::panes::{SIDEBAR_FROM, SIDEBAR_MAX, SIDEBAR_MIN, widest};
use super::view::{self, SettingsWalk};
use anyhow::Context;
use forge_proto::ProjectInfo;
use lines::Line;
use projects::DefaultProject;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The file in Forge's data folder that keeps this Mac's display.
pub const FILE: &str = "tui.toml";

/// This Mac's display: what `tui.toml` keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    pub details: Details,
    /// Whether you want colors; `NO_COLOR` still wins.
    pub colors: bool,
    /// Whether the TUI takes the mouse.
    pub mouse: bool,
    /// Whether the prompt is drawn while you aren't writing in it.
    pub prompt: bool,
    /// The sidebar's width as you dragged it; `None` for the terminal's.
    pub sidebar: Option<u16>,
}

impl Default for Display {
    /// Every screen's details off, colors on, the mouse taken, the prompt
    /// shown, and the sidebar as wide as the terminal makes it.
    fn default() -> Self {
        Self {
            details: Details::default(),
            colors: true,
            mouse: true,
            prompt: true,
            sidebar: None,
        }
    }
}

/// `tui.toml` as it's written: screens by name, every key optional.
#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
struct File {
    colors: bool,
    mouse: bool,
    prompt: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    sidebar: Option<u16>,
    details: BTreeMap<String, bool>,
}

impl Default for File {
    fn default() -> Self {
        Self::from(&Display::default())
    }
}

impl From<&Display> for File {
    fn from(d: &Display) -> Self {
        let details = Details::SCREENS
            .iter()
            .map(|s| (s.name().to_string(), d.details.shows(*s)))
            .collect();
        Self {
            colors: d.colors,
            mouse: d.mouse,
            prompt: d.prompt,
            sidebar: d.sidebar,
            details,
        }
    }
}

impl From<File> for Display {
    /// What the file says, checked: a screen it names that has no details
    /// is left out, and a width past the sidebar's ends is brought in.
    fn from(f: File) -> Self {
        let shown = |s: &&Screen| f.details.get(s.name()).copied().unwrap_or(false);
        Self {
            details: Details::SCREENS.iter().filter(shown).copied().collect(),
            colors: f.colors,
            mouse: f.mouse,
            prompt: f.prompt,
            sidebar: f.sidebar.map(|w| w.clamp(SIDEBAR_MIN, SIDEBAR_MAX)),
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
    pub fn write(&self, path: &Path) -> anyhow::Result<()> {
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
            written: display.clone(),
        };
        (kept, display)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether `now` isn't what was last written.
    pub fn differs(&self, now: &Display) -> bool {
        *now != self.written
    }

    /// Write `now` if it changed. A write that failed isn't tried again
    /// until the display changes again, so its error is said once.
    pub fn keep(&mut self, now: Display) -> anyhow::Result<()> {
        if !self.differs(&now) {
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

/// One line of the Settings screen's This Mac part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// Whether a screen shows its details.
    Details(Screen),
    Colors,
    Mouse,
    /// Whether the prompt is drawn while you aren't writing in it.
    Prompt,
    /// Changed here with `⏎` and `←`/`→`, or by dragging the divider in
    /// the chat.
    Sidebar,
}

impl Setting {
    /// The lines in the order they stand: one for each screen in
    /// [`Details::SCREENS`], so a screen added there is listed too, then
    /// the rest.
    pub const ALL: [Self; Details::SCREENS.len() + 4] = {
        const N: usize = Details::SCREENS.len();
        let mut all = [Self::Colors; N + 4];
        let mut i = 0;
        while i < N {
            all[i] = Self::Details(Details::SCREENS[i]);
            i += 1;
        }
        all[N] = Self::Colors;
        all[N + 1] = Self::Mouse;
        all[N + 2] = Self::Prompt;
        all[N + 3] = Self::Sidebar;
        all
    };

    /// Whether it's on or off, so `space` switches it as `⏎` does.
    pub fn switches(self) -> bool {
        self != Self::Sidebar
    }
}

/// The Settings screen: what only it holds, and where its list is.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Whether you want colors; `NO_COLOR` still wins.
    pub colors: bool,
    /// Whether `NO_COLOR` was set when the TUI started.
    pub no_color: bool,
    /// Where the display is kept, once the runtime said: a detail.
    pub file: Option<PathBuf>,
    /// The line selected; `App::settings_line` is the one the keys are on.
    pub selected: Line,
    /// The factory's projects and their folders, once forged listed them,
    /// or why it couldn't.
    pub projects: Option<Result<Vec<ProjectInfo>, String>>,
    /// Which of them is the default, as it's changed here.
    pub default_project: DefaultProject,
    /// Whether `/secrets` opened the screen, to land on the secrets once
    /// they're listed.
    pub to_secrets: bool,
    /// The sidebar's width while `⏎` changes it: kept as the display's
    /// only on `⏎` again, dropped on `esc` or when you leave the screen.
    pub resizing: Option<u16>,
    /// The page's top row while `↑`/`↓` read past rows no line stands on;
    /// `None` while the page shows the selected line's view.
    pub read: Option<usize>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            colors: Display::default().colors,
            no_color: false,
            file: None,
            selected: Line::default(),
            projects: None,
            default_project: DefaultProject::default(),
            to_secrets: false,
            resizing: None,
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
            app.focus = Focus::Navigating;
        }
        app.panes.wanted = display.sidebar;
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
            details: self.details.clone(),
            colors: self.settings.colors,
            mouse: self.mouse_captured,
            prompt: !self.prompt_off,
            sidebar: self.panes.wanted,
        }
    }

    /// Take the mouse from the terminal, or give it back.
    pub(in crate::tui) fn switch_mouse(&mut self) -> Effect {
        self.mouse_captured = !self.mouse_captured;
        self.panes.dragging = false;
        if self.mouse_captured {
            Effect::CaptureMouse
        } else {
            Effect::ReleaseMouse
        }
    }

    /// A key in the Settings screen's list: a value being typed or a width
    /// being changed takes it first; then the arrows move, `⏎` acts on the
    /// selected line as its footer says, and `space` and `s` are the same as
    /// `⏎` where they switch or set.
    pub(in crate::tui) fn settings_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if let Some(effects) = self.secrets_entering_key(key) {
            return effects;
        }
        if self.settings.resizing.is_some() {
            self.resizing_key(key);
            return Vec::new();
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
            (KeyCode::Esc, _) => self.step_out(),
            (KeyCode::Up | KeyCode::Char('k'), _) => self.walk_on(false),
            (KeyCode::Down | KeyCode::Char('j'), _) => self.walk_on(true),
            (KeyCode::Enter, Line::Mac(setting)) => return self.change_setting(*setting),
            (KeyCode::Char(' '), Line::Mac(setting)) if setting.switches() => {
                return self.change_setting(*setting);
            }
            (KeyCode::Char('d'), Line::Mac(Setting::Sidebar)) => self.panes.wanted = None,
            (KeyCode::Enter | KeyCode::Char(' '), Line::Project(id)) => {
                return self.keep_line_shown(|app| app.ask_for_default(id));
            }
            (KeyCode::Enter | KeyCode::Char(' '), Line::Automation(name)) => {
                return self.keep_line_shown(|app| app.automations.switch(name));
            }
            (KeyCode::Enter | KeyCode::Char('s'), Line::Secret(_) | Line::Server(_)) => {
                return self.set_secret(&line);
            }
            (KeyCode::Char('d'), Line::Secret(_) | Line::Server(_)) => self.ask_to_delete(&line),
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
    /// rows no line stands on that haven't been shown yet; up from the
    /// first line and the page's top, the header again.
    fn walk_on(&mut self, down: bool) {
        let walk = view::settings_walk(self, down);
        self.walk(walk, if down { 1 } else { -1 });
    }

    /// Do what `walk` says, one line on (`1`) or back (`-1`).
    pub(super) fn walk(&mut self, walk: SettingsWalk, way: isize) {
        match walk {
            SettingsWalk::Move => {
                self.settings_step(way);
                self.settings.read = None;
            }
            SettingsWalk::Read(top) => self.settings.read = Some(top),
            SettingsWalk::Out => self.step_out(),
            SettingsWalk::Stay => {}
        }
    }

    /// `⏎` on `setting`: switch it, or start changing the sidebar's width
    /// from what it is now.
    fn change_setting(&mut self, setting: Setting) -> Vec<Effect> {
        match setting {
            Setting::Details(screen) => self.switch_details_of(screen),
            Setting::Colors => self.settings.colors = !self.settings.colors,
            Setting::Mouse => return vec![self.switch_mouse()],
            Setting::Prompt if self.prompt_off => self.show_prompt(),
            Setting::Prompt => self.hide_prompt(),
            Setting::Sidebar => self.settings.resizing = Some(self.panes.sidebar()),
        }
        Vec::new()
    }

    /// A key while the sidebar's width is changed: `←`/`→` take a column
    /// off or add one, within what fits; `⏎` keeps it and `esc` puts the
    /// old one back. No other key does anything.
    fn resizing_key(&mut self, key: KeyEvent) {
        let Some(width) = self.resizing() else {
            self.settings.resizing = None;
            return;
        };
        let widest = widest(self.panes.width);
        match key.code {
            KeyCode::Left | KeyCode::Char('h') => {
                self.settings.resizing = Some(width.saturating_sub(1).max(SIDEBAR_MIN));
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.settings.resizing = Some((width + 1).min(widest));
            }
            KeyCode::Enter => {
                self.panes.wanted = Some(width);
                self.settings.resizing = None;
            }
            KeyCode::Esc => self.settings.resizing = None,
            _ => {}
        }
    }

    /// The sidebar's width being changed, within what fits the terminal
    /// now; `None` unless it's being changed and the terminal has a
    /// sidebar.
    pub fn resizing(&self) -> Option<u16> {
        let width = self.settings.resizing?;
        (self.panes.width >= SIDEBAR_FROM)
            .then(|| width.clamp(SIDEBAR_MIN, widest(self.panes.width)))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::keys::tests::{press, type_text, with_bots};

    /// A display unlike the defaults in every way.
    fn changed() -> Display {
        Display {
            details: [Screen::Files, Screen::Chat].into_iter().collect(),
            colors: false,
            mouse: false,
            prompt: false,
            sidebar: Some(34),
        }
    }

    #[test]
    fn a_display_written_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forge").join(FILE);
        changed().write(&path).unwrap();
        assert_eq!(Display::read(&path), changed());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("files = true"), "screens by name: {text}");
        assert!(text.contains("board = false"), "{text}");

        Display::default().write(&path).unwrap();
        assert_eq!(Display::read(&path), Display::default(), "no sidebar");
    }

    #[test]
    fn a_missing_or_broken_file_is_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        assert_eq!(Display::read(&path), Display::default(), "missing");
        for broken in [
            "colors = [",
            "colors = \"yes\"",
            "\u{0}\u{ff}",
            "sidebar = -3",
        ] {
            std::fs::write(&path, broken).unwrap();
            assert_eq!(Display::read(&path), Display::default(), "{broken:?}");
        }
        std::fs::write(&path, "mouse = false\n").unwrap();
        let read = Display::read(&path);
        assert!(!read.mouse);
        assert!(read.colors, "a key it doesn't name is the default");
        assert!(read.prompt, "from before the prompt could be hidden");
        std::fs::write(
            &path,
            "sidebar = 3\n[details]\ngit = true\nsecrets = true\nboard = true\nnope = true\n",
        )
        .unwrap();
        let read = Display::read(&path);
        assert_eq!(read.sidebar, Some(SIDEBAR_MIN), "brought within its ends");
        assert_eq!(read.details, [Screen::Board].into_iter().collect());
    }

    #[test]
    fn a_file_that_still_names_waiting_or_runs_is_read_and_they_are_no_longer_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "colors = false\nmouse = false\nprompt = false\nsidebar = 34\n\
             [details]\nchat = true\nwaiting = true\nruns = false\nfiles = true\n",
        )
        .unwrap();
        let read = Display::read(&path);
        assert_eq!(read, changed(), "its other settings kept");
        assert!(!read.details.shows(Screen::Waiting));

        read.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("waiting"), "{text}");
        assert!(
            !text.contains("runs"),
            "the runs always show theirs: {text}"
        );
    }

    #[test]
    fn settings_lists_a_details_switch_for_each_screen_that_has_details() {
        let switches: Vec<Screen> = Setting::ALL
            .iter()
            .filter_map(|s| match s {
                Setting::Details(screen) => Some(*screen),
                _ => None,
            })
            .collect();
        assert_eq!(switches, Details::SCREENS);
        assert_eq!(
            Setting::ALL[Details::SCREENS.len()..],
            [
                Setting::Colors,
                Setting::Mouse,
                Setting::Prompt,
                Setting::Sidebar
            ]
        );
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
        app.show(Screen::Files, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(kept.differs(&app.display()));
        kept.keep(app.display()).unwrap();
        let read = Display::read(&path);
        assert!(read.details.shows(Screen::Files), "the switch is kept");
        assert!(!kept.differs(&app.display()));

        let again = App::with_display(read, false, path);
        assert!(again.details.shows(Screen::Files), "and comes back");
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
        assert_eq!(app.focus, Focus::Typing);
        press(&mut app, KeyCode::BackTab);
        kept.keep(app.display()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("prompt = false"), "{text}");

        let mut again = App::with_display(Display::read(&path), false, path);
        assert!(!again.prompt_shown());
        assert!(!kept.differs(&again.display()));
        press(&mut again, KeyCode::BackTab);
        assert!(again.prompt_shown() && kept.differs(&again.display()));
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
        let mut app = on_settings();
        press(&mut app, KeyCode::BackTab);
        let mut app = sent_from(app);
        select(&mut app, Setting::Prompt);
        assert!(app.prompt_shown() && app.prompt_off);
        let keys = crate::tui::keys::tests::hint_line(&app);
        assert!(keys.contains("⏎ show it"), "{keys}");
        assert!(keys.contains("⇧tab hide"), "{keys}");
        press(&mut app, KeyCode::Enter);
        assert!(app.prompt_shown() && app.display().prompt, "it stays");
    }

    #[test]
    fn the_app_shows_the_display_it_is_given_and_no_color_wins() {
        let app = App::with_display(changed(), false, "/t/tui.toml".into());
        assert_eq!(app.display(), changed());
        assert!(!app.mouse_captured);
        assert_eq!(app.panes.wanted, Some(34));
        assert!(!app.settings.colored(), "colors off");

        let on = Display::default();
        let app = App::with_display(on.clone(), false, "/t/tui.toml".into());
        assert!(app.settings.colored());
        let app = App::with_display(on.clone(), true, "/t/tui.toml".into());
        assert!(!app.settings.colored(), "NO_COLOR wins over colors on");
        assert_eq!(app.display(), on, "and isn't kept as colors off");
    }

    /// The app on the Settings screen's list, opened as you would.
    pub(crate) fn on_settings() -> App {
        let mut app = with_bots();
        app.settings.file = Some("/Users/erik/Library/Application Support/forge/tui.toml".into());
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
        assert_eq!((app.screen, app.focus), (Screen::Settings, Focus::Within));
        press(&mut app, KeyCode::Enter);
        assert!(app.details.shows(Screen::Chat));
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
        press(&mut app, KeyCode::Up);
        assert_eq!(app.focus, Focus::Navigating, "up from the top");
    }

    #[test]
    fn space_and_s_do_as_enter_where_they_switch_or_set_and_nothing_else() {
        use crate::tui::settings::lines::tests::on_factory;
        for line in on_factory().settings_lines() {
            let enter = after(on_factory, &line, KeyCode::Enter);
            let second = match line {
                Line::Mac(Setting::Sidebar) => {
                    let space = after(on_factory, &line, KeyCode::Char(' '));
                    assert_eq!(space, (Vec::new(), before(on_factory, &line)));
                    continue;
                }
                Line::Mac(_) | Line::Project(_) | Line::Automation(_) => KeyCode::Char(' '),
                Line::Secret(_) | Line::Server(_) => KeyCode::Char('s'),
            };
            assert_eq!(after(on_factory, &line, second), enter, "{line:?}");
        }
    }

    #[test]
    fn the_sidebars_width_changes_within_its_ends_and_is_kept_only_on_enter() {
        for (width, widest) in [(80, 35), (130, 48)] {
            let mut app = on_settings();
            app.update(crate::tui::app::Msg::Resized { width, height: 30 });
            select(&mut app, Setting::Sidebar);
            let usual = app.panes.sidebar();
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.resizing(), Some(usual), "{width}");
            for _ in 0..60 {
                press(&mut app, KeyCode::Right);
            }
            assert_eq!(app.resizing(), Some(widest), "{width}");
            assert_eq!(app.display().sidebar, None, "not kept yet");
            for _ in 0..60 {
                press(&mut app, KeyCode::Left);
            }
            assert_eq!(app.resizing(), Some(SIDEBAR_MIN), "{width}");
            for key in [KeyCode::Down, KeyCode::Up, KeyCode::Char('v')] {
                press(&mut app, key);
            }
            assert_eq!(app.settings_line(), Line::Mac(Setting::Sidebar));
            assert!(!app.details.shows(Screen::Settings), "v is nothing here");
            press(&mut app, KeyCode::Right);
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.settings.resizing, None);
            assert_eq!(app.display().sidebar, Some(SIDEBAR_MIN + 1), "kept");
            assert_eq!(app.panes.sidebar(), SIDEBAR_MIN + 1);

            // Put back on esc, and when you leave the screen.
            press(&mut app, KeyCode::Enter);
            press(&mut app, KeyCode::Right);
            press(&mut app, KeyCode::Esc);
            assert_eq!(app.settings.resizing, None);
            assert_eq!(app.focus, Focus::Within, "esc left the width only");
            assert_eq!(app.display().sidebar, Some(SIDEBAR_MIN + 1));
            press(&mut app, KeyCode::Enter);
            press(&mut app, KeyCode::Right);
            crate::tui::keys::tests::ctrl(&mut app, 'j');
            app.show(Screen::Settings, Focus::Within);
            assert_eq!(app.settings.resizing, None);
            assert_eq!(app.display().sidebar, Some(SIDEBAR_MIN + 1));

            // `d`: the terminal's width again.
            press(&mut app, KeyCode::Char('d'));
            assert_eq!(app.display().sidebar, None);
            assert_eq!(app.panes.sidebar(), usual);
        }
    }

    #[test]
    fn a_width_change_ends_when_the_terminal_narrows_past_the_sidebar() {
        use crate::tui::app::Msg;
        let mut app = on_settings();
        app.update(Msg::Resized {
            width: 80,
            height: 30,
        });
        select(&mut app, Setting::Sidebar);
        press(&mut app, KeyCode::Enter);
        assert!(app.resizing().is_some());
        app.update(Msg::Resized {
            width: 60,
            height: 30,
        });
        assert!(!hint_line(&app).contains("←/→"), "{}", hint_line(&app));
        assert_eq!(app.settings.resizing, None, "not armed again by widening");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.focus, Focus::Navigating, "esc steps out at once");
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
                Line::Mac(Setting::Details(Screen::Chat)),
                "↑/↓ setting   tab write   ⏎ switch on   esc screens",
            ),
            (
                Line::Mac(Setting::Colors),
                "↑/↓ setting   tab write   ⏎ switch off   esc screens",
            ),
            (
                Line::Mac(Setting::Mouse),
                "↑/↓ setting   tab write   ⏎ give it back   esc screens",
            ),
            (
                Line::Mac(Setting::Sidebar),
                "↑/↓ setting   tab write   ⏎ change   esc screens",
            ),
            (
                Line::Project("docs".into()),
                "↑/↓ setting   tab write   ⏎ make it the default   esc screens",
            ),
            (
                Line::Automation("review-on-commit".into()),
                "↑/↓ setting   tab write   ⏎ switch off   esc screens",
            ),
            (
                Line::Automation("heal-incident".into()),
                "↑/↓ setting   tab write   ⏎ switch on   esc screens",
            ),
            (
                Line::Secret("STRIPE_TEST_KEY".into()),
                "↑/↓ setting   tab write   ⏎ replace   d delete   esc screens",
            ),
            (
                Line::Server("github".into()),
                "↑/↓ setting   tab write   ⏎ connect   esc screens",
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
            "↑/↓ setting   tab write   ⏎ take it   esc screens"
        );
        select(&mut app, Setting::Sidebar);
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            hint_line(&app),
            "←/→ narrower, wider   ⏎ keep   esc put back"
        );
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            hint_line(&app),
            "↑/↓ setting   tab write   ⏎ change   d terminal's width   esc screens"
        );

        let mut app = crate::tui::secrets::tests::on_secrets();
        assert_eq!(
            hint_line(&app),
            "↑/↓ setting   tab write   ⏎ set   esc screens"
        );
        crate::tui::settings::lines::tests::select(&mut app, &Line::Server("docs".into()));
        assert_eq!(
            hint_line(&app),
            "↑/↓ setting   tab write   ⏎ connect again   d disconnect   esc screens"
        );
    }

    #[test]
    fn a_dragged_width_is_part_of_the_display() {
        use crate::tui::app::Msg;
        use crate::tui::mouse::tests::at;
        use ratatui::crossterm::event::{MouseButton, MouseEventKind};
        let mut app = App::default();
        app.update(Msg::Resized {
            width: 120,
            height: 40,
        });
        crate::tui::view::tests::screen(&app, 120, 40);
        app.mouse(at(MouseEventKind::Down(MouseButton::Left), 30, 10));
        app.mouse(at(MouseEventKind::Drag(MouseButton::Left), 38, 10));
        app.mouse(at(MouseEventKind::Up(MouseButton::Left), 38, 10));
        assert_eq!(app.display().sidebar, Some(38));
    }
}
