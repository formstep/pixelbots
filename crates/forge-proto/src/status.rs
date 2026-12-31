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
        pub enum $name { $($(#[$vmeta])* #[serde(rename = $text)] $variant),+ }

        impl $name {
            /// Every value, in declaration order.
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                // `pad`, so widths like `{:<8}` line up columns.
                f.pad(self.as_str())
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

wire_enum!(
    /// What starts a routine's bot (spec §9.1).
    TriggerKind {
        Commit => "commit",
        PullRequest => "pull_request",
        Schedule => "schedule",
        ErrorSource => "error_source",
        Card => "card",
        RunFinished => "run_finished",
    }
);

wire_enum!(
    /// Whether a routine runs on this Mac.
    RoutineSwitch {
        On => "on",
        /// You switched it off.
        Off => "off",
        /// It switched itself off, after too many failures in a row.
        Tripped => "tripped",
    }
);

wire_enum!(
    /// What an event did to a routine it was for.
    FireOutcome {
        /// It started a run.
        Started => "started",
        /// Its runs had used what they may in a day.
        OverBudget => "over_budget",
        /// The run that caused it was as deep as they go.
        TooDeep => "too_deep",
        /// The factory's runs had used what they may in a day.
        FactoryOverBudget => "factory_over_budget",
        /// Its project isn't there, or its folder isn't on this Mac.
        NoProject => "no_project",
        /// Its workflow couldn't start a run, as forged said why.
        Refused => "refused",
    }
);

wire_enum!(
    /// What a document of Knowledge is (spec §10.2).
    ArtifactKind {
        Glossary => "glossary",
        Decision => "decision",
        Brief => "brief",
        Product => "product",
        Design => "design",
    }
);

impl GrantScope {
    /// Whether the answer keeps a rule beyond this one call.
    pub fn keeps(self) -> bool {
        matches!(self, Self::Run | Self::Mac | Self::Team)
    }
}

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
        /// For your Claude limit to reset.
        Provider => "provider",
        /// For your word that it may go on: your Claude limit has reset.
        GoOn => "go_on",
        /// For another bot's answer to its question.
        Question => "question",
        /// For Claude Code to start: it was started, and says nothing.
        Start => "start",
        /// For your answer to its question.
        You => "you",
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
    /// Where a workflow run is (spec §9.2).
    WorkflowStatus {
        Running => "running",
        /// Waiting for your OK at a gate: only your answer moves it.
        WaitingGate => "waiting_gate",
        /// Waiting for you: a step failed its attempts, or you stopped one.
        Paused => "paused",
        Completed => "completed",
        Failed => "failed",
        Cancelled => "cancelled",
    }
);

wire_enum!(
    /// Where one attempt at a workflow step is.
    AttemptStatus {
        Running => "running",
        Passed => "passed",
        Failed => "failed",
        /// You stopped its run.
        Stopped => "stopped",
    }
);

wire_enum!(
    /// What one journaled step did (spec §7.4).
    StepKind {
        ModelCall => "model_call",
        ToolCall => "tool_call",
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
    /// How a run, a bot or a card stands, in one word (spec §17.2). forged
    /// works it out, and a client shows its own mark, color and word for it.
    /// Those from `WaitsForCards` on are a card's only.
    Standing {
        /// It hasn't begun: another run has its place.
        Queued => "queued",
        /// It's at work, or waits for another bot's answer.
        Working => "working",
        /// It goes on once you answer.
        AsksYou => "asks_you",
        /// Your Claude limit has reset, and it goes on once you say so.
        CanGoOn => "can_go_on",
        /// It goes on once your Claude limit resets.
        WaitsForClaude => "waits_for_claude",
        /// Claude Code was started and says nothing.
        NotStarting => "not_starting",
        Finished => "finished",
        Failed => "failed",
        /// You stopped it.
        Stopped => "stopped",
        /// You said no to it before it began.
        NotStarted => "not_started",
        /// It's held, and goes on by itself or once you let it.
        Paused => "paused",
        /// forged died under it, and you say whether it goes on.
        Interrupted => "interrupted",
        /// It starts once the cards in its `waits_for` are done.
        WaitsForCards => "waits_for_cards",
        /// It's where a card's bot starts, and has none.
        NeedsABot => "needs_a_bot",
        /// It can't start: your checkout, its `on_no_branch`, is on none.
        OnNoBranch => "on_no_branch",
        /// Its work comes into your branch, as its `coming` says.
        ComingIn => "coming_in",
        /// Its work didn't come in twice, and you say what now.
        DidntComeIn => "didnt_come_in",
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

wire_enum!(
    /// What an approval asks (spec §3 *Waiting item*).
    ApprovalKind {
        RunStart => "run_start",
        Permission => "permission",
        Gate => "gate",
        Interrupted => "interrupted",
        Proposal => "proposal",
        Trust => "trust",
        Reconnect => "reconnect",
        Escalation => "escalation",
        Budget => "budget",
        Mention => "mention",
        SkillChange => "skill_change",
        McpTools => "mcp_tools",
        Brief => "brief",
        Term => "term",
        Decision => "decision",
        Done => "done",
        Question => "question",
        Plan => "plan",
        ProjectChange => "project_change",
        NewBot => "new_bot",
        BotChange => "bot_change",
        ReadCode => "read_code",
    }
);

wire_enum!(
    /// Where an approval is.
    ApprovalStatus {
        Pending => "pending",
        Approved => "approved",
        Rejected => "rejected",
        /// Nobody answered before its run ended.
        Expired => "expired",
        /// A newer approval took its place.
        Superseded => "superseded",
    }
);

wire_enum!(
    /// Your answer to a permission ask (spec §8.4).
    GrantScope {
        /// This one call.
        Once => "once",
        /// Every matching call in this run.
        Run => "run",
        /// Always, for this bot, on this Mac.
        Mac => "mac",
        /// Always, shared with the team: a proposal to the bot's `bot.toml`.
        Team => "team",
        Deny => "deny",
    }
);

wire_enum!(
    /// What a file tool does.
    FileOp {
        Read => "read",
        Write => "write",
        Delete => "delete",
    }
);

wire_enum!(
    /// Who sees a message (spec §6.2, §6.5).
    Visibility {
        /// Everyone, bots included.
        All => "all",
        /// You only, until you share it: your shell output.
        Humans => "humans",
    }
);

wire_enum!(
    /// Why a git snapshot was saved: before a destructive command of this
    /// kind, or before a restore (spec §8.6).
    SnapshotKind {
        ResetHard => "reset_hard",
        Clean => "clean",
        DiscardChanges => "discard_changes",
        ForcePush => "force_push",
        DeleteBranch => "delete_branch",
        DropStash => "drop_stash",
        DropReflog => "drop_reflog",
        DeleteRef => "delete_ref",
        Restore => "restore",
    }
);

wire_enum!(
    /// Which of a run's budgets ran out (spec §7.3).
    Budget {
        Tokens => "tokens",
        ToolCalls => "tool_calls",
        WallTime => "wall_time",
    }
);

wire_enum!(
    /// How a factory file changed outside Forge (spec §8.6).
    TrustChange {
        Changed => "changed",
        New => "new",
        Deleted => "deleted",
    }
);

wire_enum!(
    /// A board's columns, left to right (spec §10.1).
    CardColumn {
        Backlog => "backlog",
        Ready => "ready",
        InProgress => "in_progress",
        Review => "review",
        Done => "done",
    }
);

wire_enum!(
    /// How soon a card matters.
    CardPriority {
        Low => "low",
        Normal => "normal",
        High => "high",
        Urgent => "urgent",
    }
);

wire_enum!(
    /// Where a piece of content came from, and so how far it's trusted
    /// (spec §16.1).
    Trust {
        You => "you",
        Factory => "factory",
        Bot => "bot",
        External => "external",
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    /// The strings each value has on the wire.
    fn wire_strings<T: Serialize>(all: &[T]) -> Vec<String> {
        all.iter()
            .map(|v| match serde_json::to_value(v).expect("serializes") {
                serde_json::Value::String(s) => s,
                other => panic!("not a string: {other}"),
            })
            .collect()
    }

    #[test]
    fn routines_wire_strings_are_pinned() {
        assert_eq!(
            wire_strings(TriggerKind::ALL),
            [
                "commit",
                "pull_request",
                "schedule",
                "error_source",
                "card",
                "run_finished"
            ]
        );
        assert_eq!(wire_strings(RoutineSwitch::ALL), ["on", "off", "tripped"]);
        assert_eq!(
            wire_strings(FireOutcome::ALL),
            [
                "started",
                "over_budget",
                "too_deep",
                "factory_over_budget",
                "no_project",
                "refused"
            ]
        );
    }

    #[test]
    fn how_something_stands_is_pinned() {
        assert_eq!(
            wire_strings(Standing::ALL),
            [
                "queued",
                "working",
                "asks_you",
                "can_go_on",
                "waits_for_claude",
                "not_starting",
                "finished",
                "failed",
                "stopped",
                "not_started",
                "paused",
                "interrupted",
                "waits_for_cards",
                "needs_a_bot",
                "on_no_branch",
                "coming_in",
                "didnt_come_in"
            ]
        );
        refuses::<Standing>("working");
    }

    #[test]
    fn a_waits_reasons_are_pinned() {
        assert_eq!(
            wire_strings(WaitReason::ALL),
            [
                "permission",
                "gate",
                "budget",
                "provider",
                "go_on",
                "question",
                "start",
                "you"
            ]
        );
    }

    #[test]
    fn wire_strings_are_pinned() {
        assert_eq!(
            wire_strings(RunStatus::ALL),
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
            wire_strings(StepStatus::ALL),
            ["started", "finished", "unknown", "failed"]
        );
        assert_eq!(wire_strings(StepKind::ALL), ["model_call", "tool_call"]);
        assert_eq!(
            wire_strings(BotStatus::ALL),
            ["idle", "queued", "running", "waiting", "interrupted"]
        );
        assert_eq!(wire_strings(CheckStatus::ALL), ["ok", "warn", "fail"]);
        assert_eq!(wire_strings(FactoryState::ALL), ["ok", "degraded"]);
        assert_eq!(
            wire_strings(ApprovalKind::ALL),
            [
                "run_start",
                "permission",
                "gate",
                "interrupted",
                "proposal",
                "trust",
                "reconnect",
                "escalation",
                "budget",
                "mention",
                "skill_change",
                "mcp_tools",
                "brief",
                "term",
                "decision",
                "done",
                "question",
                "plan",
                "project_change",
                "new_bot",
                "bot_change",
                "read_code"
            ]
        );
        assert_eq!(
            wire_strings(ApprovalStatus::ALL),
            ["pending", "approved", "rejected", "expired", "superseded"]
        );
        assert_eq!(
            wire_strings(GrantScope::ALL),
            ["once", "run", "mac", "team", "deny"]
        );
        assert_eq!(wire_strings(FileOp::ALL), ["read", "write", "delete"]);
        assert_eq!(
            wire_strings(Budget::ALL),
            ["tokens", "tool_calls", "wall_time"]
        );
        assert_eq!(
            wire_strings(TrustChange::ALL),
            ["changed", "new", "deleted"]
        );
        assert_eq!(wire_strings(Visibility::ALL), ["all", "humans"]);
        assert_eq!(
            wire_strings(CardColumn::ALL),
            ["backlog", "ready", "in_progress", "review", "done"]
        );
        assert_eq!(
            wire_strings(CardPriority::ALL),
            ["low", "normal", "high", "urgent"]
        );
        assert_eq!(
            wire_strings(Trust::ALL),
            ["you", "factory", "bot", "external"]
        );
        assert_eq!(
            wire_strings(SnapshotKind::ALL),
            [
                "reset_hard",
                "clean",
                "discard_changes",
                "force_push",
                "delete_branch",
                "drop_stash",
                "drop_reflog",
                "delete_ref",
                "restore"
            ]
        );
    }

    #[test]
    fn artifact_kinds_are_pinned() {
        assert_eq!(
            wire_strings(ArtifactKind::ALL),
            ["glossary", "decision", "brief", "product", "design"]
        );
    }

    /// Every wire type refuses unknown words and the wrong case.
    fn refuses<T: serde::de::DeserializeOwned + fmt::Debug>(known: &str) {
        for bad in ["exploded", "", &known.to_uppercase(), &format!("{known} ")] {
            let json = serde_json::to_string(bad).expect("a JSON string");
            serde_json::from_str::<T>(&json).unwrap_err();
        }
        let json = serde_json::to_string(known).expect("a JSON string");
        serde_json::from_str::<T>(&json).expect("the known word parses");
    }

    #[test]
    fn unknown_strings_are_refused() {
        refuses::<RunStatus>("interrupted");
        refuses::<SnapshotKind>("reset_hard");
        refuses::<Visibility>("humans");
        refuses::<WaitReason>("permission");
        refuses::<StepStatus>("unknown");
        refuses::<StepKind>("tool_call");
        refuses::<BotStatus>("running");
        refuses::<CheckStatus>("warn");
        refuses::<FactoryState>("degraded");
        refuses::<ApprovalKind>("permission");
        refuses::<ApprovalStatus>("pending");
        refuses::<GrantScope>("once");
        refuses::<FileOp>("delete");
        refuses::<Budget>("tool_calls");
        refuses::<TrustChange>("deleted");
        refuses::<CardColumn>("in_progress");
        refuses::<CardPriority>("urgent");
        refuses::<Trust>("external");
        refuses::<WorkflowStatus>("paused");
        refuses::<AttemptStatus>("stopped");
    }

    #[test]
    fn workflow_wire_strings_are_pinned() {
        assert_eq!(
            wire_strings(WorkflowStatus::ALL),
            [
                "running",
                "waiting_gate",
                "paused",
                "completed",
                "failed",
                "cancelled"
            ]
        );
        assert_eq!(
            wire_strings(AttemptStatus::ALL),
            ["running", "passed", "failed", "stopped"]
        );
    }

    #[test]
    fn display_honors_widths() {
        assert_eq!(format!("{:<8}|", StepStatus::Failed), "failed  |");
        assert_eq!(format!("{:>9}", RunStatus::Queued), "   queued");
    }
}
