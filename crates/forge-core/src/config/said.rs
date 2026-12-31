//! A bot's rules in plain words, each on a line of its own, for you to read
//! on its page. `forged` decides by the rules themselves, never by these.
//!
//! Every rule has its line: one that's added to `[permissions]` without one
//! doesn't compile here.

use super::{BoardModes, FilePerms, GitPerms, McpRuleToml, PermissionsSection, Sandbox};
use crate::board::BoardAction;
use crate::git::GitAction;
use crate::permissions::{BotsRule, Grant, Mode, ProjectsRule};
use crate::run::FileOp;

/// What a bot may do, asks about or never does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub mode: Mode,
    /// `read files`, or a command's rule as it's written.
    pub what: String,
    pub is_command: bool,
}

impl Said {
    fn new(mode: Mode, what: impl Into<String>) -> Self {
        Self {
            mode,
            what: what.into(),
            is_command: false,
        }
    }

    fn command(mode: Mode, rule: &str) -> Self {
        Self {
            is_command: true,
            ..Self::new(mode, rule)
        }
    }
}

/// `rules`, line by line. What none of them covers, a bot asks about or
/// can't do.
pub fn said(rules: &PermissionsSection) -> Vec<Said> {
    let PermissionsSection {
        env,
        sandbox,
        commands,
        mcp,
        secrets,
        files,
        git,
        board,
        projects,
        bots,
    } = rules;
    let mut all = files_said(files);
    all.extend(git_said(git));
    all.extend(commands.iter().map(|c| Said::command(c.mode, &c.rule)));
    all.extend(mcp.iter().flat_map(mcp_said));
    all.extend(board_said(board));
    if *projects == ProjectsRule::Ask {
        all.push(Said::new(Mode::Ask, "propose a project, or changes to one"));
    }
    if *bots == BotsRule::Ask {
        all.push(Said::new(Mode::Ask, "propose a bot, or what one is told"));
    }
    all.extend(secrets.iter().map(|secret| {
        let given = secret.commands.join(", ");
        Said::new(
            Mode::Always,
            format!("give the secret {} to {given}", secret.name),
        )
    }));
    if !env.is_empty() {
        let names = env.join(", ");
        all.push(Said::new(
            Mode::Always,
            format!("give its commands {names}"),
        ));
    }
    if *sandbox == Sandbox::Never {
        all.push(Said::new(
            Mode::Always,
            "run commands without the sandbox, also when nobody is there",
        ));
    }
    all
}

/// The same of what you allowed on this Mac.
pub fn grant_said(grant: &Grant) -> Said {
    match grant {
        Grant::Command { rule, mode } => Said::command(*mode, rule),
        Grant::Files { op, mode } => Said::new(*mode, on_files(*op)),
        Grant::Git { action, mode } => Said::new(*mode, in_git(*action)),
        Grant::Board { action, mode } => Said::new(*mode, on_the_board(*action)),
        Grant::Mcp { server, tool, mode } => Said::new(*mode, format!("use {tool} of {server}")),
    }
}

fn files_said(files: &FilePerms) -> Vec<Said> {
    [FileOp::Read, FileOp::Write, FileOp::Delete]
        .map(|op| Said::new(files.mode(op), on_files(op)))
        .to_vec()
}

fn git_said(git: &GitPerms) -> [Said; 4] {
    let GitPerms {
        read,
        write,
        push,
        hooks,
    } = git;
    [
        (read, in_git(GitAction::Read)),
        (write, in_git(GitAction::Write)),
        (push, in_git(GitAction::Push)),
        (hooks, "run Git's hooks"),
    ]
    .map(|(mode, what)| Said::new(*mode, what))
}

fn mcp_said(rule: &McpRuleToml) -> Vec<Said> {
    let said = |tool: &str| Said::new(rule.mode, format!("use {tool} of {}", rule.server));
    if rule.tools.is_empty() {
        return vec![said("every tool")];
    }
    rule.tools.iter().map(|tool| said(tool)).collect()
}

fn board_said(board: &BoardModes) -> impl Iterator<Item = Said> {
    BoardAction::ALL
        .iter()
        .filter_map(|action| Some(Said::new(board.get(*action)?, on_the_board(*action))))
}

fn on_files(op: FileOp) -> &'static str {
    match op {
        FileOp::Read => "read files",
        FileOp::Write => "change files",
        FileOp::Delete => "delete files",
    }
}

