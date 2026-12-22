//! The tools a bot can call (spec §7.1, §8, §10.1): their names, what the
//! model is told about them, and running them.
//!
//! The agent loop journals every call as a step and checks its permission
//! first; this module parses a call and does the work. The file and command
//! tools work in the run's project folder; the board tools on its board;
//! an MCP server's tools where the server is (spec §11).

pub mod board;
pub mod briefs;
pub mod command;
pub(crate) mod files;
pub mod knowledge;
pub mod mcp;
pub mod memory;
pub mod notes;
pub mod proposals;
pub mod questions;
pub mod setup;
pub mod skills;

pub use board::{BoardCall, BoardWrite};
pub use files::{FileChange, FileMemory};
pub use memory::{MemorySave, SaveMemoryArgs};
pub use notes::{LeaveNoteArgs, NoteSend};
pub use questions::AskBotArgs;
pub use skills::SkillCall;

use crate::git::Snapshot;
use crate::workspace::Workspace;
use forge_core::approval::AskedWrite;
use forge_core::board::BoardAction;
use forge_core::redact::Redactor;
use forge_core::run::FileOp;
use forge_llm::ToolSpec;
use serde::Deserialize;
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
    ReadSkill,
    ProposeSkillChange,
    ProposeBrief,
    ProposeGlossaryTerm,
    ProposeAdr,
    SaveMemory,
    LeaveNote,
    AskBot,
    FinishSetup,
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
    /// None: a question to another bot, within depth (§5.5).
    Ask,
    /// None: offered only to a run that's part of its bot's open setup
    /// (ADR 23).
    Setup,
}

impl Tool {
    pub const ALL: [Self; 19] = [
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
        Self::ReadSkill,
        Self::ProposeSkillChange,
        Self::ProposeBrief,
        Self::ProposeGlossaryTerm,
        Self::ProposeAdr,
        Self::SaveMemory,
        Self::LeaveNote,
        Self::AskBot,
        Self::FinishSetup,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ReadFile => "read_file",
            Self::ListFiles => "list_files",
            Self::SearchFiles => "search_files",
            Self::WriteFile => "write_file",
            Self::EditFile => "edit_file",
            Self::DeleteFile => "delete_file",
            Self::RunCommand => "run_command",
            Self::CreateCard => "create_card",
            Self::CreateReadyCard => "create_ready_card",
            Self::CommentOnCard => "comment_on_card",
            Self::ReadSkill => "read_skill",
            Self::ProposeSkillChange => "propose_skill_change",
            Self::ProposeBrief => "propose_brief",
            Self::ProposeGlossaryTerm => "propose_glossary_term",
            Self::ProposeAdr => "propose_adr",
            Self::SaveMemory => "save_memory",
            Self::LeaveNote => "leave_note",
            Self::FinishSetup => "finish_setup",
            Self::AskBot => "ask_bot",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// Whether a call changes something. A side-effecting call whose outcome
    /// is unknown after a crash is never run again by itself (spec §7.4).
    pub fn side_effect(self) -> bool {
        matches!(
            self,
            Self::WriteFile
                | Self::EditFile
                | Self::DeleteFile
                | Self::RunCommand
                | Self::CreateCard
                | Self::CreateReadyCard
                | Self::CommentOnCard
                | Self::ProposeSkillChange
                | Self::ProposeBrief
                | Self::ProposeGlossaryTerm
                | Self::ProposeAdr
                | Self::SaveMemory
                | Self::LeaveNote
                | Self::AskBot
                | Self::FinishSetup
        )
    }

    pub fn access(self) -> Access {
        match self {
            Self::ReadFile | Self::ListFiles | Self::SearchFiles => Access::Files(FileOp::Read),
            Self::WriteFile | Self::EditFile => Access::Files(FileOp::Write),
            Self::DeleteFile => Access::Files(FileOp::Delete),
            Self::RunCommand => Access::Command,
            Self::CreateCard => Access::Board(BoardAction::CreateCard),
            Self::CreateReadyCard => Access::Board(BoardAction::ReadyCard),
            // Offered by its rule; the proposal is itself the ask.
            Self::ProposeBrief => Access::Board(BoardAction::ProposeBrief),
            Self::ProposeGlossaryTerm => Access::Board(BoardAction::ProposeGlossaryTerm),
            Self::ProposeAdr => Access::Board(BoardAction::ProposeAdr),
            Self::CommentOnCard => Access::Board(BoardAction::Comment),
            Self::ReadSkill | Self::ProposeSkillChange => Access::Skills,
            Self::SaveMemory | Self::LeaveNote => Access::Own,
            Self::AskBot => Access::Ask,
            Self::FinishSetup => Access::Setup,
        }
    }

    /// What the model is told about the tool.
    pub fn spec(self) -> ToolSpec {
        let (description, parameters) = match self {
            Self::CreateCard => board::spec(BoardAction::CreateCard),
            Self::CreateReadyCard => board::spec(BoardAction::ReadyCard),
            Self::CommentOnCard => board::spec(BoardAction::Comment),
            Self::ReadSkill => skills::spec(),
            Self::ProposeSkillChange => skills::propose_spec(),
            Self::ProposeBrief => board::spec(BoardAction::ProposeBrief),
            Self::ProposeGlossaryTerm => board::spec(BoardAction::ProposeGlossaryTerm),
            Self::ProposeAdr => board::spec(BoardAction::ProposeAdr),
            Self::SaveMemory => memory::spec(),
            Self::LeaveNote => notes::spec(),
            Self::AskBot => questions::spec(),
            Self::FinishSetup => setup::spec(),
            Self::ReadFile => (
                "Read a text file in the project. Long files are shortened in the middle; \
                 read a part with `offset` (first line, from 1) and `limit` (number of lines).",
                json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Path relative to the project folder" },
                        "offset": { "type": "integer", "minimum": 1 },
                        "limit": { "type": "integer", "minimum": 1 }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }),
            ),
            Self::ListFiles => (
                "List a folder in the project. Folders end with `/`, symlinks with `@`.",
                json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Folder relative to the project folder; default `.`" },
                        "recursive": { "type": "boolean", "description": "Include everything below the folder" }
                    },
                    "additionalProperties": false
                }),
            ),
            Self::SearchFiles => files::search::spec(),
            Self::EditFile => files::edit::spec(),
            Self::WriteFile => (
                "Create a file or replace its whole content. An existing file must be read \
                 first; if it changed since you read it, the write is refused: read it again \
                 and redo your change.",
                json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Path relative to the project folder" },
                        "content": { "type": "string", "description": "The file's complete new content" }
                    },
                    "required": ["path", "content"],
                    "additionalProperties": false
                }),
            ),
            Self::DeleteFile => (
                "Delete a file you have read. Folders can't be deleted.",
                json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Path relative to the project folder" }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }),
            ),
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
                        "cwd": { "type": "string", "description": "Folder to run in, relative to the project folder; default `.`" }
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
    /// Knowledge proposed: a brief (ADR 19), a glossary term or a
    /// decision record (ADR 24), each decided by its own rule.
    Knowledge(knowledge::Args),
    /// A question to another bot (spec §5.5).
    Ask(AskBotArgs),
    /// One of the bot's own tools, which need no permission.
    Own(OwnCall),
    /// A tool of one of the factory's MCP servers.
    Mcp(mcp::McpCall),
}

