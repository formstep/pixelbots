//! Run and step states (spec §7.2, §7.4).

/// How deep a chain of runs goes (spec §5.5, §9.1): a run that a
/// routine, or a question, started at this depth starts no other.
pub const MAX_DEPTH: i64 = 3;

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
        /// For your Claude limit to reset.
        Provider => "provider",
        /// For your word that it may go on: your Claude limit has reset.
        GoOn => "go_on",
        /// For another bot's answer to its question (spec §5.5).
        Question => "question",
        /// For Claude Code to start: it was started, and says nothing.
        Start => "start",
        /// For your answer to its question.
        You => "you",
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
    /// What a step did (spec §7.4).
    StepKind {
        ModelCall => "model_call",
        ToolCall => "tool_call",
    }
);

str_enum!(
    /// Who said a message in a run's own conversation with the model.
    MessageRole {
        System => "system",
        User => "user",
        Assistant => "assistant",
        Tool => "tool",
    }
);

str_enum!(
    /// How a run was started.
    RunMode {
        Interactive => "interactive",
        Automated => "automated",
        WorkflowStep => "workflow_step",
        Question => "question",
        /// By your `@all` in a chat (spec §6.2): it only reads, asks you
        /// for nothing, and says one thing or nothing.
        RollCall => "roll_call",
        /// Of a bot's setup interview, which none has any more (ADR 51): one
        /// that waited as they went goes on, and starts no other.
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

str_enum!(
    /// What a run did to a file (spec §7.1). Reads are recorded too: the
    /// stale-write check compares against what the bot last saw.
    FileOp {
        Read => "read",
        Write => "write",
        Delete => "delete",
    }
);

impl WaitReason {
    /// Whether the wait outlives forged: your answer, or the run a
    /// question started (both kept in the store), rather than something
    /// only a live run waits on (its session's start). A wait for your
    /// limit's reset does once the store has its time, which is the store's
    /// to say.
    pub fn outlives_forged(self) -> bool {
        matches!(
            self,
            Self::Permission | Self::Budget | Self::Gate | Self::Question | Self::GoOn | Self::You
        )
    }
}

impl RunMode {
    /// Whether a run of this mode only answers: it reads, changes nothing
    /// and starts no work, and what other bots left for its bot waits for
    /// a run that can act on it.
    pub fn only_answers(self) -> bool {
        match self {
            Self::Question | Self::RollCall => true,
            Self::Interactive
            | Self::Automated
            | Self::WorkflowStep
            | Self::Setup
            | Self::Onboarding => false,
        }
    }
}

impl RunStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Rejected
        )
    }

    /// The allowed transitions. `resume` moves a suspended or interrupted run
    /// back to `queued`; `discard` cancels it. So does your limit's reset one
    /// that waited for it. A queued run fails when it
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
                    Queued | Running | Failed | Cancelled | Suspended | Interrupted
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
        assert_eq!(RunMode::parse("roll_call"), Some(RunMode::RollCall));
        assert_eq!(StepStatus::parse("nope"), None);
        assert_eq!(FileOp::parse("delete"), Some(FileOp::Delete));
        assert_eq!(FileOp::parse("Read"), None);
        assert_eq!(StepKind::parse("tool_call"), Some(StepKind::ToolCall));
        assert_eq!(StepKind::parse("model_turn"), None);
    }

    #[test]
    fn transitions() {
        use RunStatus::{Completed, Interrupted, Proposed, Queued, Rejected, Running, Waiting};
        assert!(Proposed.can_transition_to(Queued));
        assert!(Waiting.can_transition_to(Queued), "your limit reset");
        assert!(!Running.can_transition_to(Queued));
        assert!(Running.can_transition_to(Interrupted));
        assert!(Interrupted.can_transition_to(Queued));
        assert!(!Rejected.can_transition_to(Queued));
        assert!(!Completed.can_transition_to(Running));
        assert!(Completed.is_terminal() && !Interrupted.is_terminal());
    }
}
