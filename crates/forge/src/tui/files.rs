//! The Files screen (spec §10.2): what there is to read, grouped by what it
//! is (pinned; knowledge; made by runs; brought in), or by folder with `t`.
//! Arrows pick a file and show it beside the list; `space` pins it or takes
//! its pin off; `pgup`/`pgdn` read on.
//!
//! The selection is held by file, so one pinned or added elsewhere never
//! moves the keys onto another.

use crate::tui::app::{App, Effect, Request};
use forge_proto::{ArtifactInfo, ArtifactKind};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// The Files screen's state.
#[derive(Debug, Clone, Default)]
pub struct FilesTab {
    /// What forged listed, once it has.
    pub list: Option<Vec<ArtifactInfo>>,
    /// The file selected, by id.
    pub selected: Option<u64>,
    /// The selected file's text, or why forged won't show it, once it
    /// answered: by file.
    pub shown: Option<(u64, Result<String, String>)>,
    /// Grouped by folder rather than by what files are.
    pub folders: bool,
    /// Lines of the shown text read past.
    pub scroll: usize,
}

/// A call to forged for the Files screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilesCall {
    List,
    Get(u64),
    Pin { id: u64, pinned: bool },
}

/// What forged answered for the Files screen.
#[derive(Debug, Clone)]
pub enum FilesMsg {
    Listed(Vec<ArtifactInfo>),
    Shown {
        id: u64,
        text: Result<String, String>,
    },
}

/// A collection of the Files screen (spec §10.2), in the order it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collection {
    Pinned,
    Knowledge,
    MadeByRuns,
    BroughtIn,
}

impl Collection {
    pub const ALL: [Self; 4] = [
        Self::Pinned,
        Self::Knowledge,
        Self::MadeByRuns,
        Self::BroughtIn,
    ];

    /// The collection `a` is in: a pinned file is under Pinned only.
    pub fn of(a: &ArtifactInfo) -> Self {
        if a.pinned {
            return Self::Pinned;
        }
        match a.kind {
            ArtifactKind::Glossary | ArtifactKind::Decision | ArtifactKind::Brief => {
                Self::Knowledge
            }
            ArtifactKind::Report | ArtifactKind::Design | ArtifactKind::Log => Self::MadeByRuns,
            ArtifactKind::Attachment | ArtifactKind::Image => Self::BroughtIn,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Pinned => "Pinned",
            Self::Knowledge => "Knowledge",
            Self::MadeByRuns => "Made by runs",
            Self::BroughtIn => "Brought in",
        }
    }
}

/// What a kind of file is called, one and many.
pub fn kind_name(kind: ArtifactKind) -> (&'static str, &'static str) {
    match kind {
        ArtifactKind::Glossary => ("glossary", "glossary"),
        ArtifactKind::Decision => ("decision", "decisions"),
        ArtifactKind::Brief => ("spec", "specs"),
        ArtifactKind::Report => ("report", "reports"),
        ArtifactKind::Design => ("design", "designs"),
        ArtifactKind::Attachment => ("attachment", "attachments"),
        ArtifactKind::Image => ("image", "images"),
        ArtifactKind::Log => ("log", "logs"),
    }
}

/// The number `title` starts with; one without any comes after those.
fn number(title: &str) -> u64 {
    let end = title.find(|c: char| !c.is_ascii_digit());
    title[..end.unwrap_or(title.len())]
        .parse()
        .unwrap_or(u64::MAX)
}

impl FilesTab {
    pub fn files(&self) -> &[ArtifactInfo] {
        self.list.as_deref().unwrap_or_default()
    }

    /// The files in the order the screen shows them: by collection, then
    /// kind, then title, the numbered ones (`2. …`, `10. …`) by number; or,
    /// by folder, by path (files Forge keeps itself last).
    pub fn ordered(&self) -> Vec<&ArtifactInfo> {
        let mut all: Vec<&ArtifactInfo> = self.files().iter().collect();
        if self.folders {
            all.sort_by(|a, b| {
                (a.path.is_none(), &a.path, &a.title).cmp(&(b.path.is_none(), &b.path, &b.title))
            });
        } else {
            let place = |a: &ArtifactInfo| {
                let collection = Collection::ALL.iter().position(|c| *c == Collection::of(a));
                let kind = ArtifactKind::ALL.iter().position(|k| *k == a.kind);
                (collection, kind)
            };
            all.sort_by_key(|a| (place(a), number(&a.title), &a.title));
        }
        all
    }

