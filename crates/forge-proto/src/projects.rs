//! `project.*` and `folder.*` (spec §4.4, §14.4, ADR 46): what the factory
//! works on, and the folders on this Mac it's done in. Yours alone: a
//! bot's session can't call them.

use crate::Set;
use serde::{Deserialize, Serialize};

/// The lead's chat, as a message's or a run's `channel` names it, whichever
/// bot leads: it has stood under this name since before it was the lead's
/// (ADR 50), and no project is called so.
pub const LEAD_CHAT: &str = "all";

/// A project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectInfo {
    pub name: String,
    pub about: String,
    /// The bots that read its chat, beside the lead, which reads every
    /// project's.
    pub bots: Vec<String>,
    /// The bot that answers there what names none: the lead, unless the
    /// factory's files can't be read. It answers the same in its own chat.
    pub answers: Option<String>,
    /// How many of its cards are in Ready or later and not done.
    pub open: u32,
    /// Whether something in its chat or on one of its cards waits for you.
    pub waits: bool,
    /// When it was last written in or had a card in Ready; when it was
    /// made, if neither has been.
    pub last_at_ms: i64,
    /// Whether nothing goes on there: no card open, nothing that waits for
    /// you, and three days since it was last used. The main one never is.
    pub quiet: bool,
    /// The folder its bots work in, by its name; without one they work
    /// without files.
    pub folder: Option<String>,
    /// Where that folder is on this Mac.
    pub path: Option<String>,
    /// Its board's own columns, as `project.change` takes them; `None` for
    /// the five.
    pub columns: Option<String>,
    /// The one that work which names none is for. One is, always.
    pub main: bool,
}

/// `project.new`: a project to make; answers with its [`ProjectInfo`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectNewParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// Lowercase letters, digits and `-`, starting with a letter; not
    /// `all`, nor a bot's.
    pub name: String,
    /// What it's about, plain text: every run in it is told.
    #[serde(default)]
    pub about: String,
    /// Bots of the factory.
    #[serde(default)]
    pub bots: Vec<String>,
    /// A folder linked on this Mac.
    #[serde(default)]
    pub folder: Option<String>,
    /// Its board's columns on one line, `Found=backlog,Draft it=ready,…`;
    /// the five if none.
    #[serde(default)]
    pub columns: Option<String>,
}

/// `project.change`: a change to a project, which keeps what's left out;
/// answers with its [`ProjectInfo`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectChangeParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub name: String,
    #[serde(default)]
    pub about: Option<String>,
    /// All of them.
    #[serde(default)]
    pub bots: Option<Vec<String>>,
    #[serde(default)]
    pub folder: Option<Set<String>>,
    /// Like [`ProjectNewParams::columns`].
    #[serde(default)]
    pub columns: Option<String>,
}

/// `project.deletion`, what deleting a project would take, and
/// `project.delete`, which takes it, for good. Both answer with a
/// [`ProjectDeletion`], or say what's in the way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectDeleteParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub name: String,
}

/// What goes with a project, in numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectDeletion {
    pub name: String,
    pub cards: u32,
    /// Those of them in Ready or later that aren't done, as in
    /// [`ProjectInfo::open`].
    pub open: u32,
    /// Its own files (spec §10.2), none of them in its folder.
    pub files: u32,
}

/// A folder on this Mac that projects may work in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderInfo {
    pub name: String,
    pub path: String,
    /// Its repository on GitHub, `owner/name`, once it's connected.
    pub github: Option<String>,
    /// The projects that work in it, the oldest first.
    pub projects: Vec<String>,
    /// Whether each card works in a copy of its own; else in the folder.
    pub copies: bool,
    /// What Git ignores there and a copy has all the same.
    pub bring: Vec<String>,
    /// The commands that have to pass before a card's work comes in, in
    /// their order; with none it comes in not tested.
    pub checks: Vec<String>,
}

/// A folder and what to call it: `folder.link`'s, and the one a new
/// factory's first project works in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewFolder {
    /// Like a project's name.
    pub name: String,
    /// Its whole path.
    pub path: String,
}

/// `folder.link`: say where a folder is on this Mac; answers with its
/// [`FolderInfo`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderLinkParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub folder: NewFolder,
}

/// `folder.unlink`: forget where a folder is on this Mac; answers with it
/// as it was. One that a project names stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderUnlinkParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub name: String,
}

