//! A bot a bot proposes, and new instructions it proposes for one there is
//! (spec §8.4, ADR 51).

use super::DiffLine;
use serde::{Deserialize, Serialize};

/// A bot that isn't there yet, as you're asked about it. All that `once`
/// makes of it shows here: what it may do in plain words, and what it's told
/// whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewBot {
    /// What it would be called, and its folder in `bots/`.
    pub id: String,
    /// Its display name.
    pub name: String,
    /// What it does, in a line.
    pub job: String,
    /// What it may do without asking.
    pub may: String,
    /// What it asks you before: `before it changes a file, …`.
    pub asks: String,
    /// What it never does; `None` if there's no such thing.
    #[serde(default)]
    pub never: Option<String>,
    /// What it's told, whole.
    pub instructions: String,
}

/// A new bot a bot proposes by itself: `once` makes it, `deny` nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewBotAsk {
    /// The bot that proposes it.
    pub by: String,
    pub bot: NewBot,
    /// Why it can't be made as it's shown, if it can't: `once` is refused
    /// then.
    #[serde(default)]
    pub stale: Option<String>,
}

/// New instructions a bot proposes for a bot there is: `once` writes them,
/// `deny` leaves that bot as it is. Nothing else of it changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotChangeAsk {
    /// The bot that proposes it.
    pub by: String,
    /// The bot that would be told something else.
    pub bot: String,
    /// The file that `once` writes, from the factory folder.
    pub file: String,
    /// What changes in what it's told, line by line and whole.
    pub instructions: Vec<DiffLine>,
    /// Whether you're asked anew, as its instructions changed after you were
    /// asked first.
    pub again: bool,
    /// Whether they changed since this was asked: `once` changes nothing
    /// then, and you're asked anew with what they are now.
    pub changed: bool,
    /// Why they can't be written, if they can't: `once` is refused then.
    #[serde(default)]
    pub stale: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use crate::{Ask, DiffKind};
    use serde_json::json;

    /// Every fact of a new bot is there, or it isn't read: a client never
    /// asks you about one and leaves out what it may do.
    #[test]
    fn a_new_bot_says_all_it_may_do_and_is_told() {
        let ask = Ask::NewBot(Box::new(NewBotAsk {
            by: "lead".into(),
            bot: NewBot {
                id: "docs".into(),
                name: "Docs".into(),
                job: "Writes the documentation".into(),
                may: "comment on cards".into(),
                asks: "before it changes a file".into(),
                never: Some("pushes".into()),
                instructions: "Step by step.".into(),
            },
            stale: None,
        }));
        let wire = json!({ "kind": "new_bot", "by": "lead",
            "bot": { "id": "docs", "name": "Docs", "job": "Writes the documentation",
                "may": "comment on cards", "asks": "before it changes a file",
                "never": "pushes", "instructions": "Step by step." },
            "stale": null });
        on_the_wire(&ask, &wire);
        for field in ["id", "name", "job", "may", "asks", "instructions"] {
            let mut unsaid = wire.clone();
            let bot = unsaid["bot"].as_object_mut().expect("a bot");
            bot.remove(field).expect(field);
            refused::<Ask>(unsaid);
        }
        let mut more = wire;
        more["bot"]["permissions"] = json!({ "files": "always" });
        refused::<Ask>(more);
    }

    #[test]
    fn new_instructions_say_only_what_changes_in_them() {
        let ask = Ask::BotChange(Box::new(BotChangeAsk {
            by: "lead".into(),
            bot: "qa".into(),
            file: "bots/qa/system.md".into(),
            instructions: vec![DiffLine {
                kind: DiffKind::Added,
                line: 1,
                text: "Test with an empty file.".into(),
            }],
            again: true,
            changed: false,
            stale: None,
        }));
        let wire = json!({ "kind": "bot_change", "by": "lead", "bot": "qa",
            "file": "bots/qa/system.md",
            "instructions": [{ "kind": "added", "line": 1, "text": "Test with an empty file." }],
            "again": true, "changed": false, "stale": null });
        on_the_wire(&ask, &wire);
        for field in ["again", "changed", "instructions"] {
            let mut unsaid = wire.clone();
            unsaid.as_object_mut().expect("an ask").remove(field);
            refused::<Ask>(unsaid);
        }
        let mut more = wire;
        more["permissions"] = "always".into();
        refused::<Ask>(more);
    }
}
