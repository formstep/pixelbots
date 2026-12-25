//! What a bot asks to do that its rules don't allow (spec §8.4), and what
//! your answer may keep.

use super::cards::{EditAsk, MoveAsk};
use crate::board::{BoardAction, Priority};
use crate::diff::Change;
use crate::run::FileOp;
use crate::secret::SecretName;
use serde::{Deserialize, Serialize};

/// A bot asking for something its rules don't allow (spec §8.4): what it
/// would do, the bot's reason, and what an `always` answer would keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StoredPermissionAsk", into = "StoredPermissionAsk")]
pub struct PermissionAsk {
    /// The tool called, e.g. `run_command` or `delete_file`.
    pub tool: String,
    pub target: AskTarget,
    /// Why the bot says it needs it.
    pub reason: Option<String>,
    pub keep: Keep,
}

/// What a permission ask would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskTarget {
    /// A command line as Forge parsed it and would run it, in `cwd`;
    /// `asking` are the commands in it that aren't allowed yet, `given`
    /// the secrets each of its commands would be given, in their order
    /// (spec §16.2); empty if none is given any.
    Command {
        line: String,
        asking: Vec<String>,
        cwd: String,
        given: Vec<Vec<SecretName>>,
    },
    /// A file action on a path in the run's workspace; of a write, what it
    /// would change there, unless Forge can't tell.
    File {
        op: FileOp,
        path: String,
        write: Option<AskedWrite>,
    },
    /// A card the bot would make on `project`'s board, as the ask shows it:
    /// in Backlog, or in Ready when `ready` says for whom and what it
    /// starts (ADR 15).
    Card {
        project: String,
        title: String,
        description: String,
        labels: Vec<String>,
        priority: Option<Priority>,
        ready: Option<ReadyAsk>,
    },
    /// A comment the bot would write on card `card`, as the ask shows it.
    Comment { card: i64, text: String },
    /// A card the bot would move, whole, and what that starts.
    Move(Box<MoveAsk>),
    /// A card the bot would edit, and what it would change of it.
    Edit(Box<EditAsk>),
    /// A call of an MCP server's tool, with its arguments as JSON, as the
    /// ask shows them.
    Tool {
        server: String,
        tool: String,
        arguments: String,
    },
}

/// What a card a bot would make in Ready starts, as its ask shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyAsk {
    /// The bot responsible for it.
    pub assignee: String,
    /// What it starts, in words: `workflow build-feature`, or `a run of
    /// developer`.
    pub starts: String,
}

impl AskTarget {
    /// The board action asked about, if it is one: the rule that decides
    /// it, and that keeping the answer keeps.
    pub fn board_action(&self) -> Option<BoardAction> {
        match self {
            Self::Card { ready: None, .. } => Some(BoardAction::CreateCard),
            Self::Card { ready: Some(_), .. } => Some(BoardAction::ReadyCard),
            Self::Comment { .. } => Some(BoardAction::Comment),
            Self::Move(asked) => Some(asked.action()),
            Self::Edit(_) => Some(BoardAction::EditCard),
            Self::Command { .. } | Self::File { .. } | Self::Tool { .. } => None,
        }
    }
}

/// What a write would change in its file, or in a card's description, as
/// the ask shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskedWrite {
    /// Whether there's no such file yet, or the card has no description.
    pub new: bool,
    pub change: Change,
    /// All it would hold, to read where `change` leaves some out.
    pub text: String,
}

/// What an answer that keeps a rule (run, Mac, team) would keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keep {
    /// These rules, e.g. `npx playwright test …` or `files.delete`.
    Rules(Vec<String>),
    /// Nothing: only once or deny can be answered, for this reason.
    OnlyOnce(String),
}

impl Keep {
    /// Keep `rules`; with none, only once or deny can be answered.
    pub fn rules(rules: Vec<String>) -> Self {
        if rules.is_empty() {
            Self::OnlyOnce("nothing in it needs a rule now".into())
        } else {
            Self::Rules(rules)
        }
    }
}

