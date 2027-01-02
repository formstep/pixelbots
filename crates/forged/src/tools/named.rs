//! The tools of Forge's own by name: the permission each needs, whether it
//! changes something, and what the model is told about it.

use super::{
    board, bots, card_comments, files, knowledge, memory, notes, overview, project_files, projects,
    questions, results, skills,
};
use forge_core::board::BoardAction;
use forge_core::board::columns::Columns;
use forge_core::conversation::ToolSpec;
use forge_core::run::FileOp;
use serde_json::json;

/// A tool, by the name the model calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    ReadFile,
    ListFiles,
    SearchFiles,
    WriteFile,
    EditFile,
    DeleteFile,
    RunCommand,
    CreateCard,
    CreateReadyCard,
    CommentOnCard,
    ReadCardComments,
    MoveCard,
    EditCard,
    ReadSkill,
    ReadKnowledge,
    ProposeSkillChange,
    ProposeNewSkill,
    ProposeBrief,
    ProposeGlossaryTerm,
    ProposeAdr,
    SaveMemory,
    DropMemory,
    JudgeMemories,
    FindMemories,
    LeaveNote,
    ListKeptFiles,
    ReadKeptFile,
    WriteKeptFile,
    RemoveKeptFile,
    ShowResult,
    AskBot,
    AskYou,
    FactoryOverview,
    ProposeProject,
    ChangeProject,
    ReadBot,
    ProposeBot,
    ChangeBot,
    CreateCardInProject,
    MoveCardToProject,
}

/// The permission a call needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// `[permissions.files]` in `bot.toml`.
    Files(FileOp),
    /// The command rules, for each command in the line.
    Command,
    /// `[permissions.board]` in `bot.toml`.
    Board(BoardAction),
    /// None: the bot's own skills, offered when it lists some.
    Skills,
    /// None: what the factory's bots share, which every run may read
    /// (ADR 67).
    Knowledge,
    /// None: the bot's own memory, saved freely (spec §5.4), and its
    /// notes to other bots (§5.5).
    Own,
    /// None: the project's own files (ADR 55), which every run reads and
    /// a run that does work writes.
    ProjectFiles,
    /// None: only the run's trusted working card, checked on each read.
    CurrentCard,
    /// None: a question to another bot, within depth (§5.5).
    Ask,
    /// None: a question to you, which only your answer settles (§5.5).
    You,
    /// None: the factory's lead alone (ADR 48), whatever a bot's rules say.
    Lead,
    /// `projects = "ask"` in `bot.toml`, in a run your own message started
    /// (ADR 50).
    Projects,
    /// `bots = "ask"` in `bot.toml`, in a run your own message started
    /// (ADR 51).
    Bots,
    /// What [`Self::Projects`] needs, and `[permissions.board]` for the same on its own board.
    AnyBoard(BoardAction),
}

/// What a call of a tool does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    /// It reads, and changes nothing.
    Reads,
    /// It may change something, or start work.
    Changes,
}

impl Tool {
    pub const ALL: [Self; 40] = [
        Self::ReadFile,
        Self::ListFiles,
        Self::SearchFiles,
        Self::WriteFile,
        Self::EditFile,
        Self::DeleteFile,
        Self::RunCommand,
        Self::CreateCard,
        Self::CreateReadyCard,
        Self::CommentOnCard,
        Self::ReadCardComments,
        Self::MoveCard,
        Self::EditCard,
        Self::ReadSkill,
        Self::ReadKnowledge,
        Self::ProposeSkillChange,
        Self::ProposeNewSkill,
        Self::ProposeBrief,
        Self::ProposeGlossaryTerm,
        Self::ProposeAdr,
        Self::SaveMemory,
        Self::DropMemory,
        Self::JudgeMemories,
        Self::FindMemories,
        Self::LeaveNote,
        Self::ListKeptFiles,
        Self::ReadKeptFile,
        Self::WriteKeptFile,
        Self::RemoveKeptFile,
        Self::ShowResult,
        Self::AskBot,
        Self::AskYou,
        Self::FactoryOverview,
        Self::ProposeProject,
        Self::ChangeProject,
        Self::ReadBot,
        Self::ProposeBot,
        Self::ChangeBot,
        Self::CreateCardInProject,
        Self::MoveCardToProject,
    ];

