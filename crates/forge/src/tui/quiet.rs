//! The page of the quiet projects (spec §17.2): those the sidebar leaves
//! out, the last used first, with what the picked one is about. `12 quiet`
//! under the projects opens it, and it takes Waiting's keys: `⏎` steps into
//! the list, the arrows pick, and `⏎` opens that project's chat.
//!
//! One that wakes leaves the list. If it was the one you had picked, the
//! next takes its place, and takes `⏎` only once it has been on screen long
//! enough to be seen.

use super::app::{App, CARD_SETTLE, Effect, Focus, Screen};
use forge_proto::ProjectInfo;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::time::Instant;

/// Which project the page has picked.
#[derive(Debug, Clone, Default)]
pub struct Quiet {
    picked: Option<String>,
    /// Where it is in the list.
    place: usize,
    /// Whether it came in another's place.
    came: Came,
}

/// Whether the picked project came there by itself.
#[derive(Debug, Clone, Copy, Default)]
enum Came {
    /// You picked it.
    #[default]
    No,
    /// It did, and hasn't been drawn.
    Unseen,
    /// It did, and was first drawn then.
    Seen(Instant),
}

impl App {
    /// The projects the sidebar leaves out, the last used first.
    pub fn quiet_projects(&self) -> impl Iterator<Item = &ProjectInfo> {
        let all = self.projects.list.iter();
        let mut quiet: Vec<&ProjectInfo> = all.filter(|project| !self.lists(project)).collect();
        quiet.sort_by_key(|project| std::cmp::Reverse(project.last_at_ms));
        quiet.into_iter()
    }

    /// The one the page has picked: the one it had, or else what's now in
    /// its place.
    pub fn quiet_picked(&self) -> Option<&ProjectInfo> {
        let quiet: Vec<&ProjectInfo> = self.quiet_projects().collect();
        let picked = self.quiet.picked.as_deref();
        let kept = quiet.iter().find(|p| Some(p.name.as_str()) == picked);
        let last = quiet.len().checked_sub(1)?;
        kept.or_else(|| quiet.get(self.quiet.place.min(last)))
            .copied()
    }

    /// Go to the page as to any row of the sidebar.
    pub(super) fn go_to_quiet(&mut self) -> Vec<Effect> {
        let effects = self.show(Screen::Quiet, Focus::Navigating);
        self.pick_quiet(0);
        effects
    }

    /// Move `by` in the list, stopping at the ends.
    pub(super) fn pick_quiet(&mut self, by: isize) {
        let names: Vec<String> = self.quiet_projects().map(|p| p.name.clone()).collect();
        let here = self.quiet_picked().map(|project| &project.name);
        let here = here.and_then(|name| names.iter().position(|n| n == name));
        let last = names.len().saturating_sub(1);
        let to = here.unwrap_or(0).saturating_add_signed(by).min(last);
        self.quiet = Quiet {
            picked: names.into_iter().nth(to),
            place: to,
            came: Came::No,
        };
    }

    /// A click on `name` in the list: it's picked, and once it was, it
    /// opens.
    pub(super) fn click_quiet(&mut self, name: &str, was: Focus) -> Vec<Effect> {
        let picked = self.quiet_picked().is_some_and(|p| p.name == name);
        if picked && was == Focus::Within {
            return self.open_quiet();
        }
        let place = self.quiet_projects().position(|p| p.name == name);
        if let Some(place) = place {
            self.quiet.place = place;
            self.quiet.picked = Some(name.into());
            self.quiet.came = Came::No;
        }
        Vec::new()
    }

    /// The picked project's chat, to write in.
    fn open_quiet(&mut self) -> Vec<Effect> {
        let settled = match self.quiet.came {
            Came::No => true,
            Came::Unseen => false,
            Came::Seen(at) => at.elapsed() >= CARD_SETTLE,
        };
        match self.quiet_picked().filter(|_| settled) {
            Some(project) => {
                let name = project.name.clone();
                self.go_to_chat(&name, Focus::Typing)
            }
            None => Vec::new(),
        }
    }