    /// The selected file: the one picked if it's still listed, else the
    /// first shown.
    pub fn current(&self) -> Option<&ArtifactInfo> {
        let all = self.ordered();
        self.selected
            .and_then(|id| all.iter().find(|a| a.id == id).copied())
            .or_else(|| all.first().copied())
    }

    /// The selected file's text, if forged sent it for this file.
    pub fn text(&self) -> Option<&Result<String, String>> {
        let id = self.current()?.id;
        self.shown
            .as_ref()
            .filter(|(shown, _)| *shown == id)
            .map(|(_, text)| text)
    }
}

impl App {
    /// The Files screen's list, as it is now.
    pub(crate) fn load_files() -> Effect {
        Effect::Request(Request::Files(FilesCall::List))
    }

    /// forged answered for the Files screen.
    pub(crate) fn files_msg(&mut self, msg: FilesMsg) -> Vec<Effect> {
        match msg {
            FilesMsg::Listed(list) => {
                self.files.list = Some(list);
                self.show_current()
            }
            FilesMsg::Shown { id, text } => {
                self.files.shown = Some((id, text));
                Vec::new()
            }
        }
    }

    /// Load the selected file's text, unless it's shown already.
    fn show_current(&mut self) -> Vec<Effect> {
        let Some(id) = self.files.current().map(|a| a.id) else {
            return Vec::new();
        };
        self.files.selected = Some(id);
        if self
            .files
            .shown
            .as_ref()
            .is_some_and(|(shown, _)| *shown == id)
        {
            return Vec::new();
        }
        vec![Effect::Request(Request::Files(FilesCall::Get(id)))]
    }

