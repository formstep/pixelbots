//! A call the model made: its arguments checked, which tool it is, and the
//! line it leaves in the run's journal.

use super::{
    AskBotArgs, AskYouArgs, BoardCall, BotProposal, BotsCall, DropMemoryArgs, FileCall,
    FindMemoriesArgs, JudgeMemoriesArgs, LeaveNoteArgs, OverviewArgs, ProjectFileCall,
    ProjectsCall, SaveMemoryArgs, SkillCall, Tool, board, card_comments, knowledge, mcp, results,
};
use forge_core::redact::Redactor;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::borrow::Cow;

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

/// A call of one of the bot's own tools: its skills, the factory's
/// knowledge, its memory, its project's files, and the lead's overview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnCall {
    Skill(SkillCall),
    ReadKnowledge(knowledge::reading::ReadKnowledgeArgs),
    SaveMemory(SaveMemoryArgs),
    DropMemory(DropMemoryArgs),
    JudgeMemories(JudgeMemoriesArgs),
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
            Tool::ReadKnowledge => Self::Own(OwnCall::ReadKnowledge(args(name, arguments)?)),
            Tool::ProposeNewSkill => {
                Self::Own(OwnCall::Skill(SkillCall::Create(args(name, arguments)?)))
            }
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
            Tool::JudgeMemories => Self::Own(OwnCall::JudgeMemories(args(name, arguments)?)),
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
            Self::Own(OwnCall::ReadKnowledge(_)) => Tool::ReadKnowledge,
            Self::Own(OwnCall::Skill(SkillCall::Create(_))) => Tool::ProposeNewSkill,
            Self::Own(OwnCall::Skill(SkillCall::Propose(_))) => Tool::ProposeSkillChange,
            Self::Knowledge(knowledge::Args::Brief(_)) => Tool::ProposeBrief,
            Self::Knowledge(knowledge::Args::Term(_)) => Tool::ProposeGlossaryTerm,
            Self::Knowledge(knowledge::Args::Decision(_)) => Tool::ProposeAdr,
            Self::Own(OwnCall::SaveMemory(_)) => Tool::SaveMemory,
            Self::Own(OwnCall::DropMemory(_)) => Tool::DropMemory,
            Self::Own(OwnCall::JudgeMemories(_)) => Tool::JudgeMemories,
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
            Self::Own(OwnCall::ReadKnowledge(k)) => Cow::Borrowed(k.target()),
            Self::Knowledge(k) => Cow::Owned(k.target()),
            Self::Projects(p) => Cow::Borrowed(p.target()),
            Self::Bots(b) => Cow::Borrowed(b.target()),
            Self::Own(OwnCall::SaveMemory(m)) => Cow::Borrowed(m.text.as_str()),
            Self::Own(OwnCall::DropMemory(m)) => Cow::Owned(format!("{}: {}", m.number, m.why)),
            Self::Own(OwnCall::JudgeMemories(m)) => Cow::Owned(m.target()),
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

#[cfg(test)]
mod tests {
    use super::super::files::{ListArgs, ReadArgs};
    use super::*;
    use serde_json::json;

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
            ("judge_memories", r#"{"held":[1],"project":"shop"}"#),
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
