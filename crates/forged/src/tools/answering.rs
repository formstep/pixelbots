//! What a run that only answers may call: one that answers another bot's
//! question (spec §5.5), and a roll call (§6.2). Such a run is offered no
//! other tool, and a call of one is refused at the gate. So is a write of
//! the project's files in a run of the mode `setup` or `onboarding`: forged
//! starts none, but one of a setup may still wait from when bots had them
//! (ADR 51).

use super::{Tool, questions};
use forge_core::run::RunMode;

/// What a roll call is told when it calls a tool that does more than read.
const ROLL_CALL: &str = "Not run: this is a roll call, which only reads. It changes nothing, runs \
    nothing, asks no other bot and starts no work. Answer with what you know or can read.";

/// What a run of a setup is told when it would write a project's file.
const SETUP_READS: &str = "Not run: this run began as a setup, which only reads the project's \
    files. Write them in your later work.";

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
                | Tool::ListKeptFiles
                | Tool::ReadKeptFile
                // The lead's alone, which the gate sees to for every mode.
                | Tool::FactoryOverview
        )
    );
    match mode {
        RunMode::Setup | RunMode::Onboarding if tool == Some(Tool::ReadCardComments) => {
            Some("Not run: card comments are only for runs working on a card.")
        }
        _ if reads => None,
        RunMode::Question if tool == Some(Tool::AskBot) => None,
        RunMode::Question => Some(questions::ANSWER_ONLY),
        RunMode::RollCall => Some(ROLL_CALL),
        RunMode::Setup | RunMode::Onboarding
            if matches!(tool, Some(Tool::WriteKeptFile | Tool::RemoveKeptFile)) =>
        {
            Some(SETUP_READS)
        }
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
        const READS: [Tool; 7] = [
            Tool::ReadFile,
            Tool::ListFiles,
            Tool::SearchFiles,
            Tool::ReadSkill,
            Tool::ListKeptFiles,
            Tool::ReadKeptFile,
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

    #[test]
    fn the_card_reader_never_widens_a_restricted_run_mode() {
        for &mode in RunMode::ALL {
            let works = matches!(
                mode,
                RunMode::Interactive | RunMode::Automated | RunMode::WorkflowStep
            );
            assert_eq!(
                refused(mode, Some(Tool::ReadCardComments)).is_none(),
                works,
                "{mode}"
            );
        }
    }

    /// Who writes a project's files (ADR 55, point 6); every run reads them.
    #[test]
    fn a_project_file_is_written_in_a_chat_by_a_routine_and_by_a_workflows_step() {
        let writes = [
            RunMode::Interactive,
            RunMode::Automated,
            RunMode::WorkflowStep,
        ];
        for &mode in RunMode::ALL {
            let may = |tool| refused(mode, Some(tool)).is_none();
            for tool in [Tool::WriteKeptFile, Tool::RemoveKeptFile] {
                assert_eq!(may(tool), writes.contains(&mode), "{mode}: {tool:?}");
            }
            assert!(
                may(Tool::ListKeptFiles) && may(Tool::ReadKeptFile),
                "{mode}"
            );
        }
    }
}