    /// A key in the Files screen's list.
    pub(super) fn files_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let at = self.files_at();
        match key.code {
            KeyCode::Esc => self.step_out(),
            // Up from the first file is the header again.
            KeyCode::Up | KeyCode::Char('k') if at == 0 => self.step_out(),
            KeyCode::Up | KeyCode::Char('k') => return self.step_file(-1),
            KeyCode::Down | KeyCode::Char('j') => return self.step_file(1),
            KeyCode::Char(' ') => {
                if let Some(a) = self.files.current() {
                    let call = FilesCall::Pin {
                        id: a.id,
                        pinned: !a.pinned,
                    };
                    return vec![Effect::Request(Request::Files(call))];
                }
            }
            KeyCode::Char('t') => self.files.folders = !self.files.folders,
            _ => {}
        }
        Vec::new()
    }

    /// `pgup`/`pgdn` on the Files screen: read the shown file on.
    pub(super) fn read_on(&mut self, by: isize) {
        let most = crate::tui::view::file_read_most(self);
        // Read past its end in a taller terminal, it's at its end now.
        let from = self.files.scroll.min(most);
        self.files.scroll = from.saturating_add_signed(by).min(most);
    }

    fn files_at(&self) -> usize {
        let id = self.files.current().map(|a| a.id);
        self.files
            .ordered()
            .iter()
            .position(|a| Some(a.id) == id)
            .unwrap_or(0)
    }

    /// Move `by` files in the list, stopping at its ends.
    pub(super) fn step_file(&mut self, by: isize) -> Vec<Effect> {
        let files = self.files.ordered();
        let at = self.files_at().saturating_add_signed(by);
        let to = files.get(at.min(files.len().saturating_sub(1)));
        to.map(|a| a.id)
            .map_or_else(Vec::new, |id| self.pick_file(id))
    }

    /// Select file `id` and show it, if it's listed.
    pub(super) fn pick_file(&mut self, id: u64) -> Vec<Effect> {
        if !self.files.ordered().iter().any(|a| a.id == id) {
            return Vec::new();
        }
        if self.files.selected != Some(id) {
            self.files.selected = Some(id);
            self.files.scroll = 0;
        }
        self.show_current()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::{press, with_bots};

    pub(crate) fn file(id: u64, kind: ArtifactKind, title: &str, path: &str) -> ArtifactInfo {
        ArtifactInfo {
            id,
            kind,
            title: title.into(),
            path: Some(path.into()),
            pinned: false,
            by: Some("Onur".into()),
            run: (id == 2).then_some(12),
            at_ms: Some(1_765_022_400_000),
        }
    }

    pub(crate) fn knowledge() -> Vec<ArtifactInfo> {
        vec![
            file(
                1,
                ArtifactKind::Glossary,
                "Glossary",
                "knowledge/GLOSSARY.md",
            ),
            file(
                2,
                ArtifactKind::Decision,
                "Use SQLite",
                "knowledge/adr/0001-sqlite.md",
            ),
            file(
                3,
                ArtifactKind::Brief,
                "CSV export",
                "knowledge/briefs/csv.md",
            ),
        ]
    }

    fn requests(effects: &[Effect]) -> Vec<FilesCall> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Request(Request::Files(call)) => Some(call.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_files_load_with_the_screen_and_the_first_is_shown() {
        let mut app = with_bots();
        let effects = app.show(Screen::Files, Focus::Navigating);
        assert_eq!(requests(&effects), [FilesCall::List]);
        let effects = app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        assert_eq!(requests(&effects), [FilesCall::Get(1)]);
        app.update(Msg::Files(FilesMsg::Shown {
            id: 1,
            text: Ok("# Glossary".into()),
        }));
        assert_eq!(app.files.text(), Some(&Ok("# Glossary".to_string())));
        // Listed again, the file shown isn't asked for again.
        let effects = app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        assert!(requests(&effects).is_empty());
    }

    #[test]
    fn arrows_pick_a_file_and_space_pins_it() {
        let mut app = with_bots();
        app.show(Screen::Files, Focus::Navigating);
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        press(&mut app, KeyCode::Down);
        assert_eq!(app.focus, Focus::Within);
        let effects = app.key(KeyEvent::from(KeyCode::Down));
        assert_eq!(requests(&effects), [FilesCall::Get(2)]);
        let effects = app.key(KeyEvent::from(KeyCode::Char(' ')));
        assert_eq!(
            requests(&effects),
            [FilesCall::Pin {
                id: 2,
                pinned: true
            }]
        );
        // Pinned, it moves to the top, and stays selected.
        let mut listed = knowledge();
        listed[1].pinned = true;
        app.update(Msg::Files(FilesMsg::Listed(listed)));
        assert_eq!(app.files.current().map(|a| a.id), Some(2));
        let effects = app.key(KeyEvent::from(KeyCode::Char(' ')));
        assert_eq!(
            requests(&effects),
            [FilesCall::Pin {
                id: 2,
                pinned: false
            }]
        );
        press(&mut app, KeyCode::Up);
        assert_eq!(app.focus, Focus::Navigating, "up from the first");
    }

    #[test]
    fn numbered_decisions_are_in_the_order_of_their_numbers() {
        let decision = |(id, title): (u64, &&str)| file(id, ArtifactKind::Decision, title, "d.md");
        let titles = [
            "Use SQLite",
            "10. GitHub is reached by forged",
            "2. How Rust is written",
            "1. Skills",
            "10. A second tenth",
            "99999999999999999999999. Too long to be a number",
        ];
        let tab = FilesTab {
            list: Some((1..).zip(&titles).map(decision).collect()),
            ..FilesTab::default()
        };
        let ids: Vec<u64> = tab.ordered().iter().map(|a| a.id).collect();
        assert_eq!(ids, [4, 3, 5, 2, 6, 1]);
    }

    #[test]
    fn by_folder_the_order_is_the_paths() {
        let mut listed = knowledge();
        listed.push(file(
            4,
            ArtifactKind::Decision,
            "A socket",
            "knowledge/adr/0002-socket.md",
        ));
        let mut tab = FilesTab {
            list: Some(listed),
            ..FilesTab::default()
        };
        let ids = |tab: &FilesTab| -> Vec<u64> { tab.ordered().iter().map(|a| a.id).collect() };
        assert_eq!(
            ids(&tab),
            [1, 4, 2, 3],
            "glossary, decisions by title, specs"
        );
        tab.folders = true;
        assert_eq!(ids(&tab), [1, 2, 4, 3]);
    }
}
