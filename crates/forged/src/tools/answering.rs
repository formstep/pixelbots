//! What a run that only answers may call: one that answers another bot's
//! question (spec §5.5), and a roll call (§6.2). Such a run is offered no
//! other tool, and a call of one is refused at the gate. So is a write of
//! the project's files in a run of the mode `setup` or `onboarding`: forged
//! starts none, but one of a setup may still wait from when bots had them
//! (ADR 51).

use super::{Tool, questions};
use forge_core::run::RunMode;
use forge_store::runs::Run;

/// What a roll call is told when it calls a tool that does more than read.
const ROLL_CALL: &str = "Not run: this is a roll call, which only reads. It changes nothing, runs \
    nothing, asks no other bot and starts no work. Answer with what you know or can read.";

/// What a run of a setup is told when it would write a project's file.
const SETUP_READS: &str = "Not run: this run began as a setup, which only reads the project's \
    files. Write them in your later work.";

/// What a roll call is told when its bot's rules ask you about a call.
pub const ASKS_NOTHING: &str = "Not run: your rules have the person asked about this, and a roll \
    call never asks them. Answer with what you know.";

/// What the lead is told when its run that passes findings on calls a tool
/// that does anything else.
const PASSES_ON: &str = "Not run: this run only passes on what others should know. It reads, leaves \
    notes and proposes a decision or a term. It changes nothing else, runs nothing, asks nobody \
    and starts no work.";

/// Why `run` may not call `tool` (none for an MCP server's), as its bot is
/// told; `None` if what it's for doesn't keep it from it. A run that passes
/// findings on (ADR 52) is a roll call that may do three things more.
pub fn kept_from(run: &Run, tool: Option<Tool>) -> Option<&'static str> {
    let why = refused(run.mode, tool)?;
    if !run.passes_findings_on() {
        return Some(why);
    }
    match tool {
        Some(Tool::LeaveNote | Tool::ProposeAdr | Tool::ProposeGlossaryTerm) => None,
        _ => Some(PASSES_ON),
    }
}

/// Why a run of `mode` may not call `tool` (none for an MCP server's), as
/// its bot is told; `None` if the mode doesn't keep it from it.
fn refused(mode: RunMode, tool: Option<Tool>) -> Option<&'static str> {
    let reads = matches!(
        tool,
        Some(
            Tool::ReadFile
                | Tool::ListFiles
                | Tool::SearchFiles
                | Tool::ReadSkill
                | Tool::ReadKnowledge
                | Tool::FindMemories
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
        RunMode::Setup | RunMode::Onboarding if tool == Some(Tool::ShowResult) => {
            Some("Not run: a result is only for runs working on a card.")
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
        const READS: [Tool; 9] = [
            Tool::ReadFile,
            Tool::ListFiles,
            Tool::SearchFiles,
            Tool::ReadSkill,
            Tool::ReadKnowledge,
            Tool::FindMemories,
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

    /// Every tool there is, for each kind of roll call: only the lead's run
    /// that passes findings on may do more than read, and only three things.
    #[tokio::test]
    async fn a_run_that_passes_findings_on_may_read_leave_notes_and_propose_knowledge() {
        use crate::testing::{forged_with_factory, new_run};
        use forge_store::runs::{NewRun, StartedBy, insert};
        const MORE: [Tool; 3] = [Tool::LeaveNote, Tool::ProposeAdr, Tool::ProposeGlossaryTerm];
        let (_home, _daemon, host) = forged_with_factory().await;
        let made = host.write(1, |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            let source = insert(tx, new_run("source", "developer", "all"))?;
            let mut roll_call = |id, started_by| {
                let new = NewRun {
                    mode: RunMode::RollCall,
                    started_by,
                    ..new_run(id, "lead", "all")
                };
                insert(tx, new)
            };
            Ok([
                roll_call("passes", StartedBy::Findings(&source))?,
                roll_call("report", StartedBy::Report)?,
                roll_call("yours", StartedBy::Message("m"))?,
            ])
        });
        let [passes, report, yours] = made.await.expect("the runs are made");
        for tool in Tool::ALL {
            let reads = refused(RunMode::RollCall, Some(tool)).is_none();
            let may = |run| kept_from(run, Some(tool)).is_none();
            assert_eq!(may(&passes), reads || MORE.contains(&tool), "{tool:?}");
            assert_eq!((may(&report), may(&yours)), (reads, reads), "{tool:?}");
        }
        assert_eq!(kept_from(&passes, None), Some(PASSES_ON), "an MCP server's");
        assert_eq!(kept_from(&report, None), Some(ROLL_CALL));
    }

    #[test]
    fn what_is_of_a_card_never_widens_a_restricted_run_mode() {
        for &mode in RunMode::ALL {
            let works = matches!(
                mode,
                RunMode::Interactive | RunMode::Automated | RunMode::WorkflowStep
            );
            for tool in [Tool::ReadCardComments, Tool::ShowResult] {
                assert_eq!(refused(mode, Some(tool)).is_none(), works, "{mode}");
            }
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
