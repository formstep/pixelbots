//! The tools a bot can call (spec §7.1, §8, §10.1): their names, what the
//! model is told about them, and running them.
//!
//! The agent loop journals every call as a step and checks its permission
//! first; this module parses a call and does the work. The file and command
//! tools work in the run's project folder; the board tools on its board;
//! an MCP server's tools where the server is (spec §11).

pub mod answering;
pub mod asking;
pub mod board;
pub mod bots;
pub mod briefs;
pub mod card_comments;
pub mod command;
pub(crate) mod files;
pub mod knowledge;
pub mod mcp;
pub mod memory;
pub mod notes;
pub mod overview;
pub mod project_files;
pub mod projects;
pub mod proposals;
pub mod questions;
pub mod results;
pub mod skills;

pub use board::{BoardCall, BoardWrite};
pub use bots::{BotProposal, BotsCall};
pub use files::{FileCall, FileChange, FileMemory, check_file_call, run_file_tool};
pub use memory::find::FindMemoriesArgs;
pub use memory::{DropMemoryArgs, MemoryDrop, MemorySave, SaveMemoryArgs};
pub use notes::{LeaveNoteArgs, NoteSend};
pub use overview::OverviewArgs;
pub use project_files::ProjectFileCall;
pub use projects::ProjectsCall;
pub use questions::AskBotArgs;
pub use questions::you::AskYouArgs;
pub use skills::SkillCall;

use crate::git::Snapshot;
use forge_core::board::BoardAction;
use forge_core::board::columns::Columns;
use forge_core::conversation::ToolSpec;
use forge_core::redact::Redactor;
use forge_core::run::FileOp;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::borrow::Cow;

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
    ProposeSkillChange,
    ProposeBrief,
    ProposeGlossaryTerm,
    ProposeAdr,
    SaveMemory,
    DropMemory,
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
    pub const ALL: [Self; 37] = [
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
        Self::ProposeSkillChange,
        Self::ProposeBrief,
        Self::ProposeGlossaryTerm,
        Self::ProposeAdr,
        Self::SaveMemory,
        Self::DropMemory,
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
            AnyBoard, Ask, Board, Bots, Command, CurrentCard, Files, Lead, Own, ProjectFiles,
            Projects, Skills, You,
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
            Self::ProposeSkillChange => skills::propose_spec(),
            Self::ProposeBrief => return on_the_board(BoardAction::ProposeBrief),
            Self::ProposeGlossaryTerm => return on_the_board(BoardAction::ProposeGlossaryTerm),
            Self::ProposeAdr => return on_the_board(BoardAction::ProposeAdr),
            Self::SaveMemory => memory::spec(),
            Self::DropMemory => memory::drop_spec(),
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
            Self::RunCommand => (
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
            ),
        };
        ToolSpec {
            name: self.name().to_string(),
            description: description.to_string(),
            parameters,
        }
    }
}

/// A call the model made, with its arguments checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    File(FileCall),
    Command(CommandArgs),
    Board(BoardCall),
    /// A card made on another project's board (ADR 50): decided as the same
    /// call on that board.
    CardElsewhere(board::elsewhere::NewArgs),
    /// Knowledge proposed: a brief (ADR 19), a glossary term or a
    /// decision record (ADR 24), each decided by its own rule.
    Knowledge(knowledge::Args),
    /// A project proposed, or a change to one (ADR 50).
    Projects(ProjectsCall),
    /// A bot read, proposed, or told something else (ADR 51).
    Bots(BotsCall),
    /// A question to another bot (spec §5.5).
    Ask(AskBotArgs),
    /// A question to you (spec §5.5).
    AskYou(AskYouArgs),
    /// One of the bot's own tools, which need no permission.
    Own(OwnCall),
    /// A tool of one of the factory's MCP servers.
    Mcp(mcp::McpCall),
}

/// A call of one of the bot's own tools: its skills, its memory, its
/// project's files, and the lead's overview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnCall {
    Skill(SkillCall),
    SaveMemory(SaveMemoryArgs),
    DropMemory(DropMemoryArgs),
    FindMemories(FindMemoriesArgs),
    LeaveNote(LeaveNoteArgs),
    ProjectFile(ProjectFileCall),
    Overview(OverviewArgs),
    CardComments(card_comments::ReadCardCommentsArgs),
    Result(results::ShowResultArgs),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandArgs {
    pub command: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
}

