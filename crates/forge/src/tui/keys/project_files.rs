//! The keys of a project's files (spec §17.3): `↑`/`↓` light another one,
//! and its text is read on beside the list or under it. `⏎` opens a copy in
//! your text editor (`opening`). No key changes a file, as you ask a bot for
//! that in the prompt under the page.

use super::hint::{self, Hint};
use crate::tui::app::{App, Effect};
use crate::tui::page_prompt::Said;
use crate::tui::view;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

impl App {
    pub(super) fn project_files_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if matches!(self.page_said(), Some(Said::FileRemoved)) {
            self.unsay();
        }
        self.unsay_opened();
        match key.code {
            KeyCode::Enter => return self.open_copy(),
            KeyCode::Up | KeyCode::Char('k') => return self.step_project_file(-1),
            KeyCode::Down | KeyCode::Char('j') => return self.step_project_file(1),
            KeyCode::Home => self.read_file_on(|reading| reading.moved(isize::MIN)),
            KeyCode::End => self.read_file_on(|reading| reading.moved(isize::MAX)),
            KeyCode::Esc => self.go_out(),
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
    let has_text = app.file_text().is_some_and(Result::is_ok);
    keys.extend(has_text.then(|| Hint::new("⏎", "open")));
    keys.extend(goes_on.then(|| Hint::new("pgup/pgdn", "read")));
    keys.push(hint::to_prompt(app));
    keys.push(hint::out(app));
    keys
}
