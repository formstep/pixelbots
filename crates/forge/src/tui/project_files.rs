//! The files a project's bots write (spec §17.2, ADR 55): their list, which
//! one is lit and its text. The keys are `keys::project_files`', and
//! `view::project::files` draws it.
//!
//! A project's list is asked for when you turn to the project and whenever
//! one of its files changes; the main one's in the lead's chat and a bot's
//! too, whose runs write for it and name what they wrote. The lit file is held by its number, and its text
//! stays until its newest version is here, so nothing you read goes blank.

use super::app::{App, Connection, Effect, Focus, Request, Screen};
use super::page_prompt::{About, Said};
use super::places::{Place, View};
use super::view::{self, Reading};
use forge_proto::{EventRecord, FileChanged, FileDetail, FileInfo, LEAD_CHAT};
use serde::Deserialize;
use std::collections::HashMap;

/// How long a text loads before that's said.
const SAYS_LOADING_MS: i64 = 200;

/// A call to forged for a project's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectFilesCall {
    /// The list of this project.
    List(String),
    /// The newest version of file `number`, which forged finds by its name.
    Read {
        project: String,
        number: u64,
        name: String,
    },
}

/// What forged answered, or why it couldn't.
#[derive(Debug, Clone)]
pub enum ProjectFilesMsg {
    Listed {
        project: String,
        answer: Result<Vec<FileInfo>, String>,
    },
    Read {
        number: u64,
        answer: Result<Box<FileDetail>, String>,
    },
}

/// The projects' files, as far as they're loaded.
#[derive(Debug, Default)]
pub struct ProjectFiles {
    /// By the project's name.
    of: HashMap<String, Known>,
    /// The text that came last, or why it can't be read, and of which file.
    text: Option<(u64, Result<Box<FileDetail>, String>)>,
    /// The file whose text is on its way, and since when.
    asked: Option<(u64, i64)>,
    /// The first row in view of the lit file's text.
    pub from: usize,
    /// The file your draft was about is removed, and you lit none since.
    adrift: bool,
    /// You turned to another chat since a list was asked for: what's known of
    /// the files it names may be old.
    old: bool,
}

/// What's known of one project's files.
#[derive(Debug, Default)]
struct Known {
    /// The last written first. They stay when they can't be listed again.
    files: Vec<FileInfo>,
    /// The number of the lit one; none until you've opened their page, which
    /// then starts at the first.
    lit: Option<u64>,
    /// Why they couldn't be listed the last time.
    failed: Option<String>,
}

impl Known {
    fn lit_at(&self) -> Option<usize> {
        let is_lit = |file: &FileInfo| Some(file.number) == self.lit;
        self.files.iter().position(is_lit)
    }
}

impl App {
    fn known_files(&self) -> Option<&Known> {
        self.project_files.of.get(&self.current)
    }

    /// The open project's files, the last written first.
    pub fn files_of_project(&self) -> &[FileInfo] {
        self.known_files().map_or(&[], |known| &known.files)
    }

    /// Why the open project's files can't be shown, where none are known.
    pub fn files_unread(&self) -> Option<&str> {
        let known = self.known_files()?;
        known.failed.as_deref().filter(|_| known.files.is_empty())
    }

    /// Whether `project` has files to show, or some that can't be listed.
    pub(super) fn has_files(&self, project: &str) -> bool {
        let known = self.project_files.of.get(project);
        known.is_some_and(|known| !known.files.is_empty() || known.failed.is_some())
    }

    /// The file whose text is shown.
    pub fn lit_file(&self) -> Option<&FileInfo> {
        let known = self.known_files()?;
        known.files.get(known.lit_at().unwrap_or(0))
    }

    /// The lit file's text, or why it can't be read, once forged said.
    pub fn file_text(&self) -> Option<&Result<Box<FileDetail>, String>> {
        let lit = self.lit_file()?.number;
        let (number, text) = self.project_files.text.as_ref()?;
        (*number == lit).then_some(text)
    }

    /// Since when the lit file's text loads, while there's none to show.
    fn loads_since(&self) -> Option<i64> {
        let lit = self.lit_file()?.number;
        let (number, since) = self.project_files.asked?;
        (number == lit && self.file_text().is_none()).then_some(since)
    }

    /// Whether the lit file's text takes so long that it's said.
    pub fn says_file_loads(&self) -> bool {
        self.loads_since()
            .is_some_and(|since| self.now_ms - since >= SAYS_LOADING_MS)
    }