impl Call {
    /// Check a call the model made. The error is what the model is told.
    pub fn parse(name: &str, arguments: &str) -> Result<Self, String> {
        let tool = Tool::from_name(name).ok_or_else(|| {
            let known: Vec<&str> = Tool::ALL.iter().map(|t| t.name()).collect();
            format!(
                "There's no tool `{name}`. The tools are: {}.",
                known.join(", ")
            )
        })?;
        // Some models send no arguments at all for a call without required ones.
        let arguments = if arguments.trim().is_empty() {
            "{}"
        } else {
            arguments
        };
        Ok(match tool {
            Tool::ReadFile => Self::File(FileCall::Read(args(name, arguments)?)),
            Tool::ListFiles => Self::File(FileCall::List(args(name, arguments)?)),
            Tool::SearchFiles => Self::File(FileCall::Search(args(name, arguments)?)),
            Tool::WriteFile => Self::File(FileCall::Write(args(name, arguments)?)),
            Tool::EditFile => Self::File(FileCall::Edit(args(name, arguments)?)),
            Tool::DeleteFile => Self::File(FileCall::Delete(args(name, arguments)?)),
            Tool::RunCommand => Self::Command(args(name, arguments)?),
            Tool::CreateCard => Self::Board(BoardCall::CreateCard(args(name, arguments)?)),
            Tool::CreateReadyCard => Self::Board(BoardCall::ReadyCard(args(name, arguments)?)),
            Tool::CommentOnCard => Self::Board(BoardCall::Comment(args(name, arguments)?)),
            Tool::MoveCard => Self::Board(BoardCall::Move(args(name, arguments)?)),
            Tool::EditCard => Self::Board(BoardCall::Edit(args(name, arguments)?)),
            Tool::CreateCardInProject => Self::CardElsewhere(args(name, arguments)?),
            Tool::MoveCardToProject => Self::Board(BoardCall::ToProject(args(name, arguments)?)),
            Tool::ReadSkill => Self::Own(OwnCall::Skill(SkillCall::Read(args(name, arguments)?))),
            Tool::ProposeSkillChange => {
                Self::Own(OwnCall::Skill(SkillCall::Propose(args(name, arguments)?)))
            }
            Tool::ProposeBrief => Self::Knowledge(knowledge::Args::Brief(args(name, arguments)?)),
            Tool::ProposeGlossaryTerm => {
                Self::Knowledge(knowledge::Args::Term(args(name, arguments)?))
            }
            Tool::ProposeAdr => Self::Knowledge(knowledge::Args::Decision(args(name, arguments)?)),
            Tool::SaveMemory => Self::Own(OwnCall::SaveMemory(args(name, arguments)?)),
            Tool::DropMemory => Self::Own(OwnCall::DropMemory(args(name, arguments)?)),
            Tool::FindMemories => Self::Own(OwnCall::FindMemories(args(name, arguments)?)),
            Tool::LeaveNote => Self::Own(OwnCall::LeaveNote(args(name, arguments)?)),
            Tool::ListKeptFiles => {
                no_args(name, arguments)?;
                Self::Own(OwnCall::ProjectFile(ProjectFileCall::List))
            }
            Tool::ReadKeptFile => {
                let args = args(name, arguments)?;
                Self::Own(OwnCall::ProjectFile(ProjectFileCall::Read(args)))
            }
            Tool::WriteKeptFile => {
                let args = args(name, arguments)?;
                Self::Own(OwnCall::ProjectFile(ProjectFileCall::Write(args)))
            }
            Tool::RemoveKeptFile => {
                let args = args(name, arguments)?;
                Self::Own(OwnCall::ProjectFile(ProjectFileCall::Remove(args)))
            }
            Tool::AskBot => Self::Ask(args(name, arguments)?),
            Tool::AskYou => Self::AskYou(args(name, arguments)?),
            Tool::FactoryOverview => Self::Own(OwnCall::Overview(args(name, arguments)?)),
            Tool::ReadCardComments => Self::Own(OwnCall::CardComments(args(name, arguments)?)),
            Tool::ShowResult => Self::Own(OwnCall::Result(args(name, arguments)?)),
            Tool::ProposeProject => Self::Projects(ProjectsCall::Propose(args(name, arguments)?)),
            Tool::ChangeProject => Self::Projects(ProjectsCall::Change(args(name, arguments)?)),
            Tool::ReadBot => Self::Bots(BotsCall::Read(args(name, arguments)?)),
            Tool::ProposeBot => {
                let new = BotProposal::New(args(name, arguments)?);
                Self::Bots(BotsCall::Propose(new))
            }
            Tool::ChangeBot => {
                let change = BotProposal::Change(args(name, arguments)?);
                Self::Bots(BotsCall::Propose(change))
            }
        })
    }

