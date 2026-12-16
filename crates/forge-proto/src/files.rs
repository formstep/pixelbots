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