    /// Whether that's still to be said, for which the screen is drawn again.
    pub(super) fn will_say_file_loads(&self) -> bool {
        self.screen == Screen::ProjectFiles
            && self.loads_since().is_some()
            && !self.says_file_loads()
    }

    /// The draft in the prompt was begun about a file that's gone.
    pub(super) fn is_adrift(&self) -> bool {
        self.project_files.adrift && !self.composer.is_empty()
    }

    /// The keys come to the prompt: a new draft is about what's lit.
    pub(super) fn settle_adrift(&mut self) {
        self.project_files.adrift = self.is_adrift();
    }

    /// The project whose files the runs of the open chat write: its own, and
    /// in the factory's chat the main one, once that's known.
    pub(super) fn written_for(&self) -> Option<&str> {
        if self.current == LEAD_CHAT {
            return self.projects.main().map(|project| project.name.as_str());
        }
        Some(&self.current)
    }

    fn files_written_here(&self) -> Option<&Known> {
        self.project_files.of.get(self.written_for()?)
    }

    /// Ask for the files of the project the open chat's runs write for.
    pub(super) fn load_files_written_here(&self) -> Option<Effect> {
        let call = ProjectFilesCall::List(self.written_for()?.into());
        Some(Effect::Request(Request::ProjectFiles(call)))
    }

    /// You turned to another chat: what's known of the files it names may be
    /// old by now.
    pub(super) fn files_may_be_old(&mut self) {
        self.project_files.old = true;
    }

    /// Ask for those files if what's known of them may be old, or if they
    /// aren't known.
    pub(super) fn load_old_files(&mut self) -> Option<Effect> {
        let old = std::mem::take(&mut self.project_files.old);
        if old || !self.files_are_listed() {
            self.load_files_written_here()
        } else {
            None
        }
    }

    /// Whether those files were listed, the last time they were asked for
    /// too.
    fn files_are_listed(&self) -> bool {
        self.files_written_here()
            .is_some_and(|known| known.failed.is_none())
    }

    /// The file a run of the open chat `named`, by its number or its name as
    /// forged takes them, if it's there.
    pub fn file_named(&self, named: &str) -> Option<&FileInfo> {
        let files = &self.files_written_here()?.files;
        match named.parse::<u64>() {
            Ok(number) => files.iter().find(|file| file.number == number),
            Err(_) => files.iter().find(|file| file.name == named),
        }
    }

    /// Show file `number` in its project's files, from wherever it's named.
    pub(super) fn open_file(&mut self, number: u64) -> Vec<Effect> {
        let holds = |known: &Known| known.files.iter().any(|file| file.number == number);
        let mut all = self.project_files.of.iter();
        let Some(project) = all.find_map(|(of, known)| holds(known).then(|| of.clone())) else {
            return Vec::new();
        };
        if let Some(known) = self.project_files.of.get_mut(&project) {
            known.lit = Some(number);
        }
        self.read_files_anew();
        self.go_to_view(&Place::Project(project), Some(View::Files), Focus::Within)
    }

    /// You come to a project's files: the lit one is read from its top.
    pub(super) fn read_files_anew(&mut self) {
        self.project_files.from = 0;
        self.project_files.adrift = false;
    }

    /// What their page shows; after a failure, the list again.
    pub(super) fn load_files_page(&mut self) -> Vec<Effect> {
        let again = (!self.files_are_listed()).then(|| self.load_files_written_here());
        let mut effects = Vec::from_iter(again.flatten());
        effects.extend(self.load_file_text());
        effects
    }

    /// A file of a project was written or removed.
    pub(super) fn file_changed(&self, e: &EventRecord) -> Vec<Effect> {
        let changed = FileChanged::deserialize(&e.data).ok();
        // Another project's are asked for when you turn to it.
        let here = changed.filter(|changed| Some(changed.project.as_str()) == self.written_for());
        let load = here.and_then(|_| self.load_files_written_here());
        load.into_iter().collect()
    }

    pub(super) fn project_files_msg(&mut self, msg: ProjectFilesMsg) -> Vec<Effect> {
        match msg {
            ProjectFilesMsg::Listed { project, answer } => match answer {
                Ok(files) => return self.files_listed(&project, files),
                // The footer says that Forge is off, and once it's back they
                // are asked for again.
                Err(why) if matches!(self.connection, Connection::Connected { .. }) => {
                    self.project_files.of.entry(project).or_default().failed = Some(why);
                }
                Err(_) => {}
            },
            ProjectFilesMsg::Read { number, answer } => self.file_read(number, answer),
        }
        Vec::new()
    }

