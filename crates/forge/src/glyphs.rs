//! How each status looks: its glyph and its tone.
//!
//! Every status is shown as a glyph and a word, never by color alone (spec
//! §17.1), in the CLI and the TUI alike. The tone is what a status means;
//! the TUI's `Theme` turns it into a color, and the CLI doesn't color at
//! all. The words beside a glyph are the caller's: they differ by place.

use forge_proto::{CheckStatus, Standing};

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

/// How what stands so looks. A blank mark is of what waits for others and
/// not for you.
pub fn standing(standing: Standing) -> Look {
    match standing {
        Standing::Queued | Standing::Working | Standing::ComingIn => look("●", StatusTone::Good),
        Standing::AsksYou | Standing::CanGoOn | Standing::NotStarting | Standing::DidntComeIn => {
            look("◆", StatusTone::Asks)
        }
        Standing::Finished => look("✓", StatusTone::Done),
        Standing::Interrupted | Standing::Paused => look("■", StatusTone::Bad),
        Standing::Failed => look("×", StatusTone::Bad),
        Standing::OnNoBranch => look("!", StatusTone::Bad),
        // Not `·`: beside the dots that part a line's fields
        // (`developer · ○ run #1 cancelled`) it would read as one left empty.
        Standing::Stopped | Standing::NotStarted => look("○", StatusTone::Quiet),
        Standing::WaitsForClaude | Standing::WaitsForCards => look(" ", StatusTone::Quiet),
        Standing::NeedsABot => look(" ", StatusTone::Asks),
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

    /// No glyph is the dot that parts a line's fields.
    #[test]
    fn nothing_reads_as_an_empty_field() {
        for &stands in Standing::ALL {
            assert_ne!(standing(stands).glyph, "·", "{stands}");
        }
    }
}
