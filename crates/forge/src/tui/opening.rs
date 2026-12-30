//! Opening what's lit in your Mac's text editor (spec §17.3): which one, and
//! what the page says came of it. `calls::opening` does it, off the key path,
//! `mac` is what it takes of the disk and of `open`, and `copies` has the
//! copies of a project's files.

pub mod copies;
pub mod mac;

use super::app::{App, Effect, Screen};
use super::knowledge::placed;
use super::page_prompt::Said;

/// Something to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opening {
    /// A document of Knowledge, itself.
    Document {
        id: u64,
        home: Home,
        /// Relative to that folder.
        path: String,
    },
    /// A copy of a project's file, with the text its page shows.
    Copy {
        number: u64,
        name: String,
        text: String,
    },
}

/// The folder a document is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    Factory,
    MainProject,
}

impl Opening {
    /// The file's name, for you to read.
    fn name(&self) -> &str {
        match self {
            Self::Document { path, .. } => path.rsplit('/').next().unwrap_or(path),
            Self::Copy { name, .. } => name,
        }
    }

    /// Whether it's what's lit on the page you're on.
    fn is_lit(&self, app: &App) -> bool {
        match self {
            Self::Document { id, .. } => {
                let lit = app.knowledge.current().map(|a| a.id);
                app.screen == Screen::Knowledge && lit == Some(*id)
            }
            Self::Copy { number, .. } => {
                let lit = app.lit_file().map(|file| file.number);
                app.screen == Screen::ProjectFiles && lit == Some(*number)
            }
        }
    }
}

impl App {
    /// `⏎` on a document of Knowledge.
    pub(super) fn open_document(&mut self) -> Vec<Effect> {
        let Some(a) = self.knowledge.current() else {
            return Vec::new();
        };
        // One of the main project's is listed under its folder's name.
        let of_the_project = a
            .path
            .split_once('/')
            .filter(|_| placed(a).0.of_the_project);
        let (home, path) = match of_the_project {
            Some((_, path)) => (Home::MainProject, path),
            None => (Home::Factory, a.path.as_str()),
        };
        vec![Effect::Open(Opening::Document {
            id: a.id,
            home,
            path: path.into(),
        })]
    }

    /// `⏎` on a project's file: once its text is here, a copy of that.
    pub(super) fn open_copy(&mut self) -> Vec<Effect> {
        let (Some(file), Some(Ok(read))) = (self.lit_file(), self.file_text()) else {
            return Vec::new();
        };
        vec![Effect::Open(Opening::Copy {
            number: file.number,
            name: file.name.clone(),
            text: read.text.clone(),
        })]
    }

    /// What came of opening something: said on its page, and why it failed
    /// also when you've gone on.
    pub(super) fn opened(&mut self, opening: &Opening, answer: Result<(), String>) -> Vec<Effect> {
        let lit = opening.is_lit(self);
        match (answer, opening) {
            (Ok(()), Opening::Copy { .. }) if lit => self.say_on_page(Said::CopyOpened),
            // Your editor shows it.
            (Ok(()), _) => {}
            (Err(why), _) => {
                let why = format!("can't open {}: {why}", opening.name());
                if lit {
                    self.say_on_page(Said::NotOpened(why));
                } else {
                    self.note(&why);
                }
            }
        }
        Vec::new()
    }

    /// The next key in the list, or another row lit: what came of `⏎` has
    /// been said.
    pub(super) fn unsay_opened(&mut self) {
        let said = self.page_said();
        if matches!(said, Some(Said::CopyOpened | Said::NotOpened(_))) {
            self.unsay();
        }
    }
}

#[cfg(test)]
mod tests;