/// `folder.change`: how cards work in copies of a folder; answers with its
/// [`FolderInfo`].
///
/// How they're made, from the next one on, and what's checked before their
/// work comes in. What's left out stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderChangeParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub name: String,
    /// Whether a card gets a copy.
    #[serde(default)]
    pub copies: Option<bool>,
    /// All that Git ignores there and a copy is to have, by its path in the
    /// folder.
    #[serde(default)]
    pub bring: Option<Vec<String>>,
    /// All the commands that have to pass before a card's work comes in.
    #[serde(default)]
    pub checks: Option<Vec<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn a_project_says_its_folder_and_where_that_is() {
        let shop = ProjectInfo {
            name: "shop".into(),
            about: "The web shop.".into(),
            bots: vec!["developer".into()],
            answers: Some("lead".into()),
            open: 8,
            waits: true,
            last_at_ms: 5,
            quiet: false,
            folder: Some("shop".into()),
            path: Some("/code/shop".into()),
            columns: Some("Found=backlog,Go=ready,Work=in_progress,Sold=done".into()),
            main: true,
        };
        on_the_wire(
            &shop,
            &json!({
                "name": "shop", "about": "The web shop.", "bots": ["developer"],
                "answers": "lead", "open": 8, "waits": true, "last_at_ms": 5,
                "quiet": false,
                "folder": "shop", "path": "/code/shop",
                "columns": "Found=backlog,Go=ready,Work=in_progress,Sold=done", "main": true,
            }),
        );
        on_the_wire(
            &FolderInfo {
                name: "shop".into(),
                path: "/code/shop".into(),
                github: None,
                projects: vec!["shop".into(), "csv-export".into()],
                copies: true,
                bring: vec![".env".into()],
                checks: vec!["cargo test".into()],
            },
            &json!({
                "name": "shop", "path": "/code/shop", "github": null,
                "projects": ["shop", "csv-export"], "copies": true, "bring": [".env"],
                "checks": ["cargo test"],
            }),
        );
    }

    #[test]
    fn a_change_says_only_what_changes() {
        let new: ProjectNewParams = read(json!({ "name": "faq" }));
        assert_eq!((new.about.as_str(), new.bots.len()), ("", 0));
        assert_eq!((new.folder, new.columns), (None, None));
        let same: ProjectChangeParams = read(json!({ "name": "faq" }));
        let nothing = ProjectChangeParams {
            name: "faq".into(),
            ..ProjectChangeParams::default()
        };
        assert_eq!(same, nothing);
        on_the_wire(
            &ProjectChangeParams {
                folder: Some(Set::Clear),
                bots: Some(Vec::new()),
                ..nothing
            },
            &json!({
                "factory": null, "name": "faq", "about": null, "bots": [], "folder": "clear",
                "columns": null,
            }),
        );
        // Which one is the main one isn't a change to make.
        refused::<ProjectChangeParams>(json!({ "name": "faq", "main": true }));
        refused::<ProjectNewParams>(json!({ "about": "Questions." }));
        refused::<ProjectNewParams>(json!({ "name": "faq", "path": "/code/faq" }));
    }

    #[test]
    fn a_delete_says_in_numbers_what_goes() {
        on_the_wire(
            &ProjectDeleteParams {
                factory: None,
                name: "faq".into(),
            },
            &json!({ "factory": null, "name": "faq" }),
        );
        on_the_wire(
            &ProjectDeletion {
                name: "faq".into(),
                cards: 12,
                open: 3,
                files: 2,
            },
            &json!({ "name": "faq", "cards": 12, "open": 3, "files": 2 }),
        );
        // It says no, or it goes: nothing makes it go anyway.
        refused::<ProjectDeleteParams>(json!({ "name": "faq", "force": true }));
    }

    #[test]
    fn a_folder_is_linked_changed_and_unlinked_by_name() {
        on_the_wire(
            &FolderLinkParams {
                factory: None,
                folder: NewFolder {
                    name: "shop".into(),
                    path: "/code/shop".into(),
                },
            },
            &json!({ "factory": null, "folder": { "name": "shop", "path": "/code/shop" } }),
        );
        on_the_wire(
            &FolderUnlinkParams {
                factory: None,
                name: "shop".into(),
            },
            &json!({ "factory": null, "name": "shop" }),
        );
        refused::<FolderLinkParams>(json!({ "folder": { "name": "shop" } }));
        on_the_wire(
            &FolderChangeParams {
                name: "shop".into(),
                bring: Some(Vec::new()),
                ..FolderChangeParams::default()
            },
            &json!({
                "factory": null, "name": "shop", "copies": null, "bring": [], "checks": null,
            }),
        );
        refused::<FolderChangeParams>(json!({ "name": "shop", "path": "/code/shop" }));
    }
}
