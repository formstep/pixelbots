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
        // Not `·`: beside the dots that part a line's fields
        // (`developer · ○ run #1 cancelled`) it would read as one left empty.
        RunStatus::Proposed | RunStatus::Cancelled | RunStatus::Rejected => "○",
    }
}

pub fn check(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Ok => "✓",
        CheckStatus::Warn => "!",
        CheckStatus::Fail => "×",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No status's glyph is the dot that parts a line's fields.
    #[test]
    fn no_run_status_reads_as_an_empty_field() {
        for &status in RunStatus::ALL {
            assert_ne!(run(status), "·", "{status}");
        }
    }
}