    /// Its name, the permission a call needs and what one does: all three
    /// here, so a new tool doesn't build until each is said.
    fn facts(self) -> (&'static str, Access, Effect) {
        use Access::{
            AnyBoard, Ask, Board, Bots, Command, CurrentCard, Files, Knowledge, Lead, Own,
            ProjectFiles, Projects, Skills, You,
        };
        use Effect::{Changes, Reads};
        match self {
            Self::ReadFile => ("read_file", Files(FileOp::Read), Reads),
            Self::ListFiles => ("list_files", Files(FileOp::Read), Reads),
            Self::SearchFiles => ("search_files", Files(FileOp::Read), Reads),
            Self::WriteFile => ("write_file", Files(FileOp::Write), Changes),
            Self::EditFile => ("edit_file", Files(FileOp::Write), Changes),
            Self::DeleteFile => ("delete_file", Files(FileOp::Delete), Changes),
            Self::RunCommand => ("run_command", Command, Changes),
            Self::CreateCard => ("create_card", Board(BoardAction::CreateCard), Changes),
            Self::CreateReadyCard => ("create_ready_card", Board(BoardAction::ReadyCard), Changes),
            Self::CommentOnCard => ("comment_on_card", Board(BoardAction::Comment), Changes),
            Self::ReadCardComments => ("read_card_comments", CurrentCard, Reads),
            Self::MoveCard => ("move_card", Board(BoardAction::MoveCard), Changes),
            Self::EditCard => ("edit_card", Board(BoardAction::EditCard), Changes),
            Self::ReadSkill => ("read_skill", Skills, Reads),
            Self::ReadKnowledge => ("read_knowledge", Knowledge, Reads),
            Self::ProposeNewSkill => ("propose_new_skill", Own, Changes),
            Self::ProposeSkillChange => ("propose_skill_change", Skills, Changes),
            // Offered by its rule; the proposal is itself the ask.
            Self::ProposeBrief => ("propose_brief", Board(BoardAction::ProposeBrief), Changes),
            Self::ProposeGlossaryTerm => (
                "propose_glossary_term",
                Board(BoardAction::ProposeGlossaryTerm),
                Changes,
            ),
            Self::ProposeAdr => ("propose_adr", Board(BoardAction::ProposeAdr), Changes),
            Self::SaveMemory => ("save_memory", Own, Changes),
            Self::DropMemory => ("drop_memory", Own, Changes),
            Self::JudgeMemories => ("judge_memories", Own, Changes),
            Self::FindMemories => ("find_memories", Own, Reads),
            Self::LeaveNote => ("leave_note", Own, Changes),
            Self::ListKeptFiles => ("list_kept_files", ProjectFiles, Reads),
            Self::ReadKeptFile => ("read_kept_file", ProjectFiles, Reads),
            Self::WriteKeptFile => ("write_kept_file", ProjectFiles, Changes),
            Self::RemoveKeptFile => ("remove_kept_file", ProjectFiles, Changes),
            Self::ShowResult => ("show_result", CurrentCard, Changes),
            Self::AskBot => ("ask_bot", Ask, Changes),
            Self::AskYou => ("ask_you", You, Changes),
            Self::FactoryOverview => ("factory_overview", Lead, Reads),
            // Each proposal is itself the ask.
            Self::ProposeProject => ("propose_project", Projects, Changes),
            Self::ChangeProject => ("change_project", Projects, Changes),
            Self::ReadBot => ("read_bot", Bots, Reads),
            Self::ProposeBot => ("propose_bot", Bots, Changes),
            Self::ChangeBot => ("change_bot", Bots, Changes),
            Self::CreateCardInProject => (
                "create_card_in_project",
                AnyBoard(BoardAction::CreateCard),
                Changes,
            ),
            Self::MoveCardToProject => (
                "move_card_to_project",
                AnyBoard(BoardAction::MoveCard),
                Changes,
            ),
        }
    }