    /// The files of `project`, as they are now. If the lit one is gone, the
    /// one in its place is lit.
    fn files_listed(&mut self, project: &str, files: Vec<FileInfo>) -> Vec<Effect> {
        let known = self.project_files.of.entry(project.into()).or_default();
        let was_at = known.lit_at();
        known.files = files;
        known.failed = None;
        let gone = was_at.filter(|_| known.lit_at().is_none());
        if let Some(at) = gone {
            let last = known.files.len().saturating_sub(1);
            known.lit = known.files.get(at.min(last)).map(|file| file.number);
        }
        let none_left = known.files.is_empty();
        if self.screen != Screen::ProjectFiles || self.current != project {
            return Vec::new();
        }
        if none_left {
            self.turn_to(Screen::Project, self.focus());
        }
        if gone.is_some() {
            self.lit_file_removed();
        }
        self.load_file_text()
    }

    /// The file you read is removed. What you began to write was about it,
    /// and never becomes one about the next.
    fn lit_file_removed(&mut self) {
        self.project_files.from = 0;
        self.project_files.adrift = true;
        self.turn_draft_to(About::Project(None));
        self.say_on_page(Said::FileRemoved);
    }

    /// Ask for the lit file's text, unless its newest version is here.
    fn load_file_text(&mut self) -> Vec<Effect> {
        if self.screen != Screen::ProjectFiles {
            return Vec::new();
        }
        let Some(lit) = self.lit_file() else {
            return Vec::new();
        };
        let newest = lit.newest.version;
        let is_newest = |text: &FileDetail| text.shown.version >= newest;
        if matches!(self.file_text(), Some(Ok(text)) if is_newest(text)) {
            return Vec::new();
        }
        let number = lit.number;
        let call = ProjectFilesCall::Read {
            project: self.current.clone(),
            number,
            name: lit.name.clone(),
        };
        let since = self.loads_since().unwrap_or(self.now_ms);
        self.project_files.asked = Some((number, since));
        // From now on it's the lit one, also with another written after it.
        if let Some(known) = self.project_files.of.get_mut(&self.current) {
            known.lit = Some(number);
        }
        vec![Effect::Request(Request::ProjectFiles(call))]
    }

    /// File `number` as forged read it, or why it couldn't. What's shown of
    /// it already goes only for a newer version.
    fn file_read(&mut self, number: u64, answer: Result<Box<FileDetail>, String>) {
        if self.lit_file().map(|lit| lit.number) != Some(number) {
            return;
        }
        let stays = match (self.file_text(), &answer) {
            (Some(Ok(_)), Err(_)) => true,
            (Some(Ok(is)), Ok(new)) => new.shown.version < is.shown.version,
            // Another file has the name by now, and the new list is coming.
            (_, Ok(new)) => new.file.number != number,
            _ => false,
        };
        if !stays {
            self.project_files.text = Some((number, answer));
            self.project_files.asked = None;
        }
    }

    /// Light file `number` and read it, if it's listed. What you're writing
    /// is about that one from now on.
    pub(super) fn light_file(&mut self, number: u64) -> Vec<Effect> {
        let Some(known) = self.project_files.of.get_mut(&self.current) else {
            return Vec::new();
        };
        if !known.files.iter().any(|file| file.number == number) {
            return Vec::new();
        }
        let another = known.lit.replace(number) != Some(number);
        if another {
            self.project_files.from = 0;
            self.unsay_opened();
        }
        let was_adrift = std::mem::take(&mut self.project_files.adrift);
        if another || was_adrift {
            self.turn_draft_to(About::ProjectFile(number));
            if matches!(self.page_said(), Some(Said::FileRemoved)) {
                self.unsay();
            }
        }
        self.load_file_text()
    }

    /// Light the file `by` rows on, stopping at the list's ends. Where there's
    /// none further on you've lit nothing, so a draft stays about what it was.
    pub(super) fn step_project_file(&mut self, by: isize) -> Vec<Effect> {
        let files = self.files_of_project();
        let at = self.known_files().and_then(Known::lit_at).unwrap_or(0);
        let to = at.saturating_add_signed(by);
        let to = to.min(files.len().saturating_sub(1));
        match files.get(to).map(|file| file.number) {
            Some(number) if to != at => self.light_file(number),
            _ => self.load_file_text(),
        }
    }

    /// Read the lit file on, to the row `to` names.
    pub(super) fn read_file_on(&mut self, to: impl Fn(Reading) -> usize) {
        self.project_files.from = to(view::project_file_reading(self));
    }
}

#[cfg(test)]
pub(crate) mod tests;
