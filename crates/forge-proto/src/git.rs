//! Snapshots (spec §8.6): the git state Forge saves before a destructive
//! command, and putting one back (`git.snapshots`, `git.restore`).

use crate::methods::default_limit;
use crate::status::SnapshotKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GitSnapshotsParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// Restore a snapshot (spec §8.6, `/git restore`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitRestoreParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
}

/// A snapshot saved before a destructive git command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotInfo {
    pub id: u64,
    pub kind: SnapshotKind,
    /// The command it was saved before.
    pub command: String,
    pub repo: String,
    pub branch: Option<String>,
    pub git_ref: String,
    /// The run whose command it was saved before.
    pub run: Option<u64>,
    pub created_at_ms: i64,
    pub restored: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestoreResult {
    pub restored: SnapshotInfo,
    /// What was there before the restore, saved so it can be undone.
    pub before: SnapshotInfo,
}
