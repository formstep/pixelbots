//! The Knowledge screen (spec §10.2, ADR 55): the documents all projects
//! share, grouped by what they are (pinned; documents; decisions; specs), or
//! by folder with `t`. Arrows pick one and show it beside the list; `⏎` opens
//! it in your text editor (`opening`); `space` pins it or takes its pin off;
//! `pgup`/`pgdn` read on.
//!
//! The selection is held by document, so one pinned or added elsewhere never
//! moves the keys onto another.

use crate::tui::app::{App, Effect, Request};
use crate::tui::view::Reading;
use forge_proto::{ArtifactInfo, ArtifactKind};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// The Knowledge screen's state.
#[derive(Debug, Clone, Default)]
pub struct KnowledgeTab {
    /// What forged listed, once it has.
    pub list: Option<Vec<ArtifactInfo>>,
    /// The document selected, by id.
    pub selected: Option<u64>,
    /// The selected document's text, or why forged can't read it, once it
    /// answered: by document.
    pub shown: Option<(u64, Result<String, String>)>,
    /// Grouped by folder rather than by what the documents are.
    pub folders: bool,
    /// The row of the shown text you've read on to.
    pub scroll: usize,
}

/// A call to forged for the Knowledge screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnowledgeCall {
    List,
    Get(u64),
    Pin { id: u64, pinned: bool },
}

/// What forged answered for the Knowledge screen.
#[derive(Debug, Clone)]
pub enum KnowledgeMsg {
    Listed(Vec<ArtifactInfo>),
    Shown {
        id: u64,
        text: Result<String, String>,
    },
}

/// A group of the Knowledge screen (spec §10.2), in the order it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Pinned,
    Documents,
    Decisions,
    Specs,
}

impl Group {
    pub const ALL: [Self; 4] = [Self::Pinned, Self::Documents, Self::Decisions, Self::Specs];

    /// The group `a` is in: a pinned document is under Pinned only.
    pub fn of(a: &ArtifactInfo) -> Self {
        if a.pinned {
            return Self::Pinned;
        }
        match a.kind {
            ArtifactKind::Glossary | ArtifactKind::Product | ArtifactKind::Design => {
                Self::Documents
            }
            ArtifactKind::Decision => Self::Decisions,
            ArtifactKind::Brief => Self::Specs,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Pinned => "Pinned",
            Self::Documents => "Documents",
            Self::Decisions => "Decisions",
            Self::Specs => "Specs",
        }
    }
}

/// What a document of a kind is called; the glossary's title says it.
pub fn kind_name(kind: ArtifactKind) -> Option<&'static str> {
    match kind {
        ArtifactKind::Glossary => None,
        ArtifactKind::Decision => Some("decision"),
        ArtifactKind::Brief => Some("spec"),
        ArtifactKind::Product | ArtifactKind::Design => Some("document"),
    }
}

/// The folder a document is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Folder<'a> {
    /// Whether it's the main project's, which comes after the factory's and
    /// may be called like one of them.
    pub of_the_project: bool,
    pub path: &'a str,
}

/// The folder `a` is in and its name there.
pub fn placed(a: &ArtifactInfo) -> (Folder<'_>, &str) {
    let (path, name) = a.path.rsplit_once('/').unwrap_or(("", &a.path));
    let folder = Folder {
        of_the_project: matches!(a.kind, ArtifactKind::Product | ArtifactKind::Design),
        path,
    };
    (folder, name)
}

/// The number `title` starts with; one without any comes after those.
fn number(title: &str) -> u64 {
    let end = title.find(|c: char| !c.is_ascii_digit());
    title[..end.unwrap_or(title.len())]
        .parse()
        .unwrap_or(u64::MAX)
}

impl KnowledgeTab {
    pub fn documents(&self) -> &[ArtifactInfo] {
        self.list.as_deref().unwrap_or_default()
    }

    /// The documents in the order the screen shows them: by group, then
    /// kind, then title, the numbered ones (`2. …`, `10. …`) by number; or
    /// by folder and the name there.
    pub fn ordered(&self) -> Vec<&ArtifactInfo> {
        let mut all: Vec<&ArtifactInfo> = self.documents().iter().collect();
        if self.folders {
            all.sort_by_key(|a| placed(a));
        } else {
            let kind = |a: &ArtifactInfo| ArtifactKind::ALL.iter().position(|k| *k == a.kind);
            all.sort_by_key(|a| (Group::of(a), kind(a), number(&a.title), &a.title));
        }
        all
    }

    /// The selected document: the one picked if it's still listed, else the
    /// first shown.
    pub fn current(&self) -> Option<&ArtifactInfo> {
        let all = self.ordered();
        self.selected
            .and_then(|id| all.iter().find(|a| a.id == id).copied())
            .or_else(|| all.first().copied())
    }

