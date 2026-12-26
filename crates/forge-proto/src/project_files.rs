//! A project's files (spec §10.2, ADR 55): `file.list`, `file.get` and the
//! event `file.changed`.
//!
//! They're not a part of `artifact.*`, which are the documents all projects
//! share. Only you call them, and only to read: a bot has its tools.

use serde::{Deserialize, Serialize};

/// `file.list`: a project's files, the last written first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileListParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub project: String,
    /// Those removed instead, whose versions are kept for 30 days.
    #[serde(default)]
    pub removed: bool,
}

/// `file.get`: one of a project's files with its text, removed or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub project: String,
    pub name: String,
    /// An older version; without it, the newest.
    #[serde(default)]
    pub version: Option<u64>,
}

/// A project's file, without its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileInfo {
    /// Its number in the factory, never given to another file.
    pub number: u64,
    pub project: String,
    /// Without the secrets known now, as its text is.
    pub name: String,
    /// You sent it: no bot changes or removes it.
    pub yours: bool,
    /// When it was removed, if it is.
    pub removed_at_ms: Option<i64>,
    pub newest: FileVersion,
}

/// One state of a project's file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileVersion {
    /// From 1, in its file.
    pub version: u64,
    pub bytes: u64,
    /// Written after its run read untrusted content, or from a version
    /// that was: shown as `!`.
    pub tainted: bool,
    pub at_ms: i64,
    /// The bot that wrote it; none for you.
    pub by: Option<String>,
    /// That bot's run, and the card it worked on.
    pub run: Option<u64>,
    pub card: Option<u64>,
}

/// `file.get`'s reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileDetail {
    pub file: FileInfo,
    /// The one asked for, which `text` is.
    pub shown: FileVersion,
    pub text: String,
    /// Every version kept, newest first.
    pub versions: Vec<FileVersion>,
}

/// A project's file was written or removed: the data of a
/// [`FileChanged::KIND`] event. Its name isn't in it, as that may be
/// somebody else's words, nor is its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileChanged {
    pub project: String,
    pub number: u64,
    /// Its newest version now.
    pub version: u64,
    /// The run that did it.
    pub run: Option<u64>,
}

impl FileChanged {
    /// The kind of the event that carries one.
    pub const KIND: &'static str = "file.changed";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::method;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn a_file_says_who_wrote_which_version() {
        let newest = FileVersion {
            version: 9,
            bytes: 1200,
            tainted: true,
            at_ms: 5,
            by: Some("researcher".into()),
            run: Some(412),
            card: Some(115),
        };
        let file = FileInfo {
            number: 7,
            project: "backlinks".into(),
            name: "websites.md".into(),
            yours: false,
            removed_at_ms: None,
            newest: newest.clone(),
        };
        let version = json!({ "version": 9, "bytes": 1200, "tainted": true, "at_ms": 5,
            "by": "researcher", "run": 412, "card": 115 });
        let wire = json!({ "number": 7, "project": "backlinks", "name": "websites.md",
            "yours": false, "removed_at_ms": null, "newest": version });
        on_the_wire(&file, &wire);
        let detail = FileDetail {
            file,
            shown: newest.clone(),
            text: "# Sites\n".into(),
            versions: vec![newest],
        };
        let wire = json!({ "file": wire, "shown": version, "text": "# Sites\n",
            "versions": [version] });
        on_the_wire(&detail, &wire);
    }

    #[test]
    fn a_file_is_asked_for_by_its_project_and_its_name() {
        let list: FileListParams = read(json!({ "project": "shop" }));
        assert!(!list.removed);
        let get: FileParams = read(json!({ "project": "shop", "name": "plan.md" }));
        assert_eq!(get.version, None);
        refused::<FileListParams>(json!({}));
        refused::<FileParams>(json!({ "project": "shop" }));
        refused::<FileParams>(json!({ "project": "shop", "name": "plan.md", "text": "x" }));
    }

    #[test]
    fn a_change_has_no_room_for_a_name_or_a_text() {
        let changed = FileChanged {
            project: "shop".into(),
            number: 7,
            version: 2,
            run: Some(4),
        };
        let wire = json!({ "project": "shop", "number": 7, "version": 2, "run": 4 });
        on_the_wire(&changed, &wire);
        for more in ["name", "text"] {
            let mut wire = wire.clone();
            wire[more] = json!("x");
            refused::<FileChanged>(wire);
        }
    }

    /// A paired phone is refused what the relay's spec doesn't list.
    #[track_caller]
    fn a_phone_is_refused(file: &str) {
        let listed = crate::testing::what_a_phone_may_call();
        assert!(listed.contains(&method::ARTIFACT_GET), "{listed:?}");
        assert!(!listed.contains(&file), "{listed:?}");
    }

    #[test]
    fn a_paired_phone_may_not_list_them_yet() {
        a_phone_is_refused(method::FILE_LIST);
    }

    #[test]
    fn a_paired_phone_may_not_read_one_yet() {
        a_phone_is_refused(method::FILE_GET);
    }
}
