//! A person's local bot rename. No tool or paired-device call exposes it.

use serde::{Deserialize, Serialize};

/// `bot.rename`: the current id and the unused id to give it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotRenameParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub bot: String,
    pub to: String,
}

/// The identity moved, and files outside the factory to check by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRenamed {
    pub old: String,
    pub bot: String,
    pub check: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use serde_json::json;

    #[test]
    fn a_rename_accepts_no_force_or_bot_supplied_authority() {
        on_the_wire(
            &BotRenameParams {
                factory: None,
                bot: "reviewer".into(),
                to: "code-reviewer".into(),
            },
            &json!({"factory": null, "bot": "reviewer", "to": "code-reviewer"}),
        );
        for value in [
            json!({"bot":"reviewer", "to":"code-reviewer", "force":true}),
            json!({"bot":"reviewer"}),
            json!({"bot":"reviewer", "to":3}),
        ] {
            refused::<BotRenameParams>(value);
        }
    }
}
