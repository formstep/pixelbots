//! `/install <url> [folder] [--at ref]` (spec §13.2, ADR 21): a template's
//! form, inline in the chat where an ask's card goes.
//!
//! forged fetches the template and the form shows what installing it would
//! write: its bots with their permissions, channels, skills, automations,
//! MCP needs and files by path; `v` shows every file's full text, each line
//! after a gutter no line of Forge's has. `⏎` installs exactly what it
//! showed, at its commit, and only once you've read the form to its end;
//! `esc` drops it. Like an ask's card, it isn't drawn over a draft and
//! takes no keys until it has been on screen long enough to be seen.

use crate::tui::app::{App, CARD_SETTLE, Effect, Request};
use forge::templates::{Tone, installed, source};
use forge::text::one_line;
use forge_proto::{TemplateInstalled, TemplatePreview};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// What `/install` asked for, as you typed it, and which `/install` it
/// was: a reply to another, even one typed the same, is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub url: String,
    pub folder: String,
    pub at: Option<String>,
    /// Which `/install` this is, counting from the TUI's start.
    pub nth: u64,
}

/// How many `/install`s were typed.
static TYPED: AtomicU64 = AtomicU64::new(0);

/// The form's state.
#[derive(Debug, Clone)]
pub struct InstallForm {
    pub asked: Asked,
    pub stage: Stage,
    /// Rows scrolled past, from the form's top.
    pub top: usize,
    /// Whether every file's text is shown (`v`), not only its path.
    pub files: bool,
    /// When the form, as it is now, was first drawn: it takes keys
    /// [`CARD_SETTLE`] after.
    pub drawn: Option<Instant>,
    /// Its rows as last laid out, which the view keeps.
    pub laid: Laid,
}

/// A row of the form, laid out but not yet styled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormRow {
    pub indent: u16,
    pub tone: Tone,
    /// Whether it's a row of a file's line, after the gutter.
    pub gutter: bool,
    pub text: String,
}

/// What a form's rows were laid out for: its stage, whether files are
/// shown in full, and the width.
type LaidFor = (u8, bool, u16);

/// The form's rows as last laid out, kept since a template's files hold up
/// to 16 MB. Not part of what the form is: two forms that differ only in it
/// are the same form.
#[derive(Clone, Default)]
pub struct Laid(RefCell<Option<(LaidFor, Rc<[FormRow]>)>>);

impl Laid {
    pub fn get(&self, form: &InstallForm, files: bool, width: u16) -> Option<Rc<[FormRow]>> {
        let key = (form.stage.tag(), files, width);
        match &*self.0.borrow() {
            Some((at, rows)) if *at == key => Some(Rc::clone(rows)),
            _ => None,
        }
    }

    pub fn keep(&self, form: &InstallForm, files: bool, width: u16, rows: Rc<[FormRow]>) {
        *self.0.borrow_mut() = Some(((form.stage.tag(), files, width), rows));
    }
}

impl std::fmt::Debug for Laid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Laid")
    }
}

#[derive(Debug, Clone)]
pub enum Stage {
    Fetching,
    Shown(Box<TemplatePreview>),
    /// `⏎` was pressed: forged is writing it.
    Installing(Box<TemplatePreview>),
}

impl Stage {
    fn tag(&self) -> u8 {
        match self {
            Self::Fetching => 0,
            Self::Shown(_) => 1,
            Self::Installing(_) => 2,
        }
    }
}

/// A call to forged for the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateCall {
    Preview(Asked),
    /// Install what the preview showed: its repository, folder, commit
    /// and digest, as forged gave them.
    Install {
        url: String,
        folder: String,
        commit: String,
        digest: String,
    },
}

/// What forged said.
#[derive(Debug, Clone)]
pub enum TemplateMsg {
    Previewed(Asked, Box<TemplatePreview>),
    Installed(TemplateInstalled),
    Failed(TemplateCall, String),
}

impl InstallForm {
    /// The preview shown, once there is one.
    pub fn preview(&self) -> Option<&TemplatePreview> {
        match &self.stage {
            Stage::Shown(p) | Stage::Installing(p) => Some(p),
            Stage::Fetching => None,
        }
    }
}

/// The words `/install` takes: a repository, maybe a folder in it, and
/// maybe `--at` and a branch, tag or commit.
pub fn asked(args: &[&str]) -> Option<Asked> {
    let mut words = Vec::new();
    let mut at = None;
    let mut args = args.iter();
    while let Some(word) = args.next() {
        if *word == "--at" {
            at = Some((*args.next()?).to_string());
        } else {
            words.push(*word);
        }
    }
    let (url, folder) = match words.as_slice() {
        [url] => (*url, ""),
        [url, folder] => (*url, *folder),
        _ => return None,
    };
    Some(Asked {
        url: url.to_string(),
        folder: folder.to_string(),
        at,
        nth: TYPED.fetch_add(1, Ordering::Relaxed),
    })
}

