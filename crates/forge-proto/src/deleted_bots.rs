//! Deleting a bot (ADR 71), and what's said of one after that.

use crate::methods::Face;
use serde::{Deserialize, Serialize};

/// `bot.deletion`, what deleting a bot would take, and `bot.delete`, which
/// takes it, for good. Both answer with a [`BotDeletion`], or say what's in
/// the way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotDeleteParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub bot: String,
}

/// What goes with a bot, and what goes on without it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotDeletion {
    pub bot: String,
    /// Its folder in the factory's repository: `bots/reviewer`.
    pub folder: String,
    /// Whether some of that folder is in the repository's history, where it
    /// stays.
    pub committed: bool,
    /// Whether something in it is in no commit, so nothing keeps it.
    pub uncommitted: bool,
    /// How many memories it has.
    pub memories: u32,
    /// Whether Forge's older backups of the factory go too, as they hold
    /// words of its memories.
    pub backups: bool,
    /// How many of its cards aren't done: they stay, with no bot on them.
    pub cards: u32,
    /// The projects it's in, the oldest first.
    pub projects: Vec<String>,
}

/// A bot you deleted, whose name still stands on what it said and did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletedBot {
    pub id: String,
    pub face: Face,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use serde_json::json;

    #[test]
    fn a_delete_says_what_goes_and_what_goes_on_without_it() {
        on_the_wire(
            &BotDeleteParams {
                factory: None,
                bot: "reviewer".into(),
            },
            &json!({ "factory": null, "bot": "reviewer" }),
        );
        on_the_wire(
            &BotDeletion {
                bot: "reviewer".into(),
                folder: "bots/reviewer".into(),
                committed: true,
                uncommitted: false,
                memories: 12,
                backups: true,
                cards: 3,
                projects: vec!["forge".into(), "birddog".into()],
            },
            &json!({
                "bot": "reviewer", "folder": "bots/reviewer", "committed": true,
                "uncommitted": false, "memories": 12, "backups": true, "cards": 3,
                "projects": ["forge", "birddog"],
            }),
        );
        on_the_wire(
            &DeletedBot {
                id: "reviewer".into(),
                face: Face { shape: 7, hue: 11 },
            },
            &json!({ "id": "reviewer", "face": { "shape": 7, "hue": 11 } }),
        );
        // It says no, or it goes: nothing makes it go anyway.
        refused::<BotDeleteParams>(json!({ "bot": "reviewer", "force": true }));
    }
}