/// A call of one of the bot's own tools: its skills and its memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnCall {
    Skill(SkillCall),
    SaveMemory(SaveMemoryArgs),
    LeaveNote(LeaveNoteArgs),
    FinishSetup,
}

/// A call of one of the file tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileCall {
    Read(ReadArgs),
    List(ListArgs),
    Search(SearchArgs),
    Write(WriteArgs),
    Edit(EditArgs),
    Delete(PathArgs),
}

impl FileCall {
    pub fn tool(&self) -> Tool {
        match self {
            Self::Read(_) => Tool::ReadFile,
            Self::List(_) => Tool::ListFiles,
            Self::Search(_) => Tool::SearchFiles,
            Self::Write(_) => Tool::WriteFile,
            Self::Edit(_) => Tool::EditFile,
            Self::Delete(_) => Tool::DeleteFile,
        }
    }

    /// What it does to files, the permission it needs.
    pub fn op(&self) -> FileOp {
        match self {
            Self::Read(_) | Self::List(_) | Self::Search(_) => FileOp::Read,
            Self::Write(_) | Self::Edit(_) => FileOp::Write,
            Self::Delete(_) => FileOp::Delete,
        }
    }

    /// What it acts on, as it's shown: for a change, the file a link
    /// leads to. Blocking: file system work.
    pub fn target(&self, ws: &Workspace) -> String {
        let changed = (self.op() != FileOp::Read)
            .then(|| files::acts_on(ws, self.path()))
            .flatten();
        changed.unwrap_or_else(|| self.path().to_string())
    }

    /// What a write or an edit would change in its file now, without
    /// `secrets`, to ask about; `None` for the other calls, or if it can't
    /// be told. Blocking: file system work.
    pub fn asked(&self, ws: &Workspace, secrets: &Redactor) -> Option<AskedWrite> {
        match self {
            Self::Write(w) => files::asked_write(ws, &w.path, &w.content, secrets),
            Self::Edit(e) => files::edit::asked(ws, e, secrets),
            Self::Read(_) | Self::List(_) | Self::Search(_) | Self::Delete(_) => None,
        }
    }

