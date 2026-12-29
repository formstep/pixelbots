//! The keys of the factory page (spec §10.4, §17.3): its lists' are
//! `factory`'s; here are those of the two pages with keys of their own, the
//! runs and the log.

use crate::tui::app::{App, Effect, Part, Request};
use forge_proto::RunSummary;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    pub(super) fn factory_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match self.factory.part {
            Part::Overview | Part::Used | Part::Routines | Part::Connections => self.list_key(key),
            Part::Runs => self.runs_key(key),
            Part::Log => self.log_key(key),
        }
    }

    fn runs_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let selected = self.runs.get(self.run_cursor).map(|r| r.number);
        match key.code {
            KeyCode::Esc => return self.leave_part(),
            KeyCode::Char('j') | KeyCode::Down => {
                return self.step_run(1);
            }
            KeyCode::Char('k') | KeyCode::Up => return self.step_run(-1),
            KeyCode::Home => return self.step_run(isize::MIN),
            KeyCode::End => return self.step_run(isize::MAX),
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
        let chosen = self.run_cursor > 0 || self.on_runs();
        let selected = self.runs.get(self.run_cursor).filter(|_| chosen);
        let selected = selected.map(|r| r.number);
        self.follow_ends(&runs);
        self.runs = runs;
        self.say_who_goes_on();
        let at = self.runs.iter().position(|r| Some(r.number) == selected);
        let last = self.runs.len().saturating_sub(1);
        self.run_cursor = at.unwrap_or(self.run_cursor.min(last));
        self.keep_to_run();
        let effects = self.load_detail();
        if self.selected_run().is_some() {
            return effects;
        }
        // The factory page may have another line picked now.
        self.relisted()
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

    /// The log: move, and `f` to search (spec §10.4, §17.3).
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
            KeyCode::Home => self.log.step(isize::MIN),
            KeyCode::End => self.log.step(isize::MAX),
            KeyCode::Char('f') => self.log.typing = Some(self.log.search.clone()),
            KeyCode::Esc if !self.log.search.is_empty() => {
                self.log.search.clear();
                return vec![Effect::Request(Request::LoadLog(String::new()))];
            }
            KeyCode::Esc => return self.leave_part(),
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{Effect, Focus, Msg, Part, Request, Screen};
    use crate::tui::factory::Item;
    use crate::tui::keys::tests::{hint_line, press, type_text, with_bots};
    use ratatui::crossterm::event::KeyCode;

    /// The log is read once: after that, new events are added to it.
    #[test]
    fn the_log_loads_once_and_searches() {
        let mut app = with_bots();
        let all = Effect::Request(Request::LoadLog(String::new()));
        app.show(Screen::Factory, Focus::Within);
        app.pick_item_of_factory(Item::Page(Part::Log));
        assert_eq!(press(&mut app, KeyCode::Enter), std::slice::from_ref(&all));
        assert_eq!(app.factory.part, Part::Log);
        app.update(Msg::Log {
            search: String::new(),
            events: Vec::new(),
        });
        press(&mut app, KeyCode::Esc);
        assert_eq!(
            (app.focus(), app.factory.part, app.factory_item()),
            (Focus::Within, Part::Overview, Some(Item::Page(Part::Log))),
            "esc goes back to its line"
        );
        assert_eq!(press(&mut app, KeyCode::Enter), [], "loaded already");
        assert_eq!(app.factory.part, Part::Log);

        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Left);
        type_text(&mut app, "cargo hl");
        assert_eq!(app.screen, Screen::Factory, "they're typed");
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::LoadLog("cargo".into()))]
        );
        let keys = "↑/↓ line · tab ask · f find · esc clear search";
        assert_eq!(hint_line(&app), keys);
        assert_eq!(press(&mut app, KeyCode::Esc), [all]);
        assert_eq!(app.factory.part, Part::Log, "it only ends the search");
        for focus in [Focus::Within, Focus::Navigating] {
            press(&mut app, KeyCode::Esc);
            let at = (app.screen, app.focus(), app.factory.part);
            assert_eq!(at, (Screen::Factory, focus, Part::Overview));
        }
    }
}