/// A permission ask as stored, one flat JSON object; it reads back only
/// as a command, a file action, a card, a comment, a card's move or edit,
/// or a tool call, with rules or a reason there are none.
#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPermissionAsk {
    tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    asking: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file_op: Option<FileOp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    write: Option<AskedWrite>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    cwd: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    given: Vec<Vec<SecretName>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    board: Option<BoardAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    assignee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    starts: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    card: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    moving: Option<Box<MoveAsk>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    editing: Option<Box<EditAsk>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mcp_tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    arguments: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    only_once: Option<String>,
}

impl TryFrom<StoredPermissionAsk> for PermissionAsk {
    type Error = String;

    fn try_from(mut s: StoredPermissionAsk) -> Result<Self, String> {
        if let Some(target) = s.take_card_change()? {
            return Ok(Self {
                tool: s.tool,
                target,
                reason: s.reason,
                keep: keep_of(s.rules, s.only_once)?,
            });
        }
        let of_a_card = !(s.description.is_empty() && s.labels.is_empty() && s.priority.is_none());
        let a_card = matches!(
            s.board,
            Some(BoardAction::CreateCard | BoardAction::ReadyCard)
        );
        if of_a_card && !a_card {
            return Err("only a card's ask has a description, labels or a priority".into());
        }
        let ready = ready_of(s.board, s.assignee, s.starts)?;
        if s.write.is_some() && s.file_op != Some(FileOp::Write) {
            return Err("only a write's ask says what it would write".into());
        }
        let board = (s.board, s.project, s.title, s.card, s.text);
        let no_board = matches!(board, (None, None, None, None, None));
        let tool = (s.server, s.mcp_tool, s.arguments);
        let no_tool = matches!(tool, (None, None, None));
        // Only a command names commands, a folder to run in, or secrets.
        let only_its_own = s.asking.is_empty() && s.cwd.is_empty() && s.given.is_empty();
        let target = match (s.command, s.file_op, s.path, board) {
            (None, None, None, _) if no_board && only_its_own => match tool {
                (Some(server), Some(tool), Some(arguments)) => AskTarget::Tool {
                    server,
                    tool,
                    arguments,
                },
                _ => return Err("a tool call's ask names its server, tool and arguments".into()),
            },
            _ if !no_tool => {
                return Err(
                    "a permission ask is one command, file action, card, comment \
                            or tool call"
                        .into(),
                );
            }
            (Some(line), None, None, _) if no_board => AskTarget::Command {
                line,
                asking: s.asking,
                cwd: s.cwd,
                given: s.given,
            },
            (None, Some(op), Some(path), _)
                if no_board && s.asking.is_empty() && s.given.is_empty() =>
            {
                AskTarget::File {
                    op,
                    path,
                    write: s.write,
                }
            }
            (
                None,
                None,
                None,
                (
                    Some(BoardAction::CreateCard | BoardAction::ReadyCard),
                    Some(project),
                    Some(title),
                    None,
                    None,
                ),
            ) if only_its_own => AskTarget::Card {
                project,
                title,
                description: s.description,
                labels: s.labels,
                priority: s.priority,
                ready,
            },
            (
                None,
                None,
                None,
                (Some(BoardAction::Comment), None, None, Some(card), Some(text)),
            ) if only_its_own => AskTarget::Comment { card, text },
            _ => {
                return Err(
                    "a permission ask is a command, a file action, a card or a comment".into(),
                );
            }
        };
        Ok(Self {
            tool: s.tool,
            target,
            reason: s.reason,
            keep: keep_of(s.rules, s.only_once)?,
        })
    }
}

/// What a stored ask keeps: its rules, or why there are none.
fn keep_of(rules: Vec<String>, only_once: Option<String>) -> Result<Keep, String> {
    match (rules.is_empty(), only_once) {
        (false, None) => Ok(Keep::Rules(rules)),
        (true, Some(why)) => Ok(Keep::OnlyOnce(why)),
        _ => Err("a permission ask keeps its rules or says why it can't".into()),
    }
}