    /// Check a call the model made of one of Forge's tools or of an MCP
    /// server's tool it's `offered` now. The error is what the model is
    /// told.
    pub fn parse_offered(
        name: &str,
        arguments: &str,
        offered: &[mcp::Offered],
    ) -> Result<Self, String> {
        match offered.iter().find(|o| o.name == name) {
            Some(tool) => tool.call(arguments).map(Self::Mcp),
            None => Self::parse(name, arguments),
        }
    }

    /// Which of Forge's tools it calls; none for an MCP server's.
    pub fn tool(&self) -> Option<Tool> {
        Some(match self {
            Self::File(f) => f.tool(),
            Self::Command(_) => Tool::RunCommand,
            Self::Board(BoardCall::CreateCard(_)) => Tool::CreateCard,
            Self::Board(BoardCall::ReadyCard(_)) => Tool::CreateReadyCard,
            Self::Board(BoardCall::Comment(_)) => Tool::CommentOnCard,
            Self::Board(BoardCall::Move(_)) => Tool::MoveCard,
            Self::Board(BoardCall::Edit(_)) => Tool::EditCard,
            Self::Board(BoardCall::ToProject(_)) => Tool::MoveCardToProject,
            Self::CardElsewhere(_) => Tool::CreateCardInProject,
            Self::Own(OwnCall::Skill(SkillCall::Read(_))) => Tool::ReadSkill,
            Self::Own(OwnCall::Skill(SkillCall::Propose(_))) => Tool::ProposeSkillChange,
            Self::Knowledge(knowledge::Args::Brief(_)) => Tool::ProposeBrief,
            Self::Knowledge(knowledge::Args::Term(_)) => Tool::ProposeGlossaryTerm,
            Self::Knowledge(knowledge::Args::Decision(_)) => Tool::ProposeAdr,
            Self::Own(OwnCall::SaveMemory(_)) => Tool::SaveMemory,
            Self::Own(OwnCall::DropMemory(_)) => Tool::DropMemory,
            Self::Own(OwnCall::FindMemories(_)) => Tool::FindMemories,
            Self::Own(OwnCall::LeaveNote(_)) => Tool::LeaveNote,
            Self::Own(OwnCall::ProjectFile(f)) => match f {
                ProjectFileCall::List => Tool::ListKeptFiles,
                ProjectFileCall::Read(_) => Tool::ReadKeptFile,
                ProjectFileCall::Write(_) => Tool::WriteKeptFile,
                ProjectFileCall::Remove(_) => Tool::RemoveKeptFile,
            },
            Self::Own(OwnCall::Overview(_)) => Tool::FactoryOverview,
            Self::Own(OwnCall::CardComments(_)) => Tool::ReadCardComments,
            Self::Own(OwnCall::Result(_)) => Tool::ShowResult,
            Self::Ask(_) => Tool::AskBot,
            Self::AskYou(_) => Tool::AskYou,
            Self::Projects(ProjectsCall::Propose(_)) => Tool::ProposeProject,
            Self::Projects(ProjectsCall::Change(_)) => Tool::ChangeProject,
            Self::Bots(BotsCall::Read(_)) => Tool::ReadBot,
            Self::Bots(BotsCall::Propose(BotProposal::New(_))) => Tool::ProposeBot,
            Self::Bots(BotsCall::Propose(BotProposal::Change(_))) => Tool::ChangeBot,
            Self::Mcp(_) => return None,
        })
    }

