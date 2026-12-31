//! The glyph of each status.
//!
//! Every status is shown as a glyph and a word, never by color alone (spec
//! §17.1). The words beside a glyph are the caller's: they differ by place.

use forge_proto::{CheckStatus, Standing};

/// The glyph of what stands so. A blank one is of what waits for others and
/// not for you.
pub fn standing(standing: Standing) -> &'static str {
    match standing {
        Standing::Queued | Standing::Working | Standing::ComingIn => "●",
        Standing::AsksYou | Standing::CanGoOn | Standing::NotStarting | Standing::DidntComeIn => {
            "◆"
        }
        Standing::Finished => "✓",
        Standing::Interrupted | Standing::Paused => "■",
        Standing::Failed => "×",
        Standing::OnNoBranch => "!",
        // Not `·`: beside the dots that part a line's fields
        // (`developer · ○ run #1 cancelled`) it would read as one left empty.
        Standing::Stopped | Standing::NotStarted => "○",
        Standing::WaitsForClaude | Standing::WaitsForCards | Standing::NeedsABot => " ",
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

    /// No glyph is the dot that parts a line's fields.
    #[test]
    fn nothing_reads_as_an_empty_field() {
        for &stands in Standing::ALL {
            assert_ne!(standing(stands), "·", "{stands}");
        }
    }
}
