//! Who may start a run (spec §7.5).
//!
//! Every run records exactly one authorization. Bots can never create one:
//! the daemon creates them from your input, your approvals, trusted
//! routine files, workflow steps, questions and its own system steps.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Authorization {
    /// You pressed Enter on your own message, e.g. `@developer fix this`.
    YouConfirmed,
    /// You approved a waiting item, e.g. a mention written by a bot.
    YouApproved,
    /// A trusted routine file on the routine host.
    StandingPolicy,
    /// A step of a workflow run that has its own authorization.
    Workflow,
    /// Another bot's question; the run may only read and answer.
    Question,
    /// The daemon itself: merge and revert steps, and the setups bots had
    /// once.
    System,
}

impl Authorization {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::YouConfirmed => "you_confirmed",
            Self::YouApproved => "you_approved",
            Self::StandingPolicy => "standing_policy",
            Self::Workflow => "workflow",
            Self::Question => "question",
            Self::System => "system",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "you_confirmed" => Self::YouConfirmed,
            "you_approved" => Self::YouApproved,
            "standing_policy" => Self::StandingPolicy,
            "workflow" => Self::Workflow,
            "question" => Self::Question,
            "system" => Self::System,
            _ => return None,
        })
    }

    /// Answer-only runs may read but never change anything or start work.
    pub fn is_answer_only(self) -> bool {
        self == Self::Question
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for a in [
            Authorization::YouConfirmed,
            Authorization::YouApproved,
            Authorization::StandingPolicy,
            Authorization::Workflow,
            Authorization::Question,
            Authorization::System,
        ] {
            assert_eq!(Authorization::parse(a.as_str()), Some(a));
        }
        assert!(Authorization::Question.is_answer_only());
    }
}