fn in_git(action: GitAction) -> &'static str {
    match action {
        GitAction::Read => "read Git's history",
        GitAction::Write => "commit",
        GitAction::Push => "push",
    }
}

fn on_the_board(action: BoardAction) -> &'static str {
    match action {
        BoardAction::CreateCard => "make cards",
        BoardAction::Comment => "comment on cards",
        BoardAction::ReadyCard => "move a card to Ready, which starts its bot",
        BoardAction::MoveCard => "move cards",
        BoardAction::EditCard => "change what a card says",
        BoardAction::ProposeBrief => "propose what a project is about",
        BoardAction::ProposeGlossaryTerm => "propose a word for the glossary",
        BoardAction::ProposeAdr => "propose a decision",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::BotToml;

    fn lines(rules: &str) -> Vec<(Mode, String, bool)> {
        let toml = format!("[bot]\nid = \"qa\"\nname = \"QA\"\n\n[permissions]\n{rules}");
        let bot: BotToml = toml::from_str(&toml).unwrap();
        said(&bot.permissions)
            .into_iter()
            .map(|s| (s.mode, s.what, s.is_command))
            .collect()
    }

    fn has(all: &[(Mode, String, bool)], mode: Mode, what: &str) -> bool {
        all.iter().any(|(m, w, _)| *m == mode && w == what)
    }

    #[test]
    fn a_bot_without_rules_asks_about_files_and_git_and_runs_no_hook() {
        let all = lines("");
        assert_eq!(all.len(), 7);
        for what in [
            "read files",
            "change files",
            "delete files",
            "commit",
            "push",
        ] {
            assert!(has(&all, Mode::Ask, what), "{what}");
        }
        assert!(has(&all, Mode::Never, "run Git's hooks"));
    }

    #[test]
    fn every_rule_has_its_line() {
        let all = lines(
            "env = [\"PATH\", \"HOME\"]\n\
             sandbox = \"never\"\n\
             commands = [{ rule = \"cargo test …\", mode = \"always\" }]\n\
             mcp = [{ server = \"github\", mode = \"ask\" }, \
                    { server = \"web\", tools = [\"open\", \"find\"], mode = \"always\" }]\n\
             secrets = [{ name = \"NPM_TOKEN\", commands = [\"npm ci\"] }]\n\
             files = { read = \"always\", write = \"never\" }\n\
             board = { comment = \"always\", ready_card = \"ask\" }\n\
             projects = \"ask\"\n\
             bots = \"ask\"\n",
        );
        for (mode, what) in [
            (Mode::Always, "read files"),
            (Mode::Never, "change files"),
            (Mode::Ask, "delete files"),
            (Mode::Ask, "use every tool of github"),
            (Mode::Always, "use open of web"),
            (Mode::Always, "use find of web"),
            (Mode::Always, "comment on cards"),
            (Mode::Ask, "move a card to Ready, which starts its bot"),
            (Mode::Ask, "propose a project, or changes to one"),
            (Mode::Ask, "propose a bot, or what one is told"),
            (Mode::Always, "give the secret NPM_TOKEN to npm ci"),
            (Mode::Always, "give its commands PATH, HOME"),
            (
                Mode::Always,
                "run commands without the sandbox, also when nobody is there",
            ),
        ] {
            assert!(has(&all, mode, what), "{what}: {all:?}");
        }
        assert!(all.contains(&(Mode::Always, "cargo test …".into(), true)));
        // Of the board, only what the bot has a rule for.
        assert!(!all.iter().any(|(_, what, _)| what == "make cards"));
    }

    #[test]
    fn what_you_allowed_reads_like_a_rule() {
        let grants = [
            Grant::Command {
                rule: "git push".into(),
                mode: Mode::Always,
            },
            Grant::Files {
                op: FileOp::Delete,
                mode: Mode::Always,
            },
            Grant::Mcp {
                server: "web".into(),
                tool: "open".into(),
                mode: Mode::Never,
            },
            Grant::Board {
                action: BoardAction::CreateCard,
                mode: Mode::Always,
            },
        ];
        let said = grants.iter().map(grant_said).map(|s| s.what);
        let expected = ["git push", "delete files", "use open of web", "make cards"];
        assert_eq!(said.collect::<Vec<_>>(), expected);
    }
}