impl App {
    /// `/install`: ask forged for the template's preview; the form shows
    /// that it's fetching until it comes.
    pub(crate) fn install(&mut self, asked: Asked) -> Vec<Effect> {
        if let Some(Stage::Installing(p)) = self.install.as_ref().map(|f| &f.stage) {
            let name = one_line(&p.name);
            self.note(&format!(
                "template {name} is being installed; /install again once it is"
            ));
            return Vec::new();
        }
        let call = TemplateCall::Preview(asked.clone());
        self.install = Some(InstallForm {
            asked,
            stage: Stage::Fetching,
            top: 0,
            files: false,
            drawn: None,
            laid: Laid::default(),
        });
        vec![Effect::Request(Request::Template(call))]
    }

    /// The form, if it's on screen: in the chat, and not over a draft.
    pub fn install_form(&self) -> Option<&InstallForm> {
        self.install.as_ref().filter(|_| self.card_room())
    }

    /// Whether the form takes keys: shown, and on screen for
    /// [`CARD_SETTLE`].
    pub fn install_settled(&self) -> bool {
        self.install_form().is_some_and(|f| {
            matches!(f.stage, Stage::Shown(_))
                && f.drawn.is_some_and(|at| at.elapsed() >= CARD_SETTLE)
        })
    }

    /// Whether `⏎` installs now: nothing refused, and the form read to its
    /// end in a window of at least two rows.
    pub fn installable(&self) -> bool {
        let Some(p) = self.install_form().and_then(InstallForm::preview) else {
            return false;
        };
        let (rows, room) = crate::tui::view::install_window(self);
        let top = self.install.as_ref().map_or(0, |f| f.top);
        p.refused.is_empty() && room >= 2 && top + room >= rows
    }

    pub(crate) fn template_msg(&mut self, msg: TemplateMsg) -> Vec<Effect> {
        match msg {
            TemplateMsg::Previewed(asked, preview) => {
                if let Some(form) = self.install.as_mut().filter(|f| f.asked == asked)
                    && matches!(form.stage, Stage::Fetching)
                {
                    form.stage = Stage::Shown(preview);
                    form.drawn = None;
                }
                Vec::new()
            }
            TemplateMsg::Installed(done) => {
                if matches!(
                    self.install.as_ref().map(|f| &f.stage),
                    Some(Stage::Installing(_))
                ) {
                    self.install = None;
                }
                self.note(&installed(&done));
                vec![
                    Effect::Request(Request::LoadBots),
                    Effect::Request(Request::LoadChannels),
                ]
            }
            TemplateMsg::Failed(call, why) => {
                let stage = self.install.as_ref().map(|f| &f.stage);
                let ours = match (&call, stage) {
                    (TemplateCall::Preview(asked), Some(Stage::Fetching)) => {
                        self.install.as_ref().is_some_and(|f| &f.asked == asked)
                    }
                    (TemplateCall::Install { .. }, Some(Stage::Installing(_))) => true,
                    _ => false,
                };
                if ours {
                    self.install = None;
                }
                // What an install you sent came to is said, whatever form
                // is open; a preview no form waits for isn't.
                if ours || matches!(call, TemplateCall::Install { .. }) {
                    self.note(&why);
                }
                Vec::new()
            }
        }
    }

    /// `esc`: drop the form; nothing is installed.
    pub(super) fn drop_install(&mut self) -> Vec<Effect> {
        if let Some(form) = self.install.take() {
            if matches!(form.stage, Stage::Installing(_)) {
                // Already sent: what forged says is what happened.
                self.install = Some(form);
                return Vec::new();
            }
            self.note("Nothing was installed.");
        }
        Vec::new()
    }

    /// Move the form `by` rows, never past its end.
    pub(super) fn scroll_install(&mut self, by: isize) {
        let (rows, room) = crate::tui::view::install_window(self);
        if let Some(form) = self.install.as_mut() {
            let last = rows.saturating_sub(room);
            form.top = form.top.saturating_add_signed(by).min(last);
        }
    }

    /// A page of the form up (`-1`) or down (`1`): a row fewer than it
    /// shows, so each row is seen on the way.
    pub(super) fn page_install(&mut self, way: isize) {
        let (_, room) = crate::tui::view::install_window(self);
        let rows = isize::try_from(room.saturating_sub(2).max(1)).unwrap_or(1);
        self.scroll_install(way * rows);
    }

    /// A key for the form once it has settled.
    pub(super) fn install_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up => self.scroll_install(-1),
            KeyCode::Down => self.scroll_install(1),
            KeyCode::Char('v') => {
                if let Some(form) = self.install.as_mut() {
                    form.files = !form.files;
                    form.top = 0;
                }
            }
            KeyCode::Enter if self.installable() => return self.install_now(),
            _ => {}
        }
        Vec::new()
    }

    fn install_now(&mut self) -> Vec<Effect> {
        let Some(form) = self.install.as_mut() else {
            return Vec::new();
        };
        let Stage::Shown(p) = std::mem::replace(&mut form.stage, Stage::Fetching) else {
            return Vec::new();
        };
        let call = TemplateCall::Install {
            url: p.url.clone(),
            folder: p.folder.clone(),
            commit: p.commit.clone(),
            digest: p.digest.clone(),
        };
        form.stage = Stage::Installing(p);
        vec![Effect::Request(Request::Template(call))]
    }
}

/// The repository as forged takes it, from where the TUI was started.
pub fn whole(url: &str) -> String {
    let here = std::env::current_dir().unwrap_or_default();
    source(url, &here)
}

#[cfg(test)]
pub(crate) mod tests;
