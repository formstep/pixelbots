//! A call of one of the file tools: its arguments, what it acts on, and
//! whether it could go ahead, which is asked before you are.

use super::{FileMemory, acts_on, asked_write, edit, list, read, search};
use super::{check_delete, check_read, check_write, delete, write};
use crate::tools::{Outcome, Tool};
use crate::workspace::Workspace;
use forge_core::approval::AskedWrite;
use forge_core::redact::Redactor;
use forge_core::run::FileOp;
use serde::Deserialize;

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
            .then(|| acts_on(ws, self.path()))
            .flatten();
        changed.unwrap_or_else(|| self.path().to_string())
    }

    /// What a write or an edit would change in its file now, without
    /// `secrets`, to ask about; `None` for the other calls, or if it can't
    /// be told. Blocking: file system work.
    pub fn asked(&self, ws: &Workspace, secrets: &Redactor) -> Option<AskedWrite> {
        match self {
            Self::Write(w) => asked_write(ws, &w.path, &w.content, secrets),
            Self::Edit(e) => edit::asked(ws, e, secrets),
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
        FileCall::Read(a) => check_read(ws, &a.path),
        FileCall::List(a) => check_read(ws, &a.path),
        FileCall::Search(a) => search::check(ws, a),
        FileCall::Write(a) => check_write(ws, memory, &a.path),
        FileCall::Edit(a) => edit::check(ws, memory, a, secrets),
        FileCall::Delete(a) => check_delete(ws, memory, &a.path),
    }
}

/// Run a file tool call in a workspace. Blocking: file system work.
/// Commands go through [`crate::tools::command::run`] instead.
pub fn run_file_tool(
    call: &FileCall,
    ws: &Workspace,
    memory: &FileMemory,
    secrets: &Redactor,
) -> Outcome {
    match call {
        FileCall::Read(a) => read::run(ws, a, secrets),
        FileCall::List(a) => list::run(ws, a),
        FileCall::Search(a) => search::run(ws, a, secrets),
        FileCall::Write(a) => write(ws, memory, a),
        FileCall::Edit(a) => edit::run(ws, memory, a, secrets),
        FileCall::Delete(a) => delete(ws, memory, &a.path),
    }
}
