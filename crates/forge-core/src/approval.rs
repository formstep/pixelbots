//! Things waiting on you (spec §3 *Waiting item*, §8.4, Appendix A).
//!
//! An approval is created when a run needs your answer: a permission ask, a
//! budget that ran out, a factory file that changed outside Forge. Its kind
//! says what is asked; your answer says what is allowed and for how long.

use serde::{Deserialize, Serialize};

macro_rules! str_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$vmeta])* $variant),+ }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub fn parse(s: &str) -> Option<Self> {
                match s { $($text => Some(Self::$variant),)+ _ => None }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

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

impl ApprovalStatus {
    pub fn is_open(self) -> bool {
        self == Self::Pending
    }
}

impl GrantScope {
    pub fn allows(self) -> bool {
        self != Self::Deny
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
}
