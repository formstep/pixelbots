//! Opening what's lit in your Mac's text editor (spec §17.3): which one, and
//! what the page says came of it. `calls::opening` does it, off the key path,
//! `mac` is what it takes of the disk and of `open`, and `copies` has the
//! copies.

pub mod copies;
pub mod mac;

use super::app::{App, Effect, Screen};
use super::knowledge::placed;
use super::page_prompt::Said;

/// Something to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub lit: Lit,
    pub from: Source,
}

/// What was lit as you pressed `⏎`, for what comes of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lit {
    pub row: Row,
    /// The file's name.
    pub name: String,
}

/// The row of a page that a file is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// Knowledge's, by the document's id.
    Document(u64),
    /// One of a project's files, by its number.
    File(u64),
}

/// Where what's opened comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A document of Knowledge: itself, or a copy if it isn't plain Markdown.
    Document {
        home: Home,
        /// Relative to that folder.
        path: String,
        /// What its page shows of it, once that's there: the copy's.
        text: Option<String>,
    },
    /// The text a project's file has on its page, which a copy gets.
    File { text: String },
}

/// The folder a document is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    Factory,
    MainProject,
}

/// What your editor was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    Itself,
    Copy(Copied),
}

/// Why it's a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    /// A project's file has no path, and a bot changes it.
    ProjectFile,
    /// A document your editor could draw as a web page.
    NotMarkdown,
}

impl Row {
    /// Whether it's the lit one of the page you're on.
    fn is_lit(self, app: &App) -> bool {
        match self {
            Self::Document(id) => {
                let lit = app.knowledge.current().map(|a| a.id);
                app.screen == Screen::Knowledge && lit == Some(id)
            }
            Self::File(number) => {
                let lit = app.lit_file().map(|file| file.number);
                app.screen == Screen::ProjectFiles && lit == Some(number)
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
        let (folder, name) = placed(a);
        // One of the main project's is listed under its folder's name.
        let of_the_project = a.path.split_once('/').filter(|_| folder.of_the_project);
        let (home, path) = match of_the_project {
            Some((_, path)) => (Home::MainProject, path),
            None => (Home::Factory, a.path.as_str()),
        };
        let text = self.knowledge.text().and_then(|text| text.as_ref().ok());
        vec![Effect::Open(Opening {
            lit: Lit {
                row: Row::Document(a.id),
                name: name.into(),
            },
            from: Source::Document {
                home,
                path: path.into(),
                text: text.cloned(),
            },
        })]
    }

    /// `⏎` on a project's file: once its text is here, a copy of that.
    pub(super) fn open_copy(&mut self) -> Vec<Effect> {
        let (Some(file), Some(Ok(read))) = (self.lit_file(), self.file_text()) else {
            return Vec::new();
        };
        vec![Effect::Open(Opening {
            lit: Lit {
                row: Row::File(file.number),
                name: file.name.clone(),
            },
            from: Source::File {
                text: read.text.clone(),
            },
        })]
    }

    /// What came of opening something: said on its page, where the lit row
    /// says which one it is, and why it failed also when you've gone on.
    pub(super) fn opened(&mut self, lit: &Lit, answer: Result<Opened, String>) -> Vec<Effect> {
        let came = match answer {
            // Your editor shows it.
            Ok(Opened::Itself) => return Vec::new(),
            Ok(Opened::Copy(why)) => Ok(why),
            Err(why) => Err(why),
        };
        if lit.row.is_lit(self) {
            self.say_on_page(Said::Opened(lit.row, came));
        } else if let Err(why) = came {
            self.note(&format!("can't open {}: {why}", lit.name));
        }
        Vec::new()
    }

    /// The next key: what came of `⏎` has been said.
    pub(super) fn unsay_opened(&mut self) {
        if matches!(self.page_said(), Some(Said::Opened(..))) {
            self.unsay();
        }
    }

    /// Nor is it said under another row.
    pub(super) fn settle_opened(&mut self) {
        if matches!(self.page_said(), Some(Said::Opened(row, _)) if !row.is_lit(self)) {
            self.unsay();
        }
    }
}

#[cfg(test)]
mod tests;
