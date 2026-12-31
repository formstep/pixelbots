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

/// Restore a snapshot (spec §8.6, `forge git restore`).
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read};
    use serde_json::json;

    #[test]
    fn a_snapshot_says_what_it_was_saved_before_and_whether_it_was_put_back() {
        let snapshot = SnapshotInfo {
            id: 3,
            kind: SnapshotKind::ResetHard,
            command: "git reset --hard HEAD~1".into(),
            repo: "/Users/you/shop".into(),
            branch: Some("main".into()),
            git_ref: "refs/forge/snapshots/3".into(),
            run: Some(152),
            created_at_ms: 40,
            restored: false,
        };
        let wire = json!({
            "id": 3, "kind": "reset_hard", "command": "git reset --hard HEAD~1",
            "repo": "/Users/you/shop", "branch": "main", "git_ref": "refs/forge/snapshots/3",
            "run": 152, "created_at_ms": 40, "restored": false,
        });
        on_the_wire(&snapshot, &wire);
        on_the_wire(
            &RestoreResult {
                restored: snapshot.clone(),
                before: snapshot,
            },
            &json!({ "restored": wire, "before": wire }),
        );
        let listed: GitSnapshotsParams = read(json!({}));
        assert_eq!((listed.factory, listed.limit), (None, 50));
    }
}
