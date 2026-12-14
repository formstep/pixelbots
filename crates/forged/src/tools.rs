//! The tools a bot can call (spec §7.1, §8): their names, what the model is
//! told about them, and running them.
//!
//! The agent loop journals every call as a step and checks permissions
//! first; this module parses a call and does the work.

mod files;

pub use files::{FileChange, FileMemory};

use crate::workspace::Workspace;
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
}

impl Tool {
    pub const ALL: [Self; 4] = [
        Self::ReadFile,
        Self::ListFiles,
        Self::WriteFile,
        Self::DeleteFile,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ReadFile => "read_file",
            Self::ListFiles => "list_files",
            Self::WriteFile => "write_file",
            Self::DeleteFile => "delete_file",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// Whether a call changes something. A side-effecting call whose outcome
    /// is unknown after a crash is never run again by itself (spec §7.4).
    pub fn side_effect(self) -> bool {
        matches!(self, Self::WriteFile | Self::DeleteFile)
    }

    /// The file permission a call needs (`[permissions.files]` in `bot.toml`).
    pub fn file_access(self) -> FileOp {
        match self {
            Self::ReadFile | Self::ListFiles => FileOp::Read,
            Self::WriteFile => FileOp::Write,
            Self::DeleteFile => FileOp::Delete,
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
    ReadFile(ReadArgs),
    ListFiles(ListArgs),
    WriteFile(WriteArgs),
    DeleteFile(PathArgs),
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
            Tool::ReadFile => Self::ReadFile(serde_json::from_str(arguments).map_err(bad)?),
            Tool::ListFiles => Self::ListFiles(serde_json::from_str(arguments).map_err(bad)?),
            Tool::WriteFile => Self::WriteFile(serde_json::from_str(arguments).map_err(bad)?),
            Tool::DeleteFile => Self::DeleteFile(serde_json::from_str(arguments).map_err(bad)?),
        })
    }

    pub fn tool(&self) -> Tool {
        match self {
            Self::ReadFile(_) => Tool::ReadFile,
            Self::ListFiles(_) => Tool::ListFiles,
            Self::WriteFile(_) => Tool::WriteFile,
            Self::DeleteFile(_) => Tool::DeleteFile,
        }
    }

    /// One line for the run's journal, e.g. `write_file src/lib.rs`.
    pub fn summary(&self) -> String {
        let target = match self {
            Self::ReadFile(a) => a.path.as_str(),
            Self::ListFiles(a) => a.path.as_str(),
            Self::WriteFile(a) => a.path.as_str(),
            Self::DeleteFile(a) => a.path.as_str(),
        };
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
}

impl Outcome {
    pub fn done(text: impl Into<String>, change: Option<FileChange>) -> Self {
        Self {
            ok: true,
            text: text.into(),
            change,
        }
    }

    pub fn refused(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: text.into(),
            change: None,
        }
    }
}

/// Run a call in a workspace. Blocking: file system work.
pub fn run(call: &Call, ws: &Workspace, memory: &FileMemory) -> Outcome {
    match call {
        Call::ReadFile(a) => files::read(ws, a),
        Call::ListFiles(a) => files::list(ws, a),
        Call::WriteFile(a) => files::write(ws, memory, a),
        Call::DeleteFile(a) => files::delete(ws, memory, &a.path),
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
    }

    #[test]
    fn calls_are_checked() {
        assert_eq!(
            Call::parse("read_file", r#"{"path":"src/a.rs","offset":3}"#).unwrap(),
            Call::ReadFile(ReadArgs {
                path: "src/a.rs".into(),
                offset: Some(3),
                limit: None
            })
        );
        assert_eq!(
            Call::parse("list_files", "").unwrap(),
            Call::ListFiles(ListArgs {
                path: ".".into(),
                recursive: false
            })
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