    /// The name the model called it by.
    pub fn name(&self) -> String {
        match self {
            Self::Mcp(call) => call.name(),
            _ => self
                .tool()
                .map(|t| t.name().to_string())
                .unwrap_or_default(),
        }
    }

    /// Whether it may change something outside the run. What an MCP
    /// server says of its tool is only a claim: every call of one may.
    pub fn side_effect(&self) -> bool {
        self.tool().is_none_or(Tool::side_effect)
    }

    /// One line for the run's journal, e.g. `write_file src/lib.rs`,
    /// without `secrets` (spec §16.2): it's kept, logged and shown. A
    /// command is as its line is shown ([`asks::shown::line`]), which reads
    /// a secret however it's quoted or spaced; anything else is cleared
    /// before it's cut, so no part of a secret is left at the cut.
    pub fn summary(&self, secrets: &Redactor) -> String {
        let target = match self {
            Self::File(FileCall::Search(a)) => Cow::Owned(format!("{} in {}", a.pattern, a.path)),
            Self::File(f) => Cow::Borrowed(f.path()),
            Self::Command(a) => Cow::Owned(crate::asks::shown::line(&a.command, secrets)),
            Self::Board(b) => Cow::Owned(b.target()),
            Self::CardElsewhere(a) => Cow::Owned(a.target()),
            Self::Own(OwnCall::Skill(s)) => Cow::Owned(s.target()),
            Self::Knowledge(k) => Cow::Owned(k.target()),
            Self::Projects(p) => Cow::Borrowed(p.target()),
            Self::Bots(b) => Cow::Borrowed(b.target()),
            Self::Own(OwnCall::SaveMemory(m)) => Cow::Borrowed(m.text.as_str()),
            Self::Own(OwnCall::DropMemory(m)) => Cow::Owned(format!("{}: {}", m.number, m.why)),
            Self::Own(OwnCall::FindMemories(m)) => match (&m.words, m.number) {
                (Some(words), _) => Cow::Borrowed(words.as_str()),
                (None, Some(number)) => Cow::Owned(number.to_string()),
                (None, None) => Cow::Borrowed(""),
            },
            Self::Own(OwnCall::LeaveNote(n)) => Cow::Owned(format!("for {}: {}", n.bot, n.text)),
            Self::Own(OwnCall::ProjectFile(f)) => Cow::Borrowed(f.target()),
            Self::Own(OwnCall::Result(a)) => Cow::Borrowed(a.words.as_str()),
            Self::Own(OwnCall::CardComments(a)) => {
                Cow::Owned(format!("#{} part {}", a.card, a.part))
            }
            Self::Own(OwnCall::Overview(o)) => {
                Cow::Borrowed(o.part.map_or("", crate::context::overview::Part::name))
            }
            Self::Ask(q) => Cow::Owned(format!(
                "{}: {}",
                q.bot.trim().trim_start_matches('@'),
                q.question.trim()
            )),
            Self::AskYou(q) => Cow::Borrowed(q.about.trim()),
            // Each name and value cleared as the call holds it, before JSON
            // escapes it.
            Self::Mcp(call) => {
                Cow::Owned(serde_json::from_str(&call.arguments_json()).map_or_else(
                    |_unreadable| forge_core::redact::MARK.to_string(),
                    |value| crate::redaction::json_logged(value, secrets).to_string(),
                ))
            }
        };
        let target = match self {
            Self::Command(_) => target,
            _ => Cow::Owned(secrets.redact(&target).into_owned()),
        };
        let target: String = target.chars().take(200).collect();
        format!("{} {target}", self.name())
    }
}

/// A call's arguments, read from the JSON the model wrote. The error is
/// what the model is told.
fn args<T: DeserializeOwned>(name: &str, json: &str) -> Result<T, String> {
    serde_json::from_str(json).map_err(|e| format!("The arguments for `{name}` aren't valid: {e}."))
}

