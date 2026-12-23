//! The keys of the Runs screen: from tab to tab, its runs tab and its log
//! tab (spec §10.4).

use crate::tui::app::{App, Effect, Focus, Request, RunsTab, Screen};
use forge_proto::RunSummary;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    pub(super) fn runs_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let way = match key.code {
            // Letters are the search's while you write one.
            _ if self.log.typing.is_some() => None,
            KeyCode::Char('h') | KeyCode::Left => Some(-1),
            KeyCode::Char('l') | KeyCode::Right => Some(1),
            _ => None,
        };
        if let Some(way) = way {
            let beside = self.runs_tab.beside(way);
            return beside.map_or_else(Vec::new, |tab| self.show_runs_tab(tab));
        }
        match self.runs_tab {
            RunsTab::Runs => {}
            RunsTab::Automations => return self.automations_key(key),
            RunsTab::Log => return self.log_key(key),
        }
        let selected = self.runs.get(self.run_cursor).map(|r| r.number);
        match key.code {
            KeyCode::Esc => self.step_out(),
            // Up from the first run is the header again.
            KeyCode::Char('k') | KeyCode::Up if self.run_cursor == 0 => self.step_out(),
            KeyCode::Char('j') | KeyCode::Down => {
                return self.step_run(1);
            }
            KeyCode::Char('k') | KeyCode::Up => return self.step_run(-1),
            KeyCode::Char('r') => {
                return selected
                    .map(|n| Effect::Request(Request::Resume(n)))
                    .into_iter()
                    .collect();
            }
            KeyCode::Char('d') => {
                return selected.map_or_else(Vec::new, |n| self.warn_of_discard(n));
            }
            _ => {}
        }
        Vec::new()
    }

    /// The runs, listed anew. The selection is a run, not a row, as newer
    /// ones come above it; it's the newest until you go to the list.
    pub(in crate::tui) fn runs_listed(&mut self, runs: Vec<RunSummary>) -> Vec<Effect> {
        let in_it = self.screen == Screen::Runs && self.focus != Focus::Navigating;
        let chosen = self.run_cursor > 0 || in_it;
        let selected = self.runs.get(self.run_cursor).filter(|_| chosen);
        let selected = selected.map(|r| r.number);
        self.runs = runs;
        let at = self.runs.iter().position(|r| Some(r.number) == selected);
        let last = self.runs.len().saturating_sub(1);
        self.run_cursor = at.unwrap_or(self.run_cursor.min(last));
        self.load_detail()
    }

    /// Move `by` runs in the list, stopping at its ends.
    pub(in crate::tui) fn step_run(&mut self, by: isize) -> Vec<Effect> {
        let last = self.runs.len().saturating_sub(1);
        self.run_cursor = self.run_cursor.saturating_add_signed(by).min(last);
        self.load_detail()
    }

    /// Select run `number`, if it's listed.
    pub(in crate::tui) fn pick_run(&mut self, number: u64) -> Vec<Effect> {
        if let Some(at) = self.runs.iter().position(|r| r.number == number) {
            self.run_cursor = at;
        }
        self.load_detail()
    }

    /// Show a tab of the Runs screen; the log loads the first time.
    pub(in crate::tui) fn show_runs_tab(&mut self, tab: RunsTab) -> Vec<Effect> {
        self.runs_tab = tab;
        match tab {
            RunsTab::Log if !self.log.loaded => {
                vec![Effect::Request(Request::LoadLog(self.log.search.clone()))]
            }
            RunsTab::Log => Vec::new(),
            RunsTab::Runs => vec![Effect::Request(Request::LoadRuns)],
            RunsTab::Automations => {
                self.automations.opened();
                vec![Self::load_automations()]
            }
        }
    }

    /// The log tab: move, and `f` to search (spec §10.4, §17.3).
    fn log_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if let Some(typed) = &mut self.log.typing {
            match key.code {
                KeyCode::Esc => self.log.typing = None,
                KeyCode::Enter => {
                    self.log.search = typed.trim().to_string();
                    self.log.typing = None;
                    return vec![Effect::Request(Request::LoadLog(self.log.search.clone()))];
                }
                KeyCode::Backspace => {
                    typed.pop();
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => typed.push(c),
                _ => {}
            }
            return Vec::new();
        }
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.log.step(1),
            KeyCode::Char('k') | KeyCode::Up => self.log.step(-1),
            KeyCode::Char('f') => self.log.typing = Some(self.log.search.clone()),
            KeyCode::Esc if !self.log.search.is_empty() => {
                self.log.search.clear();
                return vec![Effect::Request(Request::LoadLog(String::new()))];
            }
            KeyCode::Esc => self.step_out(),
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{Effect, Focus, Msg, Request, RunsTab, Screen};
    use crate::tui::keys::tests::{hint_line, press, type_text, with_bots};
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn the_log_tab_loads_once_and_searches() {
        let mut app = with_bots();
        type_text(&mut app, "/runs");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.focus, Focus::Within, "a command lands in the list");
        press(&mut app, KeyCode::Right);
        assert_eq!(app.runs_tab, RunsTab::Automations);
        assert_eq!(
            press(&mut app, KeyCode::Right),
            [Effect::Request(Request::LoadLog(String::new()))]
        );
        assert_eq!(app.runs_tab, RunsTab::Log);
        app.update(Msg::Log {
            search: String::new(),
            events: Vec::new(),
        });
        press(&mut app, KeyCode::Left);
        assert_eq!(press(&mut app, KeyCode::Right), [], "loaded already");

        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Left);
        assert_eq!(app.runs_tab, RunsTab::Log, "not while you write there");
        type_text(&mut app, "cargo hl");
        assert_eq!(app.screen, Screen::Runs, "they're typed");
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::LoadLog("cargo".into()))]
        );
        assert_eq!(
            hint_line(&app),
            "←/→ tabs · ↑/↓ move · tab write · ⇧tab hide · f find · esc clear search · \
             / commands · ! shell"
        );
        assert_eq!(
            press(&mut app, KeyCode::Esc),
            [Effect::Request(Request::LoadLog(String::new()))]
        );
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.screen, app.focus), (Screen::Runs, Focus::Navigating));
    }
}
