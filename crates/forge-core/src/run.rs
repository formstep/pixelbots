//! Run and step states (spec §7.2, §7.4).

use serde::{Deserialize, Serialize};

macro_rules! str_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl $name {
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
    /// Where a run is in its life.
    RunStatus {
        Proposed => "proposed",
        Queued => "queued",
        Running => "running",
        Waiting => "waiting",
        Completed => "completed",
        Failed => "failed",
        Cancelled => "cancelled",
        Rejected => "rejected",
        Suspended => "suspended",
        Interrupted => "interrupted",
    }
);

str_enum!(
    /// Why a run is waiting.
    WaitReason {
        Permission => "permission",
        Gate => "gate",
        Budget => "budget",
        Provider => "provider",
    }
);

str_enum!(
    /// The state of one saved step. A step that was started but not finished
    /// when the daemon stopped becomes `Unknown` and is never retried
    /// automatically if it had side effects.
    StepStatus {
        Started => "started",
        Finished => "finished",
        Unknown => "unknown",
        Failed => "failed",
    }
);

str_enum!(
    /// How a run was started.
    RunMode {
        Interactive => "interactive",
        Automated => "automated",
        WorkflowStep => "workflow_step",
        Question => "question",
        Setup => "setup",
        Onboarding => "onboarding",
    }
);

str_enum!(
    /// Where a run works (spec §7.1).
    WorkspaceKind {
        Checkout => "checkout",
        Snapshot => "snapshot",
        Branch => "branch",
        None => "none",
    }
);

impl RunStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Rejected
        )
    }

    /// The allowed transitions. `resume` moves a suspended or interrupted run
    /// back to `queued`; `discard` cancels it. A queued run fails when it
    /// can't start (its bot was removed). A rejected run can't be resumed.
    pub fn can_transition_to(self, next: RunStatus) -> bool {
        use RunStatus::{
            Cancelled, Completed, Failed, Interrupted, Proposed, Queued, Rejected, Running,
            Suspended, Waiting,
        };
        matches!(
            (self, next),
            (Proposed, Queued | Rejected | Cancelled)
                | (Queued, Running | Failed | Cancelled)
                | (
                    Running,
                    Waiting | Completed | Failed | Cancelled | Suspended | Interrupted
                )
                | (
                    Waiting,
                    Running | Failed | Cancelled | Suspended | Interrupted
                )
                | (Suspended | Interrupted, Queued | Cancelled)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_round_trip() {
        for s in [
            RunStatus::Proposed,
            RunStatus::Interrupted,
            RunStatus::Waiting,
        ] {
            assert_eq!(RunStatus::parse(s.as_str()), Some(s));
        }
        assert_eq!(RunMode::parse("workflow_step"), Some(RunMode::WorkflowStep));
        assert_eq!(StepStatus::parse("nope"), None);
    }

    #[test]
    fn transitions() {
        use RunStatus::{Completed, Interrupted, Proposed, Queued, Rejected, Running};
        assert!(Proposed.can_transition_to(Queued));
        assert!(Running.can_transition_to(Interrupted));
        assert!(Interrupted.can_transition_to(Queued));
        assert!(!Rejected.can_transition_to(Queued));
        assert!(!Completed.can_transition_to(Running));
        assert!(Completed.is_terminal() && !Interrupted.is_terminal());
    }
}
