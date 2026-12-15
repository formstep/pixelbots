//! Things waiting on you (spec §3 *Waiting item*, §8.4, Appendix A).
//!
//! An approval is created when a run needs your answer: a permission ask, a
//! budget that ran out, a factory file that changed outside Forge. Its ask
//! says what is asked; your answer says what is allowed and for how long.

use crate::budget::Exhausted;
use crate::run::FileOp;
use crate::trust::DiskState;
use serde::{Deserialize, Serialize};

str_enum!(
    /// What an approval asks.
    ApprovalKind {
        /// A run start you must confirm (a mention written by a bot, M2).
        RunStart => "run_start",
        /// A command, file or git action the bot's rules don't allow.
        Permission => "permission",
        /// A workflow gate (M5).
        Gate => "gate",
        /// A run interrupted by a crash.
        Interrupted => "interrupted",
        /// A proposed change to a shared file (M2).
        Proposal => "proposal",
        /// A factory file that changed outside Forge (spec §8.6).
        Trust => "trust",
        /// A connection that needs signing in again (M3).
        Reconnect => "reconnect",
        /// A workflow step that failed its attempts (M5).
        Escalation => "escalation",
        /// A run that reached a budget and asks to continue (spec §7.3).
        Budget => "budget",
    }
);

str_enum!(
    ApprovalStatus {
        Pending => "pending",
        Approved => "approved",
        Rejected => "rejected",
        /// Nobody answered before the run ended.
        Expired => "expired",
        /// A newer approval took its place.
        Superseded => "superseded",
    }
);

str_enum!(
    /// Your answer to a permission ask (spec §8.4). Approving a run never adds
    /// a permission; only these answers do.
    GrantScope {
        /// This one call.
        Once => "once",
        /// Every matching call in this run.
        Run => "run",
        /// Always, for this bot, on this Mac (`local.toml`).
        Mac => "mac",
        /// Always, for everyone: a proposal to the bot's `bot.toml`.
        Team => "team",
        /// No.
        Deny => "deny",
    }
);

str_enum!(
    /// How a factory file changed outside Forge.
    TrustChange {
        Changed => "changed",
        New => "new",
        Deleted => "deleted",
    }
);

/// What an approval asks, by kind. The kinds not here (run starts, gates,
/// reconnects, escalations) come with the milestones that build them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Permission(PermissionAsk),
    Budget(BudgetAsk),
    Trust(TrustAsk),
    Proposal(ProposalAsk),
}

impl Ask {
    pub fn kind(&self) -> ApprovalKind {
        match self {
            Self::Permission(_) => ApprovalKind::Permission,
            Self::Budget(_) => ApprovalKind::Budget,
            Self::Trust(_) => ApprovalKind::Trust,
            Self::Proposal(_) => ApprovalKind::Proposal,
        }
    }
}

/// A bot asking for something its rules don't allow (spec §8.4): the exact
/// command Forge parsed, or the file action, and the bot's reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionAsk {
    /// The tool called, e.g. `run_command` or `delete_file`.
    pub tool: String,
    /// The command line as Forge parsed it and would run it.
    #[serde(default)]
    pub command: Option<String>,
    /// The commands in it that aren't allowed yet.
    #[serde(default)]
    pub asking: Vec<String>,
    /// For a file tool: the action and the path.
    #[serde(default)]
    pub file_op: Option<FileOp>,
    #[serde(default)]
    pub path: Option<String>,
    /// The folder it would run in.
    pub cwd: String,
    /// Why the bot says it needs it.
    #[serde(default)]
    pub reason: Option<String>,
    /// The rules an `always` answer would add; empty if none can be offered.
    #[serde(default)]
    pub rules: Vec<String>,
    /// Why only once or deny can be answered, when that's so.
    #[serde(default)]
    pub only_once: Option<String>,
}