    /// The selected document's text, if forged sent it for this one.
    pub fn text(&self) -> Option<&Result<String, String>> {
        let id = self.current()?.id;
        self.shown
            .as_ref()
            .filter(|(shown, _)| *shown == id)
            .map(|(_, text)| text)
    }
}

impl App {
    /// The Knowledge screen's list, as it is now.
    pub(crate) fn load_knowledge() -> Effect {
        Effect::Request(Request::Knowledge(KnowledgeCall::List))
    }

    /// forged answered for the Knowledge screen.
    pub(crate) fn knowledge_msg(&mut self, msg: KnowledgeMsg) -> Vec<Effect> {
        match msg {
            KnowledgeMsg::Listed(list) => {
                self.knowledge.list = Some(list);
                self.show_current()
            }
            KnowledgeMsg::Shown { id, text } => {
                self.knowledge.shown = Some((id, text));
                Vec::new()
            }
        }
    }

    /// Load the selected document's text, unless it's shown already.
    fn show_current(&mut self) -> Vec<Effect> {
        let Some(id) = self.knowledge.current().map(|a| a.id) else {
            return Vec::new();
        };
        self.knowledge.selected = Some(id);
        if self
            .knowledge
            .shown
            .as_ref()
            .is_some_and(|(shown, _)| *shown == id)
        {
            return Vec::new();
        }
        vec![Effect::Request(Request::Knowledge(KnowledgeCall::Get(id)))]
    }

