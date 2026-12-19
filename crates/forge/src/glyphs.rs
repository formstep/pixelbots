//! How each status looks: its glyph and its tone.
//!
//! Every status is shown as a glyph and a word, never by color alone (spec
//! §17.1), in the CLI and the TUI alike. The tone is what a status means;
//! the TUI's `Theme` turns it into a color, and the CLI doesn't color at
//! all. The words beside a glyph are the caller's: they differ by place.

use forge_proto::{BotStatus, CheckStatus, RunStatus};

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

/// How a bot's status looks beside its spark (spec §17.2, §17.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotLook {
    /// The badge right of a still spark. None for a working bot, whose
    /// spark spins instead, nor for an idle one or one asking you, whose
    /// words say it.
    pub badge: Option<char>,
    /// The tone of the badge and of the words that say what it's doing.
    pub tone: StatusTone,
}

pub fn bot(status: BotStatus) -> BotLook {
    let (badge, tone) = match status {
        BotStatus::Running => (None, StatusTone::Good),
        BotStatus::Waiting => (None, StatusTone::Asks),
        BotStatus::Interrupted => (Some('■'), StatusTone::Bad),
        BotStatus::Queued => (Some('…'), StatusTone::Quiet),
        BotStatus::Idle => (None, StatusTone::Quiet),
    };
    BotLook { badge, tone }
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

    /// An interrupted bot's badge is its run's glyph, so the board can
    /// leave it off where the card's words already show it.
    #[test]
    fn an_interrupted_bot_has_its_runs_glyph() {
        let badge = bot(BotStatus::Interrupted).badge.map(String::from);
        assert_eq!(badge.as_deref(), Some(run(RunStatus::Interrupted).glyph));
        assert_eq!(
            bot(BotStatus::Interrupted).tone,
            run(RunStatus::Interrupted).tone
        );
    }
}
