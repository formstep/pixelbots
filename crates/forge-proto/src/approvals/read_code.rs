//! Whether a new factory's lead may read your code (spec §8.4, §13.1).

use serde::{Deserialize, Serialize};

/// Forge's own ask, made once with a factory whose first project has a
/// folder with something in it.
///
/// `once` lets the lead read files and what's
/// committed, in this folder and in those of later projects, on this Mac;
/// `deny` leaves it to ask as it needs to. Either starts the lead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadCodeAsk {
    /// The factory's lead, who'd read it.
    pub bot: String,
    /// The folder with your code, as you'd write it: `~/git/shop`.
    pub folder: String,
}
