//! This Mac's display (spec §17.2, settings): which screens show their
//! details, whether colors are on, whether the TUI takes the mouse, and
//! the sidebar's width. The TUI keeps it in `tui.toml` in Forge's data
//! folder, never in forged's `local.toml`: it's read once when the TUI
//! starts and handed to the app, and the runtime writes it again whenever
//! it changes. A missing or broken file is the defaults. `NO_COLOR` still
//! wins over colors on. The Settings screen's state and its keys are here;
//! its parts and lines are `lines`', and how it's drawn is
//! `view::settings`'s. The factory's settings that forged reports are read
//! only here, beyond what their own modules do: switching an automation on
//! this Mac (`automations`) and a secret's value or a server's connection
//! (`secrets`).

pub mod lines;

use super::app::{App, Effect, Screen};
use super::details::Details;
use super::panes::{SIDEBAR_MAX, SIDEBAR_MIN};
use anyhow::Context;
use forge_proto::ProjectInfo;
use lines::Line;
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
    /// The sidebar's width as you dragged it; `None` for the terminal's.
    pub sidebar: Option<u16>,
}

impl Default for Display {
    /// Every screen's details off, colors on, the mouse taken, and the
    /// sidebar as wide as the terminal makes it.
    fn default() -> Self {
        Self {
            details: Details::default(),
            colors: true,
            mouse: true,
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
    /// Shown, but changed by dragging the divider in the chat.
    Sidebar,
}

impl Setting {
    /// The lines in the order they stand: one for each screen in
    /// [`Details::SCREENS`], so a screen added there is listed too, then
    /// the rest.
    pub const ALL: [Self; Details::SCREENS.len() + 3] = {
        const N: usize = Details::SCREENS.len();
        let mut all = [Self::Colors; N + 3];
        let mut i = 0;
        while i < N {
            all[i] = Self::Details(Details::SCREENS[i]);
            i += 1;
        }
        all[N] = Self::Colors;
        all[N + 1] = Self::Mouse;
        all[N + 2] = Self::Sidebar;
        all
    };

    /// Whether `space` changes it.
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
    /// Whether `/secrets` opened the screen, to land on the secrets once
    /// they're listed.
    pub to_secrets: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            colors: Display::default().colors,
            no_color: false,
            file: None,
            selected: Line::default(),
            projects: None,
            to_secrets: false,
        }
    }
}

impl Settings {
    /// Whether the TUI draws in color: you want it, and `NO_COLOR` isn't
    /// set.
    pub fn colored(&self) -> bool {
        self.colors && !self.no_color
    }

    /// The projects as listed; none until they are.
    pub fn listed_projects(&self) -> &[ProjectInfo] {
        match &self.projects {
            Some(Ok(list)) => list,
            _ => &[],
        }
    }
}

impl App {
    /// An app that shows `display`, kept in `file`, with `NO_COLOR` set or
    /// not.
    pub fn with_display(display: Display, no_color: bool, file: PathBuf) -> Self {
        let mut app = Self::default();
        app.details = display.details;
        app.mouse_captured = display.mouse;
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

    /// A key in the Settings screen's list: a value being typed or a
    /// delete waiting for `y` takes it first; then the arrows move, and
    /// the selected line's part acts on the rest.
    pub(in crate::tui) fn settings_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if let Some(effects) = self.secrets_entering_key(key) {
            return effects;
        }
        // You've moved on: a late list doesn't take you to the secrets.
        self.settings.to_secrets = false;
        let line = self.settings_line();
        match (key.code, &line) {
            (KeyCode::Esc, _) => self.step_out(),
            // Up from the first line is the header again.
            (KeyCode::Up | KeyCode::Char('k'), _) => {
                if !self.settings_step(-1) {
                    self.step_out();
                }
            }
            (KeyCode::Down | KeyCode::Char('j'), _) => {
                self.settings_step(1);
            }
            (KeyCode::Char(' '), Line::Mac(setting)) => return self.switch_setting(*setting),
            (KeyCode::Char(' '), Line::Automation(name)) => return self.automations.switch(name),
            (KeyCode::Char('s' | 'd'), Line::Secret(_) | Line::Server(_)) => {
                return self.secret_key(&line, key);
            }
            _ => {}
        }
        Vec::new()
    }

