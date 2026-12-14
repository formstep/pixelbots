//! The glyph beside each status. Every status is shown as a glyph and a word,
//! never by color alone (spec §17.1), in the CLI and the TUI alike.

use forge_proto::{CheckStatus, RunStatus};

pub fn run(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Running | RunStatus::Queued => "●",
        RunStatus::Waiting => "◆",
        RunStatus::Completed => "✓",
        RunStatus::Interrupted | RunStatus::Suspended => "■",
        RunStatus::Failed => "×",
        RunStatus::Proposed | RunStatus::Cancelled | RunStatus::Rejected => "·",
    }
}

pub fn check(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Ok => "✓",
        CheckStatus::Warn => "!",
        CheckStatus::Fail => "×",
    }
}