    /// A key while you navigate and the page is open.
    pub(super) fn quiet_passed(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up => return self.step_side(-1),
            KeyCode::Down => return self.step_side(1),
            KeyCode::Esc => return self.show(Screen::Chat, Focus::Navigating),
            KeyCode::Enter => self.focus = Focus::Within,
            _ => {}
        }
        Vec::new()
    }

    /// A key in its list.
    pub(super) fn quiet_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let first = self.quiet_projects().next().map(|p| &p.name);
        let on_the_first = first == self.quiet_picked().map(|p| &p.name);
        match key.code {
            KeyCode::Up | KeyCode::Char('k') if on_the_first => self.step_out(),
            KeyCode::Up | KeyCode::Char('k') => self.pick_quiet(-1),
            KeyCode::Down | KeyCode::Char('j') => self.pick_quiet(1),
            KeyCode::Esc => self.step_out(),
            KeyCode::Enter => return self.open_quiet(),
            _ => {}
        }
        Vec::new()
    }

    /// The projects were listed anew: what took the picked one's place has
    /// to be seen first, and a page with none left goes back to the chat.
    pub(super) fn quiet_listed(&mut self) -> Vec<Effect> {
        if self.screen != Screen::Quiet {
            return Vec::new();
        }
        let Some(name) = self.quiet_picked().map(|p| p.name.clone()) else {
            return self.back_to_chat();
        };
        let place = self.quiet_projects().position(|p| p.name == name);
        self.quiet.place = place.unwrap_or(0);
        if self.quiet.picked.as_ref() != Some(&name) {
            self.quiet.picked = Some(name);
            self.quiet.came = Came::Unseen;
        }
        Vec::new()
    }

    /// The page was drawn at `at`.
    pub(super) fn quiet_drawn(&mut self, at: Instant) {
        if self.screen == Screen::Quiet && matches!(self.quiet.came, Came::Unseen) {
            self.quiet.came = Came::Seen(at);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::{hint_line, press, with_bots};
    use crate::tui::projects::tests::{listed, project, shop};

    /// Those of `quiet`, the first used last, beside `shop` and `web`.
    fn projects(quiet: &[&str]) -> Msg {
        let quiet = quiet.iter().zip(1..).map(|(name, at)| ProjectInfo {
            quiet: true,
            last_at_ms: at,
            ..project(name, &[])
        });
        let mut all = vec![shop(&["developer"]), project("web", &[])];
        all.extend(quiet);
        listed(all)
    }

    /// On their page, the keys still on the sidebar.
    pub(crate) fn passing() -> App {
        let mut app = with_bots();
        app.update(projects(&["a", "b", "c"]));
        app.go_to_quiet();
        app
    }

    /// In their list.
    pub(crate) fn within() -> App {
        let mut app = passing();
        press(&mut app, KeyCode::Enter);
        app
    }

    fn picked(app: &App) -> Option<&str> {
        app.quiet_picked().map(|p| p.name.as_str())
    }

    #[test]
    fn the_last_used_is_first_and_enter_opens_its_chat() {
        let mut app = passing();
        let hints = hint_line(&app);
        let says = "←/→ screens · ↑/↓ projects, bots · ⏎ quiet projects · esc back to the chat · ";
        assert!(hints.starts_with(says), "{hints}");
        press(&mut app, KeyCode::Enter);
        let hints = hint_line(&app);
        let says = "↑/↓ project · ⏎ open its chat · esc screens · ";
        assert!(hints.starts_with(says), "{hints}");
        assert_eq!(picked(&app), Some("c"));
        press(&mut app, KeyCode::Down);
        assert_eq!(picked(&app), Some("b"));
        let effects = press(&mut app, KeyCode::Enter);
        assert!(!effects.is_empty(), "it loads");
        assert_eq!(
            (app.screen, app.focus, app.current.as_str()),
            (Screen::Chat, Focus::Typing, "b")
        );
        assert_eq!(app.places(), ["all", "shop", "b", "web"]);
    }

    #[test]
    fn up_from_the_first_and_esc_step_out_and_esc_again_is_the_chat() {
        for key in [KeyCode::Up, KeyCode::Esc] {
            let mut app = within();
            press(&mut app, key);
            assert_eq!((app.screen, app.focus), (Screen::Quiet, Focus::Navigating));
            press(&mut app, KeyCode::Esc);
            assert_eq!((app.screen, app.focus), (Screen::Chat, Focus::Navigating));
        }
    }

    /// A stray `⏎` never opens one you didn't pick.
    #[test]
    fn one_that_wakes_under_the_keys_gives_way_to_the_next_which_settles_first() {
        let mut app = within();
        press(&mut app, KeyCode::Down);
        app.update(projects(&["a", "c"]));
        assert_eq!(picked(&app), Some("a"), "the next one down");
        assert_eq!(press(&mut app, KeyCode::Enter), [], "not drawn yet");
        app.drawn(Instant::now());
        assert_eq!(press(&mut app, KeyCode::Enter), [], "just drawn");
        let seen = Instant::now().checked_sub(CARD_SETTLE);
        app.quiet.came = Came::Seen(seen.expect("up for that long"));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.current, "a");

        // Another waking leaves yours where it is, and it opens at once.
        let mut app = within();
        press(&mut app, KeyCode::Down);
        app.update(projects(&["a", "b"]));
        assert_eq!(picked(&app), Some("b"));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.current, "b");
    }

    #[test]
    fn when_the_last_wakes_the_chat_you_came_from_shows() {
        let mut app = within();
        app.update(projects(&[]));
        assert_eq!(
            (app.screen, app.focus, app.current.as_str()),
            (Screen::Chat, Focus::Navigating, "all")
        );
    }
}
