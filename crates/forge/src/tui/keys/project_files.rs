//! The keys of a project's files (spec §17.3): `↑`/`↓` light another one,
//! and its text is read on beside the list or under it. No key changes a
//! file, as you ask a bot for that in the prompt under the page.

use super::hint::{self, Goes, Hint};
use crate::tui::app::{App, Effect};
use crate::tui::page_prompt::Said;
use crate::tui::view;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

impl App {
    pub(super) fn project_files_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if matches!(self.page_said(), Some(Said::FileRemoved)) {
            self.unsay();
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => return self.step_project_file(-1),
            KeyCode::Down | KeyCode::Char('j') => return self.step_project_file(1),
            KeyCode::Home => self.read_file_on(|reading| reading.moved(isize::MIN)),
            KeyCode::End => self.read_file_on(|reading| reading.moved(isize::MAX)),
            KeyCode::Left => return self.step_tab(-1),
            KeyCode::Right => return self.step_tab(1),
            KeyCode::Esc => return self.back_to_project(),
            _ => {}
        }
        Vec::new()
    }
}

pub(super) fn hints(app: &App) -> Vec<Hint> {
    let several = app.files_of_project().len() > 1;
    let goes_on = !view::project_file_reading(app).fits();
    let mut keys = Vec::new();
    keys.extend(several.then(|| Hint::new("↑/↓", "file")));
    keys.extend(goes_on.then(|| Hint::new("pgup/pgdn", "read")));
    keys.extend(hint::prompt(app));
    keys.push(hint::way_out(app, "back"));
    // They work on every page, so that Forge is on comes before them.
    keys.push(hint::screens().going(Goes::First));
    if app.lit_file().is_some() {
        keys.push(Hint::new("v", "details").going(Goes::First));
    }
    keys.push(Hint::new("/", "commands").going(Goes::First));
    keys.push(Hint::new("!", "shell").going(Goes::First));
    keys
}