/// Refuse arguments for a tool that takes none.
fn no_args(name: &str, json: &str) -> Result<(), String> {
    let given: serde_json::Map<String, serde_json::Value> = args(name, json)?;
    given.keys().next().map_or(Ok(()), |given| {
        Err(format!("{name} takes no arguments, not `{given}`"))
    })
}

/// What running a call produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Whether the call did what it was asked.
    pub ok: bool,
    /// What the model is told.
    pub text: String,
    /// Whether the secrets are out of `text` yet.
    pub cleared: Cleared,
    /// The file it read, wrote or deleted, to record.
    pub change: Option<FileChange>,
    /// Snapshots of what git commands lost, to record.
    pub snapshots: Vec<Snapshot>,
    /// The refs a command line moved, to record (ADR 13).
    pub moves: crate::git::Moves,
    /// What's still to write: it's written with the call's result, in one
    /// transaction, so once or not at all, and what it says replaces
    /// `text` and `ok`.
    pub write: Option<Write>,
    /// Untrusted content it read, each said in a few words: the run is
    /// tainted by it in the transaction that gives it the result (spec
    /// §16.1).
    pub taints: Vec<String>,
    /// A picture the model sees beside the text; never journaled.
    pub image: Option<forge_proto::ToolImage>,
}

/// When the secrets are taken out of an outcome's text (spec §16.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Cleared {
    /// As it's stored, all of it.
    #[default]
    WhenStored,
    /// Out of all it read, before Forge's own label or fence was put around
    /// that ([`Outcome::wrapped`]).
    BeforeWrapped,
}

/// A write a call makes with its result (see [`Outcome::write`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    /// A card created, changed or commented on; boxed, as it carries what
    /// it changes and who a comment asks.
    Board(Box<BoardWrite>),
    /// A skill change or a brief put in Waiting.
    Proposal(proposals::Proposed),
    /// A project, a bot, or a change to one, put in Waiting; boxed, as it
    /// carries all of a plan.
    Ask(Box<asking::ToAsk>),
    /// A memory saved.
    Memory(MemorySave),
    /// A memory dropped.
    DropMemory(MemoryDrop),
    /// A note sent to another bot.
    Note(NoteSend),
    /// A version of a project's file, or one removed; boxed, as it carries
    /// its text.
    ProjectFile(Box<project_files::FileWrite>),
    /// What a card's work came to; boxed, as it carries pictures.
    Result(Box<forge_store::results::NewResult>),
    /// The answer to a question, from the run (its id) it started.
    Answer(String),
}

impl Outcome {
    pub fn done(text: impl Into<String>, change: Option<FileChange>) -> Self {
        Self {
            ok: true,
            text: text.into(),
            change,
            ..Self::default()
        }
    }

    /// What a call read, in Forge's own words that say whose it is and how
    /// far to trust it. It's told as it is: a bot can write a `.env` file
    /// whose values are those words, and clearing them would take the label
    /// or the fence off. So whoever makes `text` has cleared each thing it
    /// read of the secrets of at least the run's own folder.
    pub fn wrapped(text: impl Into<String>) -> Self {
        Self {
            cleared: Cleared::BeforeWrapped,
            ..Self::done(text, None)
        }
    }

