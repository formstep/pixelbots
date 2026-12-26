//! Knowledge (spec §10.2): `artifact.list`, `artifact.get` and
//! `artifact.pin`, for the documents all projects share. One is asked for by
//! its id, never by a path.

use crate::status::ArtifactKind;
use serde::{Deserialize, Serialize};

/// A document, and who last changed it, in which run and when, as far as
/// Git knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactInfo {
    pub id: u64,
    pub kind: ArtifactKind,
    pub title: String,
    /// The file it is, to show: relative to the factory's root
    /// (`knowledge/GLOSSARY.md`), or, for one of the main project's, under the name of
    /// its folder (`shop/PRODUCT.md`).
    pub path: String,
    pub pinned: bool,
    /// The author of its last commit; `None` when it isn't committed yet.
    #[serde(default)]
    pub by: Option<String>,
    /// The run that made that commit, if one did.
    #[serde(default)]
    pub run: Option<u64>,
    /// When it was last committed.
    #[serde(default)]
    pub at_ms: Option<i64>,
}

/// `artifact.list`: every document, the pinned first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactListParams {
    #[serde(default)]
    pub factory: Option<String>,
}

/// `artifact.get`: a document and its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
}

/// `artifact.pin`: pin a document, or take its pin off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactPinParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
    pub pinned: bool,
}

/// A document and its text, without the secrets known now.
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
    fn a_document_says_what_and_where_it_is_and_once_committed_by_whom() {
        let glossary: ArtifactInfo = read(json!({
            "id": 1, "kind": "glossary", "title": "Glossary", "path": "knowledge/GLOSSARY.md",
            "pinned": false,
        }));
        assert_eq!(
            (glossary.by, glossary.run, glossary.at_ms),
            (None, None, None)
        );
        let product = ArtifactInfo {
            id: 2,
            kind: ArtifactKind::Product,
            title: "Product".into(),
            path: "shop/PRODUCT.md".into(),
            pinned: true,
            by: Some("developer".into()),
            run: Some(152),
            at_ms: Some(30),
        };
        let wire = json!({
            "id": 2, "kind": "product", "title": "Product", "path": "shop/PRODUCT.md",
            "pinned": true, "by": "developer", "run": 152, "at_ms": 30,
        });
        on_the_wire(&product, &wire);
        on_the_wire(
            &ArtifactDetail {
                artifact: product,
                text: "What it is.".into(),
            },
            &json!({ "artifact": wire, "text": "What it is." }),
        );
    }
}
