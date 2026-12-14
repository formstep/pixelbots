//! The states that cross the wire: runs, steps, bots, checks and factories.
//!
//! These mirror the daemon's domain states but are separate types, so the
//! client depends on the protocol only. Their wire strings never change
//! within a protocol version; the tests below pin them.

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$vmeta])* $variant),+ }

        impl $name {
            /// Every value, in declaration order.
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

wire_enum!(
    /// Where a run is in its life (spec §7.2).
    RunStatus {
        Proposed => "proposed",
        Queued => "queued",
        Running => "running",
        Waiting => "waiting",
        Completed => "completed",
        Failed => "failed",
        Cancelled => "cancelled",
        Rejected => "rejected",
        /// The daemon shut down cleanly; the run resumes by itself.
        Suspended => "suspended",
        /// The daemon died; you resume or discard it.
        Interrupted => "interrupted",
    }
);

impl RunStatus {
    /// Queued, running or waiting: the run is still going.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Waiting)
    }
}

wire_enum!(
    /// Why a run is waiting.
    WaitReason {
        Permission => "permission",
        Gate => "gate",
        Budget => "budget",
        Provider => "provider",
    }
);

wire_enum!(
    /// The state of one journaled step (spec §7.4).
    StepStatus {
        Started => "started",
        Finished => "finished",
        /// The daemon stopped while it ran; check the state before retrying.
        Unknown => "unknown",
        Failed => "failed",
    }
);

wire_enum!(
    /// What a bot is doing, from its newest open run (spec §17.2).
    BotStatus {
        Idle => "idle",
        Queued => "queued",
        Running => "running",
        Waiting => "waiting",
        Interrupted => "interrupted",
    }
);

wire_enum!(
    /// The result of one `forge doctor` check.
    CheckStatus {
        Ok => "ok",
        Warn => "warn",
        Fail => "fail",
    }
);

wire_enum!(
    /// Whether a factory's config loaded.
    FactoryState {
        Ok => "ok",
        /// It failed to load; the summary says why.
        Degraded => "degraded",
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    /// Serde and `as_str` agree, so the wire and the display never drift.
    fn wire_strings<T: Serialize + Copy>(all: &[T], as_str: fn(T) -> &'static str) -> Vec<String> {
        all.iter()
            .map(|v| {
                let json = serde_json::to_value(v).expect("serializes");
                assert_eq!(json, as_str(*v));
                as_str(*v).to_string()
            })
            .collect()
    }

    #[test]
    fn wire_strings_are_pinned() {
        assert_eq!(
            wire_strings(RunStatus::ALL, RunStatus::as_str),
            [
                "proposed",
                "queued",
                "running",
                "waiting",
                "completed",
                "failed",
                "cancelled",
                "rejected",
                "suspended",
                "interrupted"
            ]
        );
        assert_eq!(
            wire_strings(WaitReason::ALL, WaitReason::as_str),
            ["permission", "gate", "budget", "provider"]
        );
        assert_eq!(
            wire_strings(StepStatus::ALL, StepStatus::as_str),
            ["started", "finished", "unknown", "failed"]
        );
        assert_eq!(
            wire_strings(BotStatus::ALL, BotStatus::as_str),
            ["idle", "queued", "running", "waiting", "interrupted"]
        );
        assert_eq!(
            wire_strings(CheckStatus::ALL, CheckStatus::as_str),
            ["ok", "warn", "fail"]
        );
        assert_eq!(
            wire_strings(FactoryState::ALL, FactoryState::as_str),
            ["ok", "degraded"]
        );
    }

    #[test]
    fn unknown_strings_are_refused() {
        serde_json::from_str::<RunStatus>("\"exploded\"").unwrap_err();
        assert_eq!(
            serde_json::from_str::<RunStatus>("\"interrupted\"").expect("parses"),
            RunStatus::Interrupted
        );
    }
}