    /// `space`: change `setting`.
    fn switch_setting(&mut self, setting: Setting) -> Vec<Effect> {
        match setting {
            Setting::Details(screen) => self.switch_details_of(screen),
            Setting::Colors => {
                self.settings.colors = !self.settings.colors;
                Vec::new()
            }
            Setting::Mouse => vec![self.switch_mouse()],
            Setting::Sidebar => Vec::new(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::Focus;
    use crate::tui::keys::tests::{press, type_text, with_bots};

    /// A display unlike the defaults in every way.
    fn changed() -> Display {
        Display {
            details: [Screen::Runs, Screen::Chat].into_iter().collect(),
            colors: false,
            mouse: false,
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
        assert!(text.contains("runs = true"), "screens by name: {text}");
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
    fn a_file_that_still_names_waiting_is_read_and_waiting_is_no_longer_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "colors = false\nmouse = false\nsidebar = 34\n\
             [details]\nchat = true\nwaiting = true\nruns = true\n",
        )
        .unwrap();
        let read = Display::read(&path);
        assert_eq!(read, changed(), "its other settings kept");
        assert!(!read.details.shows(Screen::Waiting));

        read.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("waiting"), "{text}");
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
            [Setting::Colors, Setting::Mouse, Setting::Sidebar]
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
        app.show(Screen::Runs, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(kept.differs(&app.display()));
        kept.keep(app.display()).unwrap();
        let read = Display::read(&path);
        assert!(read.details.shows(Screen::Runs), "the switch is kept");
        assert!(!kept.differs(&app.display()));

        let again = App::with_display(read, false, path);
        assert!(again.details.shows(Screen::Runs), "and comes back");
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

    #[test]
    fn space_changes_the_selected_setting_and_the_sidebar_only_shows() {
        let mut app = on_settings();
        assert_eq!((app.screen, app.focus), (Screen::Settings, Focus::Within));
        assert_eq!(
            app.settings_line(),
            Line::Mac(Setting::Details(Screen::Chat))
        );
        press(&mut app, KeyCode::Char(' '));
        assert!(app.details.shows(Screen::Chat));
        select(&mut app, Setting::Details(Screen::Board));
        press(&mut app, KeyCode::Char(' '));
        assert!(app.details.shows(Screen::Board), "{:?}", app.details);
        select(&mut app, Setting::Details(Screen::Runs));
        press(&mut app, KeyCode::Char(' '));
        app.runs_tab = crate::tui::app::RunsTab::Log;
        press(&mut app, KeyCode::Char(' '));
        assert_eq!(
            app.runs_tab,
            crate::tui::app::RunsTab::Runs,
            "the runs' log tab goes with their details"
        );

        select(&mut app, Setting::Colors);
        press(&mut app, KeyCode::Char(' '));
        assert!(!app.settings.colors);
        assert!(!app.display().colors);

        select(&mut app, Setting::Mouse);
        assert_eq!(press(&mut app, KeyCode::Char(' ')), [Effect::ReleaseMouse]);
        assert!(!app.display().mouse);
        assert_eq!(press(&mut app, KeyCode::Char(' ')), [Effect::CaptureMouse]);

        select(&mut app, Setting::Sidebar);
        let before = app.display();
        assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
        assert_eq!(app.display(), before, "dragged, not switched");
        press(&mut app, KeyCode::Down);
        assert_eq!(
            app.settings_line(),
            Line::Defaults,
            "This Mac's last line, then the factory's, here only its files"
        );
        for _ in 0..app.settings_lines().len() {
            press(&mut app, KeyCode::Down);
        }
        assert_eq!(
            app.settings_line(),
            Line::Bot("developer".into()),
            "the last line"
        );
        assert_eq!(press(&mut app, KeyCode::Char(' ')), [], "read only");

        while app.settings_line() != Line::default() {
            press(&mut app, KeyCode::Up);
        }
        press(&mut app, KeyCode::Up);
        assert_eq!(app.focus, Focus::Navigating, "up from the top");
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
        app.mouse(at(MouseEventKind::Down(MouseButton::Left), 30, 10));
        app.mouse(at(MouseEventKind::Drag(MouseButton::Left), 38, 10));
        app.mouse(at(MouseEventKind::Up(MouseButton::Left), 38, 10));
        assert_eq!(app.display().sidebar, Some(38));
    }
}
