//! `setup.*`: bots' setup runs (spec §6.3, ADR 23). Yours alone: a bot's
//! session can't call them, and nothing else starts a setup.

use crate::RunSummary;
use serde::{Deserialize, Serialize};

/// `setup.list`: every bot with a setup, and where its setup is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupListParams {
    #[serde(default)]
    pub factory: Option<String>,
}

/// `setup.start`: start `bot`'s setup run, in its chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupStartParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub bot: String,
}

/// `setup.later`: put `bot`'s open setup off.
pub type SetupLaterParams = SetupStartParams;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupState {
    /// Added through Forge on this Mac; its setup not started, or put off.
    Waiting,
    /// Its setup is open: it interviews you, across the runs your answers
    /// start, until it says it's done.
    Started,
    /// It said its setup is done.
    Done,
    /// Never set up on this Mac, and not waiting: it arrived some other
    /// way. `/setup <bot>` sets it up anyway.
    Never,
}

/// A bot with a setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupInfo {
    pub bot: String,
    /// The skill its setup follows.
    pub skill: String,
    pub state: SetupState,
    /// The number of the run that set it up last, if one started.
    #[serde(default)]
    pub run: Option<u64>,
}

/// Every bot with a setup, in the order they're to be set up: those
/// waiting first, as they were added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupList {
    pub setups: Vec<SetupInfo>,
}

/// What `setup.start` started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupStarted {
    pub run: RunSummary,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn a_setup_is_in_one_of_four_states() {
        let states = [
            (SetupState::Waiting, "waiting"),
            (SetupState::Started, "started"),
            (SetupState::Done, "done"),
            (SetupState::Never, "never"),
        ];
        for (state, name) in states {
            on_the_wire(&state, &json!(name));
        }
        refused::<SetupState>(json!("skipped"));
        on_the_wire(
            &SetupList {
                setups: vec![SetupInfo {
                    bot: "developer".into(),
                    skill: "setup".into(),
                    state: SetupState::Started,
                    run: Some(4),
                }],
            },
            &json!({ "setups": [
                { "bot": "developer", "skill": "setup", "state": "started", "run": 4 },
            ] }),
        );
        let waiting: SetupInfo = read(json!({ "bot": "qa", "skill": "setup", "state": "waiting" }));
        assert_eq!(waiting.run, None);
    }

    #[test]
    fn a_setup_is_started_for_a_bot_and_nothing_else_is_said() {
        on_the_wire(
            &SetupStartParams {
                factory: None,
                bot: "qa".into(),
            },
            &json!({ "factory": null, "bot": "qa" }),
        );
        assert_eq!(
            read::<SetupListParams>(json!({})),
            SetupListParams::default()
        );
        refused::<SetupStartParams>(json!({}));
        refused::<SetupStartParams>(json!({ "bot": "qa", "skill": "other" }));
        refused::<SetupListParams>(json!({ "bot": "qa" }));
    }
}
