//! The tools a bot can call (spec §7.1, §8): their names, what the model is
//! told about them, and running them.
//!
//! The agent loop journals every call as a step and checks file
//! permissions first; this module parses a call and does the work.

pub mod command;
mod files;

pub use files::{FileChange, FileMemory};

use crate::git::Snapshot;
use crate::workspace::Workspace;
use forge_core::redact::Redactor;
use forge_core::run::FileOp;
use forge_llm::ToolSpec;
use serde::Deserialize;
use serde_json::json;

/// A tool, by the name the model calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    ReadFile,
    ListFiles,
    WriteFile,
    DeleteFile,
    RunCommand,
}

/// The permission a call needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// `[permissions.files]` in `bot.toml`.
    Files(FileOp),
    /// The command rules, for each command in the line.
    Command,
}

impl Tool {
    pub const ALL: [Self; 5] = [
        Self::ReadFile,
        Self::ListFiles,
        Self::WriteFile,
        Self::DeleteFile,
        Self::RunCommand,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ReadFile => "read_file",
            Self::ListFiles => "list_files",
            Self::WriteFile => "write_file",
            Self::DeleteFile => "delete_file",
            Self::RunCommand => "run_command",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// Whether a call changes something. A side-effecting call whose outcome
    /// is unknown after a crash is never run again by itself (spec §7.4).
    pub fn side_effect(self) -> bool {
        matches!(self, Self::WriteFile | Self::DeleteFile | Self::RunCommand)
    }

    pub fn access(self) -> Access {
        match self {
            Self::ReadFile | Self::ListFiles => Access::Files(FileOp::Read),
            Self::WriteFile => Access::Files(FileOp::Write),
            Self::DeleteFile => Access::Files(FileOp::Delete),
            Self::RunCommand => Access::Command,
        }
    }

    /// What the model is told about the tool.
    pub fn spec(self) -> ToolSpec {
        let (description, parameters) = match self {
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
                 and the exit code.",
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
}

/// A call of one of the file tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileCall {
    Read(ReadArgs),
    List(ListArgs),
    Write(WriteArgs),
    Delete(PathArgs),
}

impl FileCall {
    pub fn tool(&self) -> Tool {
        match self {
            Self::Read(_) => Tool::ReadFile,
            Self::List(_) => Tool::ListFiles,
            Self::Write(_) => Tool::WriteFile,
            Self::Delete(_) => Tool::DeleteFile,
        }
    }

    /// What it does to files, the permission it needs.
    pub fn op(&self) -> FileOp {
        match self {
            Self::Read(_) | Self::List(_) => FileOp::Read,
            Self::Write(_) => FileOp::Write,
            Self::Delete(_) => FileOp::Delete,
        }
    }

    /// The path it acts on, as the model gave it.
    pub fn path(&self) -> &str {
        match self {
            Self::Read(a) => &a.path,
            Self::List(a) => &a.path,
            Self::Write(a) => &a.path,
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
pub struct WriteArgs {
    pub path: String,
    pub content: String,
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
            Tool::WriteFile => Self::File(FileCall::Write(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::DeleteFile => Self::File(FileCall::Delete(
                serde_json::from_str(arguments).map_err(bad)?,
            )),
            Tool::RunCommand => Self::Command(serde_json::from_str(arguments).map_err(bad)?),
        })
    }

    pub fn tool(&self) -> Tool {
        match self {
            Self::File(f) => f.tool(),
            Self::Command(_) => Tool::RunCommand,
        }
    }

    /// One line for the run's journal, e.g. `write_file src/lib.rs`.
    pub fn summary(&self) -> String {
        let target = match self {
            Self::File(f) => f.path(),
            Self::Command(a) => a.command.as_str(),
        };
        let target: String = target.chars().take(200).collect();
        format!("{} {target}", self.tool().name())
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
    /// Snapshots saved before destructive git commands, to record.
    pub snapshots: Vec<Snapshot>,
}

impl Outcome {
    pub fn done(text: impl Into<String>, change: Option<FileChange>) -> Self {
        Self {
            ok: true,
            text: text.into(),
            change,
            snapshots: Vec::new(),
        }
    }

    pub fn refused(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: text.into(),
            change: None,
            snapshots: Vec::new(),
        }
    }
}

/// Whether a file call could go ahead, changing nothing; the error is what
/// the model is told. Blocking: file system work.
pub fn check_file_call(call: &FileCall, ws: &Workspace, memory: &FileMemory) -> Result<(), String> {
    match call {
        FileCall::Read(a) => files::check_read(ws, &a.path),
        FileCall::List(a) => files::check_read(ws, &a.path),
        FileCall::Write(a) => files::check_write(ws, memory, &a.path),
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
        FileCall::Read(a) => files::read(ws, a, secrets),
        FileCall::List(a) => files::list(ws, a),
        FileCall::Write(a) => files::write(ws, memory, a),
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
        assert!(Tool::WriteFile.side_effect() && !Tool::ListFiles.side_effect());
        assert!(Tool::RunCommand.side_effect());
        assert_eq!(Tool::RunCommand.access(), Access::Command);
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
        let missing = Call::parse("write_file", r#"{"path":"a"}"#).unwrap_err();
        assert!(missing.contains("`write_file` aren't valid"), "{missing}");
        Call::parse("delete_file", r#"{"path":"a","force":true}"#).unwrap_err();
        Call::parse("read_file", "{not json").unwrap_err();
        assert_eq!(
            Call::parse("write_file", r#"{"path":"a.txt","content":""}"#)
                .unwrap()
                .summary(),
            "write_file a.txt"
        );
    }
}