    pub fn name(self) -> &'static str {
        self.facts().0
    }

    pub fn access(self) -> Access {
        self.facts().1
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// Whether a call changes something. A side-effecting call whose outcome
    /// is unknown after a crash is never run again by itself (spec §7.4).
    pub fn side_effect(self) -> bool {
        self.facts().2 == Effect::Changes
    }

    /// What the model is told about the tool, in a run whose board has
    /// `columns`.
    pub fn spec(self, columns: &Columns) -> ToolSpec {
        let on_the_board = |action| {
            let (description, parameters) = board::spec(action, columns);
            ToolSpec {
                name: self.name().to_string(),
                description: description.into_owned(),
                parameters,
            }
        };
        let (description, parameters) = match self {
            Self::CreateCard => return on_the_board(BoardAction::CreateCard),
            Self::CreateReadyCard => return on_the_board(BoardAction::ReadyCard),
            Self::CommentOnCard => return on_the_board(BoardAction::Comment),
            Self::MoveCard => return on_the_board(BoardAction::MoveCard),
            Self::EditCard => return on_the_board(BoardAction::EditCard),
            Self::ReadSkill => skills::spec(),
            Self::ReadKnowledge => knowledge::reading::spec(),
            Self::ProposeSkillChange => skills::propose_spec(),
            Self::ProposeNewSkill => skills::creation::spec(),
            Self::ProposeBrief => return on_the_board(BoardAction::ProposeBrief),
            Self::ProposeGlossaryTerm => return on_the_board(BoardAction::ProposeGlossaryTerm),
            Self::ProposeAdr => return on_the_board(BoardAction::ProposeAdr),
            Self::SaveMemory => memory::spec(),
            Self::DropMemory => memory::drop_spec(),
            Self::JudgeMemories => memory::judge::spec(),
            Self::FindMemories => memory::find::spec(),
            Self::LeaveNote => notes::spec(),
            Self::ListKeptFiles => project_files::list_spec(),
            Self::ReadKeptFile => project_files::read_spec(),
            Self::WriteKeptFile => project_files::write_spec(),
            Self::RemoveKeptFile => project_files::remove_spec(),
            Self::ShowResult => results::spec(),
            Self::AskBot => questions::spec(),
            Self::AskYou => questions::you::spec(),
            Self::FactoryOverview => overview::spec(),
            Self::ProposeProject => projects::propose_spec(),
            Self::ChangeProject => projects::change_spec(),
            Self::ReadBot => bots::read_spec(),
            Self::ProposeBot => bots::propose_spec(),
            Self::ChangeBot => bots::change_spec(),
            Self::CreateCardInProject => board::elsewhere::new_spec(),
            Self::MoveCardToProject => board::elsewhere::move_spec(),
            Self::ReadCardComments => card_comments::spec(),
            Self::ReadFile => files::read::spec(),
            Self::ListFiles => files::list::spec(),
            Self::SearchFiles => files::search::spec(),
            Self::EditFile => files::edit::spec(),
            Self::WriteFile => files::write_spec(),
            Self::DeleteFile => files::delete_spec(),
            Self::RunCommand => run_command_spec(),
        };
        ToolSpec {
            name: self.name().to_string(),
            description: description.to_string(),
            parameters,
        }
    }
}

fn run_command_spec() -> (&'static str, serde_json::Value) {
    (
        "Run a command in the project folder, without a shell: words, quotes, `|`, \
         `&&`, `||`, `;` and redirects (`<`, `>`, `>>`, `2>`, `2>&1`) work; variables, \
         globs, `~` and subshells don't. Every command in the line must be allowed for \
         you. stdin is closed and CI=1 is set. You see the start and end of the output \
         and the exit code. For files use read_file, list_files, search_files, \
         edit_file and write_file, not `cat`, `ls`, `grep` or `sed`: your file \
         permissions decide them, while a command needs a rule of its own.",
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "The command line, e.g. `cargo test --test orders`" },
                "reason": { "type": "string", "description": "Why you need it, shown to the person if it needs permission" },
                "cwd": { "type": "string", "description": "Folder to run in, relative to the project folder; default `.`. A redirect's relative file starts there too" }
            },
            "required": ["command"],
            "additionalProperties": false
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_specs_match() {
        for tool in Tool::ALL {
            assert_eq!(Tool::from_name(tool.name()), Some(tool));
            let spec = tool.spec(Columns::five());
            assert_eq!(spec.name, tool.name());
            assert_eq!(spec.parameters["type"], "object");
        }
        assert_eq!(Tool::from_name("Read_File"), None);
        // A bot that runs `cat` or `grep` is asked each time: the command
        // tool names every tool that reads or writes files instead.
        let command = Tool::RunCommand.spec(Columns::five()).description;
        for tool in Tool::ALL {
            if let Access::Files(FileOp::Read | FileOp::Write) = tool.access() {
                assert!(command.contains(tool.name()), "{}", tool.name());
            }
        }
        assert!(Tool::WriteFile.side_effect() && !Tool::ListFiles.side_effect());
        assert!(Tool::RunCommand.side_effect());
        assert_eq!(Tool::RunCommand.access(), Access::Command);
        for tool in [
            Tool::CreateCard,
            Tool::CommentOnCard,
            Tool::MoveCard,
            Tool::EditCard,
        ] {
            assert!(tool.side_effect(), "{}", tool.name());
        }
        assert_eq!(
            [Tool::MoveCard.access(), Tool::EditCard.access()],
            [
                Access::Board(BoardAction::MoveCard),
                Access::Board(BoardAction::EditCard)
            ]
        );
        assert_eq!(
            Tool::CommentOnCard.access(),
            Access::Board(BoardAction::Comment)
        );
    }

    /// Every other tool changes something, so a call of it that forged
    /// stopped in the middle of is never run again by itself.
    #[test]
    fn only_these_tools_change_nothing() {
        let mut reads = Tool::ALL.to_vec();
        reads.retain(|tool| !tool.side_effect());
        assert_eq!(
            reads,
            [
                Tool::ReadFile,
                Tool::ListFiles,
                Tool::SearchFiles,
                Tool::ReadCardComments,
                Tool::ReadSkill,
                Tool::ReadKnowledge,
                Tool::FindMemories,
                Tool::ListKeptFiles,
                Tool::ReadKeptFile,
                Tool::FactoryOverview,
                Tool::ReadBot
            ]
        );
    }
}