impl StoredPermissionAsk {
    /// The card's move or edit it's about, if it is one. It names the rule
    /// that decides it, and nothing any other ask has.
    fn take_card_change(&mut self) -> Result<Option<AskTarget>, String> {
        let target = match (self.moving.take(), self.editing.take()) {
            (None, None) => return Ok(None),
            (Some(moving), None) => AskTarget::Move(moving),
            (None, Some(editing)) => AskTarget::Edit(editing),
            (Some(_), Some(_)) => {
                return Err("a permission ask moves a card or edits one, not both".into());
            }
        };
        let older = match (&target, self.board) {
            (AskTarget::Move(moving), Some(rule)) => moving.was_under(rule),
            _ => false,
        };
        let only_its_own = Self {
            tool: self.tool.clone(),
            board: if older {
                self.board
            } else {
                target.board_action()
            },
            reason: self.reason.clone(),
            rules: self.rules.clone(),
            only_once: self.only_once.clone(),
            ..Self::default()
        };
        if *self != only_its_own {
            return Err("a card's move or edit names the rule for it, and nothing else".into());
        }
        Ok(Some(target))
    }
}

/// What a stored card ask in Ready starts: only a `ready_card` ask names
/// its assignee and what it starts, and it names both.
fn ready_of(
    board: Option<BoardAction>,
    assignee: Option<String>,
    starts: Option<String>,
) -> Result<Option<ReadyAsk>, String> {
    match (board, assignee, starts) {
        (Some(BoardAction::ReadyCard), Some(assignee), Some(starts)) => {
            Ok(Some(ReadyAsk { assignee, starts }))
        }
        (Some(BoardAction::ReadyCard), _, _) => {
            Err("a card in Ready's ask says for whom and what it starts".into())
        }
        (_, None, None) => Ok(None),
        _ => Err("only a card in Ready's ask names an assignee or what it starts".into()),
    }
}

