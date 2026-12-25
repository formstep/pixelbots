//! What a run that only answers may call: one that answers another bot's
//! question (spec §5.5), and a roll call (§6.2). Such a run is offered no
//! other tool, and a call of one is refused at the gate.

use super::{Tool, questions};
use forge_core::run::RunMode;

/// What a roll call is told when it calls a tool that does more than read.
const ROLL_CALL: &str = "Not run: this is a roll call, which only reads. It changes nothing, runs \
    nothing, asks no other bot and starts no work. Answer with what you know or can read.";

/// What a roll call is told when its bot's rules ask you about a call.
pub const ASKS_NOTHING: &str = "Not run: your rules have the person asked about this, and a roll \
    call never asks them. Answer with what you know.";

/// Why a run of `mode` may not call `tool` (none for an MCP server's), as
/// its bot is told; `None` if the mode doesn't keep it from it.
pub fn refused(mode: RunMode, tool: Option<Tool>) -> Option<&'static str> {
    let reads = matches!(
        tool,
        Some(
            Tool::ReadFile
                | Tool::ListFiles
                | Tool::SearchFiles
                | Tool::ReadSkill
                // The lead's alone, which the gate sees to for every mode.
                | Tool::FactoryOverview
        )
    );
    match mode {
        _ if reads => None,
        RunMode::Question if tool == Some(Tool::AskBot) => None,
        RunMode::Question => Some(questions::ANSWER_ONLY),
        RunMode::RollCall => Some(ROLL_CALL),
        RunMode::Interactive
        | RunMode::Automated
        | RunMode::WorkflowStep
        | RunMode::Setup
        | RunMode::Onboarding => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tool there is, so a new one is refused until it's put here.
    #[test]
    fn a_run_that_only_answers_may_only_read_and_a_question_ask_on() {
        const READS: [Tool; 5] = [
            Tool::ReadFile,
            Tool::ListFiles,
            Tool::SearchFiles,
            Tool::ReadSkill,
            Tool::FactoryOverview,
        ];
        for tool in Tool::ALL {
            let reads = READS.contains(&tool);
            let may = |mode| refused(mode, Some(tool)).is_none();
            assert_eq!(may(RunMode::RollCall), reads, "{tool:?}");
            let asks_on = tool == Tool::AskBot;
            assert_eq!(may(RunMode::Question), reads || asks_on, "{tool:?}");
        }
        for &mode in RunMode::ALL {
            let mcp = refused(mode, None);
            assert_eq!(mcp.is_some(), mode.only_answers(), "{mode}: {mcp:?}");
        }
    }
}
