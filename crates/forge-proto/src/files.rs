//! Files (spec §10.2): `artifact.list`, `artifact.get` and `artifact.pin`.
//! A file is asked for by its id, never by a path.

use crate::status::ArtifactKind;
use serde::{Deserialize, Serialize};

/// A file, and who made it, in which run and when, as far as Forge knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactInfo {
    pub id: u64,
    pub kind: ArtifactKind,
    pub title: String,
    /// The factory file it is, relative to the factory's root.
    #[serde(default)]
    pub path: Option<String>,
    pub pinned: bool,
    /// Who made it: a bot, or a commit's author; `None` when no one knows
    /// (a factory file not committed yet).
    #[serde(default)]
    pub by: Option<String>,
    /// The run that made it.
    #[serde(default)]
    pub run: Option<u64>,
    /// When it was made or last committed.
    #[serde(default)]
    pub at_ms: Option<i64>,
}

/// `artifact.list`: every file, the pinned first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactListParams {
    #[serde(default)]
    pub factory: Option<String>,
}

/// `artifact.get`: a file and its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
}

/// `artifact.pin`: pin a file, or take its pin off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactPinParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
    pub pinned: bool,
}

/// A file and its text, without the secrets known now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactDetail {
    pub artifact: ArtifactInfo,
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn a_file_is_asked_for_by_its_id_never_by_a_path() {
        on_the_wire(
            &ArtifactParams {
                factory: None,
                id: 7,
            },
            &json!({ "factory": null, "id": 7 }),
        );
        on_the_wire(
            &ArtifactPinParams {
                factory: Some("acme".into()),
                id: 7,
                pinned: true,
            },
            &json!({ "factory": "acme", "id": 7, "pinned": true }),
        );
        refused::<ArtifactParams>(json!({ "id": 7, "path": "../../etc/passwd" }));
        refused::<ArtifactParams>(json!({ "path": "knowledge/GLOSSARY.md" }));
        refused::<ArtifactPinParams>(json!({ "id": 7 }));
        refused::<ArtifactPinParams>(json!({ "id": 7, "pinned": true, "path": "x" }));
        refused::<ArtifactListParams>(json!({ "kind": "glossary" }));
    }

    #[test]
    fn a_file_says_what_it_is_and_only_a_runs_says_who_made_it() {
        let glossary: ArtifactInfo = read(json!({
            "id": 1, "kind": "glossary", "title": "Glossary", "pinned": false,
        }));
        assert_eq!(
            (glossary.path, glossary.by, glossary.run, glossary.at_ms),
            (None, None, None, None)
        );
        let report = ArtifactInfo {
            id: 2,
            kind: ArtifactKind::Report,
            title: "Test run".into(),
            path: None,
            pinned: true,
            by: Some("qa".into()),
            run: Some(152),
            at_ms: Some(30),
        };
        let wire = json!({
            "id": 2, "kind": "report", "title": "Test run", "path": null, "pinned": true,
            "by": "qa", "run": 152, "at_ms": 30,
        });
        on_the_wire(&report, &wire);
        on_the_wire(
            &ArtifactDetail {
                artifact: report,
                text: "All green.".into(),
            },
            &json!({ "artifact": wire, "text": "All green." }),
        );
    }
}