impl From<PermissionAsk> for StoredPermissionAsk {
    fn from(a: PermissionAsk) -> Self {
        let (rules, only_once) = match a.keep {
            Keep::Rules(rules) => (rules, None),
            Keep::OnlyOnce(why) => (Vec::new(), Some(why)),
        };
        let mut stored = Self {
            tool: a.tool,
            command: None,
            asking: Vec::new(),
            file_op: None,
            path: None,
            write: None,
            cwd: String::new(),
            given: Vec::new(),
            board: a.target.board_action(),
            project: None,
            title: None,
            description: String::new(),
            labels: Vec::new(),
            priority: None,
            assignee: None,
            starts: None,
            card: None,
            text: None,
            moving: None,
            editing: None,
            server: None,
            mcp_tool: None,
            arguments: None,
            reason: a.reason,
            rules,
            only_once,
        };
        match a.target {
            AskTarget::Command {
                line,
                asking,
                cwd,
                given,
            } => {
                (stored.command, stored.asking, stored.cwd, stored.given) =
                    (Some(line), asking, cwd, given);
            }
            AskTarget::File { op, path, write } => {
                (stored.file_op, stored.path, stored.write) = (Some(op), Some(path), write);
            }
            AskTarget::Card {
                project,
                title,
                description,
                labels,
                priority,
                ready,
            } => {
                (stored.project, stored.title) = (Some(project), Some(title));
                (stored.description, stored.labels, stored.priority) =
                    (description, labels, priority);
                if let Some(ReadyAsk { assignee, starts }) = ready {
                    (stored.assignee, stored.starts) = (Some(assignee), Some(starts));
                }
            }
            AskTarget::Comment { card, text } => {
                (stored.card, stored.text) = (Some(card), Some(text));
            }
            AskTarget::Move(moving) => stored.moving = Some(moving),
            AskTarget::Edit(editing) => stored.editing = Some(editing),
            AskTarget::Tool {
                server,
                tool,
                arguments,
            } => {
                (stored.server, stored.mcp_tool, stored.arguments) =
                    (Some(server), Some(tool), Some(arguments));
            }
        }
        stored
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redact::Redactor;

    #[test]
    fn a_permission_ask_is_stored_flat_and_reads_back_only_whole() {
        use serde_json::json;
        let command = PermissionAsk {
            tool: "run_command".into(),
            target: AskTarget::Command {
                line: "cargo test".into(),
                asking: vec!["cargo test".into()],
                cwd: "/p".into(),
                given: vec![vec![SecretName::new("DATABASE_URL").unwrap()]],
            },
            reason: Some("check".into()),
            keep: Keep::Rules(vec!["cargo test".into()]),
        };
        let stored = json!({ "tool": "run_command", "command": "cargo test",
            "asking": ["cargo test"], "cwd": "/p", "given": [["DATABASE_URL"]], "reason": "check",
            "rules": ["cargo test"] });
        assert_eq!(serde_json::to_value(&command).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            command
        );
        let file = PermissionAsk {
            tool: "write_file".into(),
            target: AskTarget::File {
                op: FileOp::Write,
                path: "a.txt".into(),
                write: Some(AskedWrite {
                    new: true,
                    change: Change::between("", "one\n", &Redactor::default()),
                    text: "one\n".into(),
                }),
            },
            reason: None,
            keep: Keep::OnlyOnce("a factory policy asks each time".into()),
        };
        let write = json!({ "new": true, "text": "one\n", "change": { "added": 1, "removed": 0,
            "lines": [{ "kind": "added", "line": 1, "text": "one" }] } });
        let stored = json!({ "tool": "write_file", "file_op": "write", "path": "a.txt",
            "write": write.clone(), "only_once": "a factory policy asks each time" });
        assert_eq!(serde_json::to_value(&file).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            file
        );
        // As M1 stored them: a file ask with the workspace as its `cwd`.
        let older = json!({ "tool": "delete_file", "file_op": "delete", "path": "a.txt",
            "cwd": "/p", "rules": ["files.delete"] });
        serde_json::from_value::<PermissionAsk>(older).expect("an older file ask");

        for bad in [
            json!({ "tool": "t", "cwd": "/p", "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "file_op": "delete", "path": "a",
                "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "rules": ["x"] }),
            json!({ "tool": "t", "path": "a", "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "path": "a", "asking": ["ls"],
                "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "path": "a", "given": ["K"],
                "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "write": write.clone(), "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "path": "a", "write": write.clone(),
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "write": write,
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 1, "text": "x", "given": ["K"],
                "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls" }),
            json!({ "tool": "t", "command": "ls", "rules": ["ls"], "only_once": "why" }),
            json!({ "tool": "t", "command": "ls", "rules": ["ls"], "granted": true }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    /// A card in Ready says for whom and what it starts (ADR 15); no
    /// other ask says either.
    #[test]
    fn a_card_in_ready_s_ask_reads_back_only_whole() {
        use serde_json::json;
        let ready = PermissionAsk {
            tool: "create_ready_card".into(),
            target: AskTarget::Card {
                project: "app".into(),
                title: "Export CSV".into(),
                description: String::new(),
                labels: Vec::new(),
                priority: None,
                ready: Some(ReadyAsk {
                    assignee: "developer".into(),
                    starts: "workflow feature".into(),
                }),
            },
            reason: None,
            keep: Keep::Rules(vec!["board.ready_card".into()]),
        };
        let stored = json!({ "tool": "create_ready_card", "board": "ready_card",
            "project": "app", "title": "Export CSV", "assignee": "developer",
            "starts": "workflow feature", "rules": ["board.ready_card"] });
        assert_eq!(serde_json::to_value(&ready).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            ready
        );
        for bad in [
            json!({ "tool": "t", "board": "ready_card", "title": "a", "rules": ["x"] }),
            json!({ "tool": "t", "board": "ready_card", "title": "a", "assignee": "d",
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "ready_card", "title": "a", "starts": "w",
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "assignee": "d",
                "starts": "w", "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "assignee": "d", "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "starts": "w", "rules": ["x"] }),
            json!({ "tool": "t", "board": "ready_card", "card": 3, "text": "hi",
                "assignee": "d", "starts": "w", "rules": ["x"] }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_board_ask_is_stored_flat_and_reads_back_only_whole() {
        use serde_json::json;
        let card = PermissionAsk {
            tool: "create_card".into(),
            target: AskTarget::Card {
                project: "app".into(),
                title: "Flaky test".into(),
                description: "It fails one run in five.".into(),
                labels: vec!["tests".into()],
                priority: Some(Priority::High),
                ready: None,
            },
            reason: Some("found it".into()),
            keep: Keep::Rules(vec!["board.create_card".into()]),
        };
        let stored = json!({ "tool": "create_card", "board": "create_card", "project": "app",
            "title": "Flaky test", "description": "It fails one run in five.",
            "labels": ["tests"], "priority": "high", "reason": "found it",
            "rules": ["board.create_card"] });
        assert_eq!(serde_json::to_value(&card).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            card
        );
        let comment = PermissionAsk {
            tool: "comment_on_card".into(),
            target: AskTarget::Comment {
                card: 3,
                text: "Fixed in abc123".into(),
            },
            reason: None,
            keep: Keep::OnlyOnce("a factory policy asks each time for board.comment".into()),
        };
        let stored = json!({ "tool": "comment_on_card", "board": "comment", "card": 3,
            "text": "Fixed in abc123",
            "only_once": "a factory policy asks each time for board.comment" });
        assert_eq!(serde_json::to_value(&comment).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            comment
        );
        // As M3 stored them: only the title, and the project that bringing
        // the database along gave each.
        let older = json!({ "tool": "create_card", "board": "create_card", "project": "app",
            "title": "a", "rules": ["board.create_card"] });
        serde_json::from_value::<PermissionAsk>(older).expect("an older card ask");
        // A board ask is one action, whole, and nothing else.
        for bad in [
            // It doesn't say on whose board.
            json!({ "tool": "create_card", "board": "create_card", "title": "a",
                "rules": ["board.create_card"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "description": "x", "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "labels": ["x"], "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "priority": "high", "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "card": 3,
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "command": "ls",
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "cwd": "/p",
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "text": "hi", "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "project": "app", "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "file_op": "delete", "path": "a", "rules": ["x"] }),
            json!({ "tool": "t", "board": "move", "card": 3, "rules": ["x"] }),
            json!({ "tool": "t", "title": "a", "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "card": 3, "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "path": "a", "text": "x",
                "rules": ["x"] }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_tool_calls_ask_is_stored_flat_and_reads_back_only_whole() {
        use serde_json::json;
        let call = PermissionAsk {
            tool: "github__get_issue".into(),
            target: AskTarget::Tool {
                server: "github".into(),
                tool: "get_issue".into(),
                arguments: r#"{"id":"7"}"#.into(),
            },
            reason: None,
            keep: Keep::Rules(vec!["github.get_issue".into()]),
        };
        let stored = json!({ "tool": "github__get_issue", "server": "github",
            "mcp_tool": "get_issue", "arguments": r#"{"id":"7"}"#,
            "rules": ["github.get_issue"] });
        assert_eq!(serde_json::to_value(&call).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            call
        );
        for bad in [
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "arguments": "{}", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "command": "ls", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "file_op": "delete", "path": "a", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "board": "comment", "card": 3, "text": "x", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "given": ["K"], "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "cwd": "/p", "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "server": "github", "rules": ["x"] }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    /// Secrets are given to a command's parts alone. The lists above write
    /// `given` as names, which no ask reads at all; here it's written as
    /// it's stored, a list of names for each part, so what refuses it is
    /// the rule and not its shape.
    #[test]
    fn only_a_commands_ask_says_which_secrets_are_given() {
        use serde_json::json;
        let given = json!([["DATABASE_URL"]]);
        let command = json!({ "tool": "t", "command": "ls", "given": given.clone(),
            "rules": ["x"] });
        serde_json::from_value::<PermissionAsk>(command).expect("a command's ask");
        for bad in [
            json!({ "tool": "t", "file_op": "delete", "path": "a", "given": given.clone(),
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "given": given.clone(),
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 1, "text": "x",
                "given": given.clone(), "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "given": given, "rules": ["x"] }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    /// Nor does any other ask say which commands it asks about: a line's
    /// parts are a command's alone.
    #[test]
    fn only_a_commands_ask_says_which_commands_it_asks_about() {
        use serde_json::json;
        let command = json!({ "tool": "t", "command": "ls && pwd", "asking": ["ls"],
            "rules": ["x"] });
        serde_json::from_value::<PermissionAsk>(command).expect("a command's ask");
        for bad in [
            json!({ "tool": "t", "board": "create_card", "title": "a", "asking": ["ls"],
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 1, "text": "x",
                "asking": ["ls"], "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "asking": ["ls"], "rules": ["x"] }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn keeping_no_rules_is_only_once() {
        assert_eq!(
            Keep::rules(Vec::new()),
            Keep::OnlyOnce("nothing in it needs a rule now".into())
        );
        assert_eq!(
            Keep::rules(vec!["ls".into()]),
            Keep::Rules(vec!["ls".into()])
        );
    }
}
