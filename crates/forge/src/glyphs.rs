//! How each status looks: its glyph and its tone.
//!
//! Every status is shown as a glyph and a word, never by color alone (spec
//! §17.1), in the CLI and the TUI alike. The tone is what a status means;
//! the TUI's `Theme` turns it into a color, and the CLI doesn't color at
//! all. The words beside a glyph are the caller's: they differ by place.

use forge_proto::{CheckStatus, RunStatus};

/// What a status means, for its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    /// Going, or fine.
    Good,
    /// Waiting on you, or wants your attention.
    Asks,
    /// Failed, or stopped short.
    Bad,
    /// Finished well: it recedes.
    Done,
    /// Not going and nothing to do: it recedes.
    Quiet,
}

/// A status's glyph and tone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub glyph: &'static str,
    pub tone: StatusTone,
}

const fn look(glyph: &'static str, tone: StatusTone) -> Look {
    Look { glyph, tone }
}

pub fn run(status: RunStatus) -> Look {
    match status {
        RunStatus::Running | RunStatus::Queued => look("●", StatusTone::Good),
        RunStatus::Waiting => look("◆", StatusTone::Asks),
        RunStatus::Completed => look("✓", StatusTone::Done),
        RunStatus::Interrupted | RunStatus::Suspended => look("■", StatusTone::Bad),
        RunStatus::Failed => look("×", StatusTone::Bad),
        // Not `·`: beside the dots that part a line's fields
        // (`developer · ○ run #1 cancelled`) it would read as one left empty.
        RunStatus::Proposed | RunStatus::Cancelled | RunStatus::Rejected => {
            look("○", StatusTone::Quiet)
        }
    }
}

pub fn check(status: CheckStatus) -> Look {
    match status {
        CheckStatus::Ok => look("✓", StatusTone::Good),
        CheckStatus::Warn => look("!", StatusTone::Asks),
        CheckStatus::Fail => look("×", StatusTone::Bad),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No status's glyph is the dot that parts a line's fields.
    #[test]
    fn no_run_status_reads_as_an_empty_field() {
        for &status in RunStatus::ALL {
            assert_ne!(run(status).glyph, "·", "{status}");
        }
    }
}