    /// A key in the Knowledge screen's list.
    pub(super) fn knowledge_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Enter => return self.open_document(),
            KeyCode::Up | KeyCode::Char('k') => return self.step_document(-1),
            KeyCode::Down | KeyCode::Char('j') => return self.step_document(1),
            KeyCode::Home => return self.step_document(isize::MIN),
            KeyCode::End => return self.step_document(isize::MAX),
            KeyCode::Char(' ') => {
                if let Some(a) = self.knowledge.current() {
                    let call = KnowledgeCall::Pin {
                        id: a.id,
                        pinned: !a.pinned,
                    };
                    return vec![Effect::Request(Request::Knowledge(call))];
                }
            }
            KeyCode::Char('t') => self.knowledge.folders = !self.knowledge.folders,
            KeyCode::Esc => self.go_out(),
            _ => {}
        }
        Vec::new()
    }

    /// Read the shown document on, to the row `to` says.
    pub(super) fn read_on(&mut self, to: impl FnOnce(Reading) -> usize) {
        self.knowledge.scroll = to(crate::tui::view::document_reading(self));
    }

    fn document_at(&self) -> usize {
        let id = self.knowledge.current().map(|a| a.id);
        self.knowledge
            .ordered()
            .iter()
            .position(|a| Some(a.id) == id)
            .unwrap_or(0)
    }

    /// Move `by` documents in the list, stopping at its ends.
    pub(super) fn step_document(&mut self, by: isize) -> Vec<Effect> {
        let all = self.knowledge.ordered();
        let at = self.document_at().saturating_add_signed(by);
        let to = all.get(at.min(all.len().saturating_sub(1)));
        to.map(|a| a.id)
            .map_or_else(Vec::new, |id| self.pick_document(id))
    }

    /// Select document `id` and show it, if it's listed.
    pub(super) fn pick_document(&mut self, id: u64) -> Vec<Effect> {
        if !self.knowledge.documents().iter().any(|a| a.id == id) {
            return Vec::new();
        }
        if self.knowledge.selected != Some(id) {
            self.knowledge.selected = Some(id);
            self.knowledge.scroll = 0;
        }
        self.show_current()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::{press, with_bots};

    pub(crate) fn document(id: u64, kind: ArtifactKind, title: &str, path: &str) -> ArtifactInfo {
        ArtifactInfo {
            id,
            kind,
            title: title.into(),
            path: path.into(),
            pinned: false,
            project: None,
            by: Some("Onur".into()),
            run: (id == 2).then_some(12),
            at_ms: Some(1_765_022_400_000),
        }
    }

    pub(crate) fn knowledge() -> Vec<ArtifactInfo> {
        vec![
            document(
                1,
                ArtifactKind::Glossary,
                "Glossary",
                "knowledge/GLOSSARY.md",
            ),
            document(
                2,
                ArtifactKind::Decision,
                "Use SQLite",
                "knowledge/adr/0001-sqlite.md",
            ),
            document(
                3,
                ArtifactKind::Brief,
                "CSV export",
                "knowledge/briefs/csv.md",
            ),
        ]
    }

    /// The two documents of the main project, whose folder is `folder`.
    pub(crate) fn of_the_project(folder: &str) -> [ArtifactInfo; 2] {
        [
            (4, ArtifactKind::Product, "Product", "PRODUCT.md"),
            (5, ArtifactKind::Design, "Design", "DESIGN.md"),
        ]
        .map(|(id, kind, title, name)| document(id, kind, title, &format!("{folder}/{name}")))
    }

    fn requests(effects: &[Effect]) -> Vec<KnowledgeCall> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Request(Request::Knowledge(call)) => Some(call.clone()),
                _ => None,
            })
            .collect()
    }

    fn ids(tab: &KnowledgeTab) -> Vec<u64> {
        tab.ordered().iter().map(|a| a.id).collect()
    }

    #[test]
    fn the_documents_load_with_the_screen_and_the_first_is_shown() {
        let mut app = with_bots();
        let effects = app.show(Screen::Knowledge, Focus::Navigating);
        assert_eq!(requests(&effects), [KnowledgeCall::List]);
        let effects = app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        assert_eq!(requests(&effects), [KnowledgeCall::Get(1)]);
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Ok("# Glossary".into()),
        }));
        assert_eq!(app.knowledge.text(), Some(&Ok("# Glossary".to_string())));
        // Listed again, the document shown isn't asked for again.
        let effects = app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        assert!(requests(&effects).is_empty());
    }

    #[test]
    fn arrows_pick_a_document_and_space_pins_it() {
        let mut app = with_bots();
        app.show(Screen::Knowledge, Focus::Within);
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        let effects = app.key(KeyEvent::from(KeyCode::Down));
        assert_eq!(requests(&effects), [KnowledgeCall::Get(2)]);
        let effects = app.key(KeyEvent::from(KeyCode::Char(' ')));
        assert_eq!(
            requests(&effects),
            [KnowledgeCall::Pin {
                id: 2,
                pinned: true
            }]
        );
        // Pinned, it moves to the top, and stays selected.
        let mut listed = knowledge();
        listed[1].pinned = true;
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        assert_eq!(app.knowledge.current().map(|a| a.id), Some(2));
        let effects = app.key(KeyEvent::from(KeyCode::Char(' ')));
        assert_eq!(
            requests(&effects),
            [KnowledgeCall::Pin {
                id: 2,
                pinned: false
            }]
        );
        for (key, focus) in [
            (KeyCode::Up, Focus::Within),
            (KeyCode::Esc, Focus::Navigating),
        ] {
            press(&mut app, key);
            assert_eq!((app.screen, app.focus()), (Screen::Knowledge, focus));
        }
        assert_eq!(app.knowledge.current().map(|a| a.id), Some(2), "the first");
    }

    #[test]
    fn numbered_decisions_are_in_the_order_of_their_numbers() {
        let decision = |(id, title): (u64, &&str)| document(id, ArtifactKind::Decision, title, "d");
        let titles = [
            "Use SQLite",
            "10. GitHub is reached by forged",
            "2. How Rust is written",
            "1. Skills",
            "10. A second tenth",
            "99999999999999999999999. Too long to be a number",
        ];
        let tab = KnowledgeTab {
            list: Some((1..).zip(&titles).map(decision).collect()),
            ..KnowledgeTab::default()
        };
        assert_eq!(ids(&tab), [4, 3, 5, 2, 6, 1]);
    }

    /// Product comes before Design, though their titles don't.
    #[test]
    fn the_documents_are_the_glossary_the_product_and_the_design() {
        let mut list = knowledge();
        list.extend(of_the_project("shop"));
        list.reverse();
        let tab = KnowledgeTab {
            list: Some(list),
            ..KnowledgeTab::default()
        };
        assert_eq!(ids(&tab), [1, 4, 5, 2, 3]);
        let groups: Vec<Group> = tab.ordered().into_iter().map(Group::of).collect();
        assert!(groups.is_sorted());
        assert_eq!(groups[..3], [Group::Documents; 3]);
    }

    /// The project's folder comes last, also where one of the factory's has
    /// its name.
    #[test]
    fn by_folder_each_folder_is_one_group_and_the_projects_is_the_last() {
        for folder in ["shop", "a-shop", "knowledge"] {
            let mut list = knowledge();
            list.extend(of_the_project(folder));
            list.push(document(
                6,
                ArtifactKind::Decision,
                "A socket",
                "knowledge/adr/0002-socket.md",
            ));
            let tab = KnowledgeTab {
                list: Some(list),
                folders: true,
                ..KnowledgeTab::default()
            };
            assert_eq!(ids(&tab), [1, 2, 6, 3, 5, 4], "{folder}");
            let mut folders: Vec<_> = tab.ordered().into_iter().map(|a| placed(a).0).collect();
            folders.dedup();
            assert_eq!(folders.len(), 4, "{folder}");
        }
    }
}