    pub fn refused(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// A call allowed to go ahead that writes with its result, which
    /// replaces this text.
    pub fn writing(write: Write) -> Self {
        Self {
            write: Some(write),
            ..Self::refused("Nothing was written.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::files::{ListArgs, ReadArgs};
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
                Tool::FindMemories,
                Tool::ListKeptFiles,
                Tool::ReadKeptFile,
                Tool::FactoryOverview,
                Tool::ReadBot
            ]
        );
    }

    /// A journal line shows a command as its line is shown, so a secret is
    /// hidden however it's quoted or spaced, and no part of one is left
    /// where the line is cut.
    #[test]
    fn a_summary_shows_no_secret_however_its_written() {
        let secrets = Redactor::new(["hunter2secret", "correct horse battery"].map(String::from));
        let summary = |tool: &str, args: serde_json::Value| {
            let call = Call::parse(tool, &args.to_string()).expect("a call");
            call.summary(&secrets)
        };
        for (line, said) in [
            (
                "./show.sh hunter2'secret'",
                "run_command ./show.sh [redacted]",
            ),
            (
                "./login correct  horse battery",
                "run_command ./login [redacted] [redacted] [redacted]",
            ),
            (
                "./login 'correct' horse battery",
                "run_command ./login [redacted] [redacted] [redacted]",
            ),
        ] {
            assert_eq!(summary("run_command", json!({ "command": line })), said);
        }
        let text = format!("{}hunter2secret", "x".repeat(190));
        let said = summary("save_memory", json!({ "text": text, "why": "x" }));
        assert!(!said.contains("hunter"), "{said}");
    }

    #[test]
    fn a_board_call_names_what_it_writes_and_nothing_about_who_or_where() {
        let card = Call::parse(
            "create_card",
            r#"{"title":" Flaky test ","priority":"high"}"#,
        )
        .expect("a card");
        assert_eq!(card.summary(&Redactor::default()), "create_card Flaky test");
        assert_eq!(
            Call::parse("comment_on_card", r#"{"card":3,"text":"Fixed"}"#)
                .expect("a comment")
                .summary(&Redactor::default()),
            "comment_on_card #3"
        );
        let summary = |tool: &str, args: &str| {
            let call = Call::parse(tool, args).expect(args);
            call.summary(&Redactor::default())
        };
        assert_eq!(
            summary("move_card", r#"{"card":3,"column":"in_progress"}"#),
            "move_card #3 to In progress"
        );
        // Which columns there are is the board's to say (its refusal is in
        // the scenarios); what can't be a column's id isn't repeated.
        for (column, said) in [
            ("draft-it", "draft-it"),
            ("Draft\\nit", "another column"),
            ("", "another column"),
        ] {
            let args = format!(r#"{{"card":3,"column":"{column}"}}"#);
            assert_eq!(
                summary("move_card", &args),
                format!("move_card #3 to {said}")
            );
        }
        assert_eq!(
            summary("edit_card", r#"{"card":3,"title":"x"}"#),
            "edit_card #3"
        );
        // A bot writes as itself on its run's board; a card it makes is in
        // Backlog with nobody assigned, and an edit says nothing of where a
        // card is, what it waits for or starts: it can't say otherwise.
        for (tool, args) in [
            ("create_card", r#"{"title":"x","column":"ready"}"#),
            (
                "create_card",
                r#"{"title":"x","assignee":{"bot":"developer"}}"#,
            ),
            ("create_card", r#"{"title":"x","created_by":"you"}"#),
            ("create_card", r#"{"title":"x","project":"elsewhere"}"#),
            ("create_card", r#"{"title":"x","blocked_by":[1]}"#),
            ("create_card", r#"{"title":"x","priority":"whenever"}"#),
            ("create_card", r#"{"description":"no title"}"#),
            (
                "comment_on_card",
                r#"{"card":3,"text":"hi","author":"you"}"#,
            ),
            (
                "comment_on_card",
                r#"{"card":3,"text":"hi","by":{"bot":"qa"}}"#,
            ),
            ("comment_on_card", r#"{"card":3,"text":"hi","trust":"you"}"#),
            ("comment_on_card", r#"{"card":-3,"text":"hi"}"#),
            ("comment_on_card", r#"{"text":"hi"}"#),
            ("archive_card", r#"{"card":3}"#),
            ("move_card", r#"{"card":3}"#),
            ("move_card", r#"{"card":3,"column":null}"#),
            ("move_card", r#"{"card":3,"column":["done"]}"#),
            ("move_card", r#"{"card":3,"column":"done","by":"you"}"#),
            ("move_card", r#"{"card":3,"column":"done","version":2}"#),
            ("edit_card", r#"{"title":"x"}"#),
            ("edit_card", r#"{"card":3,"column":"ready"}"#),
            ("edit_card", r#"{"card":3,"blocked_by":[]}"#),
            ("edit_card", r#"{"card":3,"workflow":"feature"}"#),
            ("edit_card", r#"{"card":3,"due":null}"#),
            ("edit_card", r#"{"card":3,"project":"elsewhere"}"#),
            ("edit_card", r#"{"card":3,"assignee":{"bot":"developer"}}"#),
        ] {
            let refused = Call::parse(tool, args).expect_err(args);
            assert!(
                refused.contains("aren't valid") || refused.contains("no tool"),
                "{tool} {args}: {refused}"
            );
        }
    }

    /// One on another project's board names that project, and says no more
    /// of the card than one on its own does.
    #[test]
    fn a_call_on_another_board_names_its_project_and_nothing_it_may_not() {
        for (tool, args, said) in [
            (
                "create_card_in_project",
                r#"{"project":" shop ","title":"Export"}"#,
                "create_card_in_project Export in shop",
            ),
            (
                "move_card_to_project",
                r#"{"card":3,"project":"shop"}"#,
                "move_card_to_project #3 to shop",
            ),
        ] {
            let call = Call::parse(tool, args).expect(args);
            assert_eq!(call.summary(&Redactor::default()), said);
        }
        for (tool, args) in [
            ("create_card_in_project", r#"{"title":"x"}"#),
            (
                "create_card_in_project",
                r#"{"project":"shop","title":"x","column":"ready"}"#,
            ),
            (
                "create_card_in_project",
                r#"{"project":"shop","title":"x","created_by":"you"}"#,
            ),
            ("move_card_to_project", r#"{"card":3}"#),
            (
                "move_card_to_project",
                r#"{"card":3,"project":"shop","column":"ready"}"#,
            ),
        ] {
            let refused = Call::parse(tool, args).expect_err(args);
            assert!(refused.contains("aren't valid"), "{tool}: {refused}");
        }
    }

    #[test]
    fn calls_are_checked() {
        assert_eq!(
            Call::parse("read_file", r#"{"path":"src/a.rs","offset":3}"#).unwrap(),
            Call::File(FileCall::Read(ReadArgs {
                path: "src/a.rs".into(),
                offset: Some(3),
                limit: None
            }))
        );
        assert_eq!(
            Call::parse("list_files", "").unwrap(),
            Call::File(FileCall::List(ListArgs {
                path: ".".into(),
                recursive: false
            }))
        );
        let unknown = Call::parse("rm", "{}").unwrap_err();
        assert!(
            unknown.contains("no tool `rm`") && unknown.contains("write_file"),
            "{unknown}"
        );
        for none in ["", "{}"] {
            assert!(matches!(
                Call::parse("list_kept_files", none),
                Ok(Call::Own(OwnCall::ProjectFile(ProjectFileCall::List)))
            ));
        }
        let extra = Call::parse("list_kept_files", r#"{"done":true}"#).unwrap_err();
        assert!(extra.contains("takes no arguments, not `done`"), "{extra}");
        // A project's file is the run's own project's: none can be named. Nor
        // can a memory's.
        for (tool, args) in [
            ("save_memory", r#"{"text":"a","why":"b","project":"shop"}"#),
            ("drop_memory", r#"{"number":1,"why":"b","project":"shop"}"#),
            ("find_memories", r#"{"words":"a","project":"shop"}"#),
            ("list_kept_files", r#"{"project":"shop"}"#),
            ("read_kept_file", r#"{"file":"a.md","project":"shop"}"#),
            (
                "write_kept_file",
                r#"{"file":"a.md","text":"x","project":"shop"}"#,
            ),
            ("remove_kept_file", r#"{"file":"a.md","project":"shop"}"#),
        ] {
            let refused = Call::parse(tool, args).unwrap_err();
            assert!(refused.contains("`project`"), "{tool}: {refused}");
        }
        let missing = Call::parse("write_file", r#"{"path":"a"}"#).unwrap_err();
        assert!(missing.contains("`write_file` aren't valid"), "{missing}");
        Call::parse("delete_file", r#"{"path":"a","force":true}"#).unwrap_err();
        Call::parse("read_file", "{not json").unwrap_err();
        assert_eq!(
            Call::parse("write_file", r#"{"path":"a.txt","content":""}"#)
                .unwrap()
                .summary(&Redactor::default()),
            "write_file a.txt"
        );
    }
}