/// A run that reached one of its budgets (spec §7.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetAsk {
    pub budget: Exhausted,
    /// What it reached, e.g. "its tool-call budget (150 calls)".
    pub reached: String,
    /// What continuing grants, e.g. "150 more tool calls".
    pub more: String,
}

/// A factory file that decides what bots may do changed in a way Forge
/// didn't write and the factory's last commit doesn't hold (spec §8.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustAsk {
    /// The file, from the factory folder: `bots/developer/bot.toml`.
    pub path: String,
    pub change: TrustChange,
    /// The version asked about (its SHA-256, or `deleted` for a deletion):
    /// only that version is applied.
    pub sha256: DiskState,
}

/// An `always for the team` answer, proposed as rules for a bot's
/// `bot.toml` (spec §8.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalAsk {
    pub bot: String,
    /// The file the rules go in, from the factory folder.
    pub file: String,
    pub rules: Vec<String>,
    /// The permission ask whose answer proposed it.
    pub from_approval: i64,
}

/// Your answer, as stored with the approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolution {
    pub answer: GrantScope,
    /// The command as you edited it, if you did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The rules the answer granted (run, Mac or team).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

impl Resolution {
    /// The answer to a yes-or-no ask: nothing edited, no rules.
    pub fn yes_no(answer: YesNo) -> Self {
        Self {
            answer: match answer {
                YesNo::Yes => GrantScope::Once,
                YesNo::No => GrantScope::Deny,
            },
            command: None,
            rules: Vec::new(),
        }
    }

    /// The status an approval with this answer has.
    pub fn status(&self) -> ApprovalStatus {
        if self.answer.allows() {
            ApprovalStatus::Approved
        } else {
            ApprovalStatus::Rejected
        }
    }
}

/// The answer to an ask that is only yes or no (a budget, a trust ask).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YesNo {
    Yes,
    No,
}

/// How an ask was closed without an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// Its run ended first.
    Expired,
    /// A newer ask took its place.
    Superseded,
}

impl Closed {
    pub fn status(self) -> ApprovalStatus {
        match self {
            Self::Expired => ApprovalStatus::Expired,
            Self::Superseded => ApprovalStatus::Superseded,
        }
    }
}

impl ApprovalKind {
    /// Whether an open ask of this kind stays open when the run that made
    /// it ends: a proposal is about a file, not about the run.
    pub fn outlives_its_run(self) -> bool {
        self == Self::Proposal
    }
}

impl ApprovalStatus {
    pub fn is_open(self) -> bool {
        self == Self::Pending
    }
}

impl GrantScope {
    pub fn allows(self) -> bool {
        self != Self::Deny
    }

    /// Whether the answer keeps a rule beyond this one call.
    pub fn keeps(self) -> bool {
        matches!(self, Self::Run | Self::Mac | Self::Team)
    }

    /// The answer as yes or no: `once` or `deny`; others don't fit.
    pub fn yes_no(self) -> Option<YesNo> {
        match self {
            Self::Once => Some(YesNo::Yes),
            Self::Deny => Some(YesNo::No),
            Self::Run | Self::Mac | Self::Team => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_round_trip() {
        for k in ApprovalKind::ALL {
            assert_eq!(ApprovalKind::parse(k.as_str()), Some(*k));
        }
        for s in GrantScope::ALL {
            assert_eq!(GrantScope::parse(s.as_str()), Some(*s));
        }
        assert_eq!(ApprovalStatus::parse("nope"), None);
        assert!(!GrantScope::Deny.allows() && GrantScope::Once.allows());
    }

    #[test]
    fn only_once_and_deny_answer_yes_or_no() {
        assert_eq!(GrantScope::Once.yes_no(), Some(YesNo::Yes));
        assert_eq!(GrantScope::Deny.yes_no(), Some(YesNo::No));
        for keeps in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
            assert_eq!(keeps.yes_no(), None, "{keeps}");
            assert!(keeps.keeps());
        }
        assert_eq!(
            Resolution::yes_no(YesNo::No).status(),
            ApprovalStatus::Rejected
        );
    }
}