    /// The path it acts on, as the model gave it.
    pub fn path(&self) -> &str {
        match self {
            Self::Read(a) => &a.path,
            Self::List(a) => &a.path,
            Self::Search(a) => &a.path,
            Self::Write(a) => &a.path,
            Self::Edit(a) => &a.path,
            Self::Delete(a) => &a.path,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadArgs {
    pub path: String,
    #[serde(default)]
    pub offset: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListArgs {
    #[serde(default = "here")]
    pub path: String,
    #[serde(default)]
    pub recursive: bool,
}

fn here() -> String {
    ".".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchArgs {
    pub pattern: String,
    #[serde(default = "here")]
    pub path: String,
    /// Only files whose name matches this, with `*` and `?`.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub ignore_case: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteArgs {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditArgs {
    pub path: String,
    pub old_string: String,
    pub new_string: String,
    #[serde(default)]
    pub replace_all: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathArgs {
    pub path: String,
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
        let bad = |e: serde_json::Error| format!("The arguments for `{name}` aren't valid: {e}.");
        Ok(match tool {
            Tool::ReadFile => Self::File(FileCall::Read(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::ListFiles => Self::File(FileCall::List(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::SearchFiles => Self::File(FileCall::Search(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::WriteFile => Self::File(FileCall::Write(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::EditFile => Self::File(FileCall::Edit(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::DeleteFile => Self::File(FileCall::Delete(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::RunCommand => Self::Command(serde_json::from_str(arguments).map_err(bad)?),
            Tool::CreateCard => Self::Board(BoardCall::CreateCard(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::CreateReadyCard => Self::Board(BoardCall::ReadyCard(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::CommentOnCard => Self::Board(BoardCall::Comment(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::ReadSkill => Self::Own(OwnCall::Skill(SkillCall::Read(
                serde_json::from_str(arguments).map_err(bad)?,
            ))),
            Tool::ProposeSkillChange => Self::Own(OwnCall::Skill(SkillCall::Propose(
                serde_json::from_str(arguments).map_err(bad)?,
            ))),
            Tool::ProposeBrief => Self::Knowledge(knowledge::Args::Brief(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::ProposeGlossaryTerm => Self::Knowledge(knowledge::Args::Term(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::ProposeAdr => Self::Knowledge(knowledge::Args::Decision(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::SaveMemory => Self::Own(OwnCall::SaveMemory(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::LeaveNote => Self::Own(OwnCall::LeaveNote(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::AskBot => Self::Ask(serde_json::from_str(arguments).map_err(bad)?),
            Tool::FinishSetup => {
                let given: serde_json::Map<String, serde_json::Value> =
                    serde_json::from_str(arguments).map_err(bad)?;
                if let Some(name) = given.keys().next() {
                    return Err(format!("finish_setup takes no arguments, not `{name}`"));
                }
                Self::Own(OwnCall::FinishSetup)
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
            Self::Own(OwnCall::Skill(SkillCall::Read(_))) => Tool::ReadSkill,
            Self::Own(OwnCall::Skill(SkillCall::Propose(_))) => Tool::ProposeSkillChange,
            Self::Knowledge(knowledge::Args::Brief(_)) => Tool::ProposeBrief,
            Self::Knowledge(knowledge::Args::Term(_)) => Tool::ProposeGlossaryTerm,
            Self::Knowledge(knowledge::Args::Decision(_)) => Tool::ProposeAdr,
            Self::Own(OwnCall::SaveMemory(_)) => Tool::SaveMemory,
            Self::Own(OwnCall::LeaveNote(_)) => Tool::LeaveNote,
            Self::Own(OwnCall::FinishSetup) => Tool::FinishSetup,
            Self::Ask(_) => Tool::AskBot,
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
            Self::Own(OwnCall::Skill(s)) => Cow::Owned(s.target()),
            Self::Knowledge(k) => Cow::Owned(k.target()),
            Self::Own(OwnCall::SaveMemory(m)) => Cow::Borrowed(m.text.as_str()),
            Self::Own(OwnCall::LeaveNote(n)) => Cow::Owned(format!("for {}: {}", n.bot, n.text)),
            Self::Own(OwnCall::FinishSetup) => Cow::Borrowed(""),
            Self::Ask(q) => Cow::Owned(format!(
                "{}: {}",
                q.bot.trim().trim_start_matches('@'),
                q.question.trim()
            )),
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

/// What running a call produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Whether the call did what it was asked.
    pub ok: bool,
    /// What the model is told.
    pub text: String,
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

/// A write a call makes with its result (see [`Outcome::write`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    /// A card created or commented on; boxed, as a comment carries who it
    /// asks.
    Board(Box<BoardWrite>),
    /// A skill change or a brief put in Waiting.
    Proposal(proposals::Proposed),
    /// A memory saved.
    Memory(MemorySave),
    /// A note sent to another bot.
    Note(NoteSend),
    /// The answer to a question, from the run (its id) it started.
    Answer(String),
    /// A bot's setup said done; boxed, as it carries the bots to offer.
    Setup(Box<crate::setups::Finished>),
}

impl Outcome {
    pub fn done(text: impl Into<String>, change: Option<FileChange>) -> Self {
        Self {
            ok: true,
            text: text.into(),
            change,
            snapshots: Vec::new(),
            moves: crate::git::Moves::default(),
            write: None,
            taints: Vec::new(),
            image: None,
        }
    }

    pub fn refused(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: text.into(),
            change: None,
            snapshots: Vec::new(),
            moves: crate::git::Moves::default(),
            write: None,
            taints: Vec::new(),
            image: None,
        }
    }

    /// A call allowed to go ahead that writes with its result, which
    /// replaces this text.
    pub fn writing(write: Write) -> Self {
        Self {
            ok: false,
            text: "Nothing was written.".into(),
            change: None,
            snapshots: Vec::new(),
            moves: crate::git::Moves::default(),
            write: Some(write),
            taints: Vec::new(),
            image: None,
        }
    }
}

/// Whether a file call could go ahead, changing nothing; the error is what
/// the model is told. An edit is made in memory, without `secrets`, to see
/// that it can be. Blocking: file system work.
pub fn check_file_call(
    call: &FileCall,
    ws: &Workspace,
    memory: &FileMemory,
    secrets: &Redactor,
) -> Result<(), String> {
    match call {
        FileCall::Read(a) => files::check_read(ws, &a.path),
        FileCall::List(a) => files::check_read(ws, &a.path),
        FileCall::Search(a) => files::search::check(ws, a),
        FileCall::Write(a) => files::check_write(ws, memory, &a.path),
        FileCall::Edit(a) => files::edit::check(ws, memory, a, secrets),
        FileCall::Delete(a) => files::check_delete(ws, memory, &a.path),
    }
}

/// Run a file tool call in a workspace. Blocking: file system work.
/// Commands go through [`command::run`] instead.
pub fn run_file_tool(
    call: &FileCall,
    ws: &Workspace,
    memory: &FileMemory,
    secrets: &Redactor,
) -> Outcome {
    match call {
        FileCall::Read(a) => files::read::run(ws, a, secrets),
        FileCall::List(a) => files::list(ws, a),
        FileCall::Search(a) => files::search::run(ws, a, secrets),
        FileCall::Write(a) => files::write(ws, memory, a),
        FileCall::Edit(a) => files::edit::run(ws, memory, a, secrets),
        FileCall::Delete(a) => files::delete(ws, memory, &a.path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_specs_match() {
        for tool in Tool::ALL {
            assert_eq!(Tool::from_name(tool.name()), Some(tool));
            let spec = tool.spec();
            assert_eq!(spec.name, tool.name());
            assert_eq!(spec.parameters["type"], "object");
        }
        assert_eq!(Tool::from_name("Read_File"), None);
        // A bot that runs `cat` or `grep` is asked each time: the command
        // tool names every tool that reads or writes files instead.
        let command = Tool::RunCommand.spec().description;
        for tool in Tool::ALL {
            if let Access::Files(FileOp::Read | FileOp::Write) = tool.access() {
                assert!(command.contains(tool.name()), "{}", tool.name());
            }
        }
        assert!(Tool::WriteFile.side_effect() && !Tool::ListFiles.side_effect());
        assert!(Tool::RunCommand.side_effect());
        assert_eq!(Tool::RunCommand.access(), Access::Command);
        assert!(Tool::CreateCard.side_effect() && Tool::CommentOnCard.side_effect());
        assert_eq!(
            Tool::CommentOnCard.access(),
            Access::Board(BoardAction::Comment)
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
        let said = summary("save_memory", json!({ "text": text }));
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
        // A bot writes as itself, in Backlog of its run's board, with
        // nobody assigned: it can't say otherwise.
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
            ("move_card", r#"{"card":3,"column":"ready"}"#),
        ] {
            let refused = Call::parse(tool, args).expect_err(args);
            assert!(
                refused.contains("aren't valid") || refused.contains("no tool"),
                "{tool} {args}: {refused}"
            );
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
                Call::parse("finish_setup", none),
                Ok(Call::Own(OwnCall::FinishSetup))
            ));
        }
        let extra = Call::parse("finish_setup", r#"{"done":true}"#).unwrap_err();
        assert!(extra.contains("takes no arguments, not `done`"), "{extra}");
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
