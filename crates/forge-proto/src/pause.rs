//! Factory-wide work admission, controlled only by a person.
//! No project pause is exposed by this protocol yet.

use serde::{Deserialize, Serialize};

/// Params for `factory.work_state`, `factory.pause` and `factory.resume`.
/// A paired device must name the factory explicitly.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkParams {
    #[serde(default)]
    pub factory: Option<String>,
}

/// One value for every app: `None` means work may start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkState {
    pub paused_at_ms: Option<i64>,
}
