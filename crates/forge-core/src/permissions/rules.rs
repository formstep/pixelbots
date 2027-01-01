//! Rules as written (spec §8.2): a command rule, a file rule, a git rule,
//! a board rule, a grant, and the rule suggested for keeping an answer.

use super::RuleSet;
use crate::board::BoardAction;
use crate::command::{ParseError, parse, program_name, quote};
use crate::git::GitAction;
use crate::run::FileOp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Always,
    #[default]
    Ask,
    Never,
}

/// Whether a bot may propose projects and changes to them, and carry your
/// words to any project's cards (`projects = "ask"` in `bot.toml`, ADR 50).
///
/// Each project is yours to say yes to, so there's no `always` to write, no
/// answer of yours keeps one, and without the rule a bot may do none of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectsRule {
    Ask,
    #[default]
    Never,
}

/// Whether a bot may propose a new bot, or new instructions for one there is
/// (`bots = "ask"` in `bot.toml`, ADR 51).
///
/// Each is yours to say yes to, as [`ProjectsRule`] says of a project: no
/// `always`, no answer that's kept, and never without the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BotsRule {
    Ask,
    #[default]
    Never,
}

str_enum!(
    /// Where a rule came from. Used for display and audit; precedence is the
    /// same for all sources except that `never` always wins.
    RuleSource {
        /// `policies/` in the factory repo.
        FactoryPolicy => "factory_policy",
        /// `bots/<id>/bot.toml` (team rule).
        Bot => "bot",
        /// Your grant on this Mac (`local.toml`).
        PersonalGrant => "personal_grant",
        /// A grant for one run.
        RunGrant => "run_grant",
        /// What every run a routine started may do, and may not (spec
        /// §9.1).
        AutomatedRun => "automated_run",
        /// What a workflow step's bot may not do on its run's branch:
        /// forged commits each step's work (ADR 14).
        WorkflowBranch => "workflow_branch",
    }
);

impl RuleSource {
    /// Where a rule comes from, for messages.
    pub fn place(self) -> &'static str {
        match self {
            Self::FactoryPolicy => "a factory policy",
            Self::Bot => "the bot's bot.toml",
            Self::PersonalGrant => "your grants on this Mac",
            Self::RunGrant => "this run's grants",
            Self::AutomatedRun => "the rules of automated runs",
            Self::WorkflowBranch => {
                "the rules of a workflow's branch, where forged commits each step's work when \
                 it ends"
            }
        }
    }
}

/// A command rule: exact words, or a prefix ending in `…` (or `...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRule {
    pub words: Vec<String>,
    pub prefix: bool,
    pub mode: Mode,
    pub source: RuleSource,
    /// The rule as written, for display.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuleError {
    #[error("rule `{0}` is empty")]
    Empty(String),
    #[error("rule `{0}` must be one command, without operators or redirects")]
    NotSingle(String),
    #[error("rule `{0}`: `…` may only be the last word")]
    MisplacedEllipsis(String),
    #[error(
        "rule `{0}` sets a variable; no rule can, as a variable can change what any program \
         does, so such a command is asked about each time"
    )]
    SetsVariables(String),
    #[error("rule `{rule}`: {reason}")]
    Parse { rule: String, reason: ParseError },
    #[error("`{0}` isn't a bot of this factory, so its rules aren't known")]
    UnknownBot(String),
}

/// Whether a rule's word is the one for any words that remain.
pub fn is_ellipsis(w: &str) -> bool {
    w == "…" || w == "..."
}

impl CommandRule {
    pub fn parse(text: &str, mode: Mode, source: RuleSource) -> Result<Self, RuleError> {
        let line = match parse(text) {
            Ok(line) => line,
            Err(ParseError::Empty) => return Err(RuleError::Empty(text.to_string())),
            Err(reason) => {
                return Err(RuleError::Parse {
                    rule: text.to_string(),
                    reason,
                });
            }
        };
        let [segment] = line.segments.as_slice() else {
            return Err(RuleError::NotSingle(text.to_string()));
        };
        if !segment.redirects.is_empty() {
            return Err(RuleError::NotSingle(text.to_string()));
        }
        if segment.sets_variables() {
            return Err(RuleError::SetsVariables(text.to_string()));
        }
        let mut words = segment.words.clone();
        let prefix = words.last().is_some_and(|w| is_ellipsis(w));
        if prefix {
            words.pop();
        }
        if words.iter().any(|w| is_ellipsis(w)) {
            return Err(RuleError::MisplacedEllipsis(text.to_string()));
        }
        if words.is_empty() {
            return Err(RuleError::Empty(text.to_string()));
        }
        Ok(Self {
            words,
            prefix,
            mode,
            source,
            text: text.to_string(),
        })
    }

    /// Whether the rule covers `argv`. An `always` covers exactly its
    /// words; a `never` or a factory policy's `ask` also covers its program
    /// by any path or case (`/bin/rm`, `RM`: one program on a Mac's disk),
    /// so a rule that holds a bot back can't be stepped around. Program
    /// names besides ASCII never get here: they're refused.
    pub fn matches(&self, argv: &[String]) -> bool {
        let n = self.words.len();
        if argv.len() < n || (!self.prefix && argv.len() != n) {
            return false;
        }
        let restricts = self.mode == Mode::Never
            || (self.mode == Mode::Ask && self.source == RuleSource::FactoryPolicy);
        let program = if restricts {
            same_program(&argv[0], &self.words[0])
        } else {
            argv[0] == self.words[0]
        };
        program && argv[1..n] == self.words[1..]
    }

    /// The commands covered both by this rule and by `other`, each read as
    /// an `always`: exactly those the narrower of the two covers, or none.
    pub fn narrower<'a>(&'a self, other: &'a Self) -> Option<&'a Self> {
        let (n, m) = (self.words.len(), other.words.len());
        let (wide, narrow) = if n < m || (n == m && self.prefix) {
            (self, other)
        } else {
            (other, self)
        };
        let both = narrow.words.starts_with(&wide.words)
            && (wide.prefix || narrow.words.len() == wide.words.len());
        both.then_some(narrow)
    }
}

/// Whether two program words name the same program: the same file name,
/// as a Mac's disk compares ASCII names, in any case.
pub fn same_program(a: &str, b: &str) -> bool {
    let (a, b) = (program_name(a), program_name(b));
    a.eq_ignore_ascii_case(b)
        || (crate::browser::is_cli(&a.to_ascii_lowercase())
            && crate::browser::is_cli(&b.to_ascii_lowercase()))
}

/// The rule an `always` answer to an ask suggests (spec §8.4).
///
/// The program and up to two subcommand words, then `…` if more follows:
/// `npx playwright test web/a.spec.ts` becomes `npx playwright test …`.
/// `forge browser chrome` takes one more, as `chrome` says only where: a
/// yes to reading a page there is none to clicking in it (ADR 43).
/// Without a subcommand word the rule is the exact command, so `rm -rf
/// target` never covers `rm -rf other`. `None` if no rule can say it: a
/// word holding `…`, or one that is `...`, would read as "anything" in a
/// rule.
pub fn suggest_rule(argv: &[String]) -> Option<String> {
    if argv.iter().any(|w| w.contains('…') || is_ellipsis(w)) {
        return None;
    }
    let (program, rest) = argv.split_first()?;
    let in_chrome = crate::browser::browser_words(argv)
        .is_some_and(|words| words.first().is_some_and(|word| word == "chrome"));
    let most = if in_chrome { 3 } else { 2 };
    let subcommands = rest
        .iter()
        .take(most)
        .take_while(|w| is_subcommand(w))
        .count();
    let text = if subcommands == 0 || subcommands == rest.len() {
        argv.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ")
    } else {
        let mut words: Vec<String> = std::iter::once(program)
            .chain(&rest[..subcommands])
            .map(|w| quote(w))
            .collect();
        words.push("…".into());
        words.join(" ")
    };
    let rule = CommandRule::parse(&text, Mode::Always, RuleSource::RunGrant).ok()?;
    rule.matches(argv).then_some(text)
}

/// A word that names a subcommand, like `test` or `run-script`, not an
/// option, a path or a value.
fn is_subcommand(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A permission given beyond the team rules: on this Mac (a personal
/// grant, in `local.toml`) or for one run (a run grant).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Grant {
    Command {
        rule: String,
        mode: Mode,
    },
    Files {
        op: FileOp,
        mode: Mode,
    },
    /// One kind of git action, as the bot's `git` rules have it. An answer
    /// about a command keeps a command rule instead.
    Git {
        action: GitAction,
        mode: Mode,
    },
    Board {
        action: BoardAction,
        mode: Mode,
    },
    /// One tool of an MCP server.
    Mcp {
        server: String,
        tool: String,
        mode: Mode,
    },
}

impl Grant {
    pub fn mode(&self) -> Mode {
        match self {
            Self::Command { mode, .. }
            | Self::Files { mode, .. }
            | Self::Git { mode, .. }
            | Self::Board { mode, .. }
            | Self::Mcp { mode, .. } => *mode,
        }
    }

    /// The grant as a rule from `source`; a command grant must be a valid rule.
    pub fn to_rules(&self, source: RuleSource) -> Result<RuleSet, RuleError> {
        Ok(match self {
            Self::Command { rule, mode } => RuleSet {
                commands: vec![CommandRule::parse(rule, *mode, source)?],
                ..RuleSet::default()
            },
            Self::Files { op, mode } => RuleSet {
                files: vec![FileRule {
                    op: *op,
                    mode: *mode,
                    source,
                }],
                ..RuleSet::default()
            },
            Self::Git { action, mode } => RuleSet {
                git: vec![GitRule {
                    action: *action,
                    mode: *mode,
                    source,
                }],
                ..RuleSet::default()
            },
            Self::Board { action, mode } => RuleSet {
                board: vec![BoardRule {
                    action: *action,
                    mode: *mode,
                    source,
                }],
                ..RuleSet::default()
            },
            Self::Mcp { server, tool, mode } => RuleSet {
                mcp: vec![McpRule {
                    server: server.clone(),
                    tools: vec![tool.clone()],
                    mode: *mode,
                    source,
                }],
                ..RuleSet::default()
            },
        })
    }
}

/// A rule for an MCP server's tools (`mcp = [{ server, tools, mode }]`,
/// spec §8.1): the tools it names, or with none, every tool the server
/// has. Arguments aren't ruled (spec: v1.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpRule {
    pub server: String,
    pub tools: Vec<String>,
    pub mode: Mode,
    pub source: RuleSource,
}

impl McpRule {
    pub fn matches(&self, server: &str, tool: &str) -> bool {
        self.server == server && (self.tools.is_empty() || self.tools.iter().any(|t| t == tool))
    }
}

/// A rule for one kind of file access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileRule {
    pub op: FileOp,
    pub mode: Mode,
    pub source: RuleSource,
}

/// A rule for one board action (`board = { create_card, comment }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardRule {
    pub action: BoardAction,
    pub mode: Mode,
    pub source: RuleSource,
}

/// A rule for one kind of git action (`git = { read, write, push }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GitRule {
    pub action: GitAction,
    pub mode: Mode,
    pub source: RuleSource,
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::permissions::Verdict;

    #[test]
    fn public_and_legacy_names_cannot_escape_a_browser_restriction() {
        for (first, other) in [("forge", "pixelbots"), ("pixelbots", "forge")] {
            let command = parse(&format!("{other} browser read https://example.com")).unwrap();
            for (mode, source, expected) in [
                (Mode::Never, RuleSource::Bot, Verdict::Deny),
                (Mode::Ask, RuleSource::FactoryPolicy, Verdict::Ask),
            ] {
                let restriction = format!("/bin/{} browser read …", first.to_ascii_uppercase());
                let grant = format!("{other} browser read …");
                let rules = RuleSet {
                    commands: vec![
                        CommandRule::parse(&restriction, mode, source).unwrap(),
                        CommandRule::parse(&grant, Mode::Always, RuleSource::Bot).unwrap(),
                    ],
                    ..RuleSet::default()
                };
                assert_eq!(rules.decide_command(&command).verdict, expected);
            }
        }
    }

    #[test]
    fn three_dots_also_mean_prefix() {
        let r = rule("cargo ...", Mode::Always);
        assert!(r.prefix);
        assert_eq!(r.words, vec!["cargo"]);
    }

    #[test]
    fn bad_rules_are_rejected() {
        assert!(matches!(
            CommandRule::parse("", Mode::Always, RuleSource::Bot),
            Err(RuleError::Empty(_))
        ));
        assert!(matches!(
            CommandRule::parse("…", Mode::Always, RuleSource::Bot),
            Err(RuleError::Empty(_))
        ));
        assert!(matches!(
            CommandRule::parse("a && b", Mode::Always, RuleSource::Bot),
            Err(RuleError::NotSingle(_))
        ));
        assert!(matches!(
            CommandRule::parse("cargo test > x", Mode::Always, RuleSource::Bot),
            Err(RuleError::NotSingle(_))
        ));
        assert!(matches!(
            CommandRule::parse("cargo … test", Mode::Always, RuleSource::Bot),
            Err(RuleError::MisplacedEllipsis(_))
        ));
        assert!(matches!(
            CommandRule::parse("echo $HOME", Mode::Always, RuleSource::Bot),
            Err(RuleError::Parse { .. })
        ));
    }

    #[test]
    fn a_never_or_a_cap_covers_its_program_by_any_path_or_case() {
        let mut commands = vec![
            sourced("rm …", Mode::Never, RuleSource::Bot),
            sourced("curl …", Mode::Ask, RuleSource::FactoryPolicy),
            sourced("rmdir …", Mode::Always, RuleSource::Bot),
        ];
        // Each variant is allowed by a rule of its own: the `never` and
        // the cap still win.
        for allowed in ["/bin/rm", "RM", "./Rm", "curl", "/usr/bin/curl", "CURL"] {
            let rule = format!("{allowed} …");
            commands.push(sourced(&rule, Mode::Always, RuleSource::PersonalGrant));
        }
        let rules = RuleSet {
            commands,
            ..RuleSet::default()
        };
        let verdict = |cmd: &str| rules.decide_command(&parse(cmd).unwrap()).verdict;
        for never in ["rm -rf src", "/bin/rm -rf src", "RM -rf src", "./Rm x"] {
            assert_eq!(verdict(never), Verdict::Deny, "{never}");
        }
        for capped in ["curl x", "/usr/bin/curl x", "CURL x"] {
            assert_eq!(verdict(capped), Verdict::Ask, "{capped}");
        }
        assert_eq!(verdict("rmdir x"), Verdict::Allow, "another program");
        // An `always` stays exact.
        let exact = RuleSet {
            commands: vec![sourced("ls …", Mode::Always, RuleSource::Bot)],
            ..RuleSet::default()
        };
        let verdict = |cmd: &str| exact.decide_command(&parse(cmd).unwrap()).verdict;
        assert_eq!(verdict("ls -la"), Verdict::Allow);
        assert_eq!(verdict("/bin/ls -la"), Verdict::Ask);
        assert_eq!(verdict("LS -la"), Verdict::Ask);
    }

    #[test]
    fn a_never_covers_its_program_in_every_spelling_the_disk_takes() {
        // APFS takes `ſ` (U+017F) for `s`, `K` (U+212A) for `k`, `ß` and
        // `ẞ` for `ss`, and the ligatures `ﬀ ﬁ ﬂ ﬃ ﬄ ﬅ ﬆ` for their letters:
        // `/bin/ſh` runs `/bin/sh` and `ßh` runs `ssh`. A program named in
        // anything but ASCII is refused, whatever allows it.
        let rules = RuleSet {
            commands: vec![
                sourced("sh …", Mode::Never, RuleSource::FactoryPolicy),
                sourced("kill …", Mode::Never, RuleSource::Bot),
                sourced("ssh …", Mode::Never, RuleSource::Bot),
                sourced("find …", Mode::Never, RuleSource::Bot),
                sourced("stat …", Mode::Ask, RuleSource::FactoryPolicy),
                sourced("\u{17F}h …", Mode::Always, RuleSource::PersonalGrant),
                sourced("\u{17F}\u{17F}h …", Mode::Always, RuleSource::PersonalGrant),
                sourced("\u{DF}h …", Mode::Always, RuleSource::Bot),
                sourced("\u{FB06}at …", Mode::Always, RuleSource::Bot),
            ],
            ..RuleSet::default()
        };
        let decide = |cmd: &str| rules.decide_command(&parse(cmd).unwrap());
        for never in ["SH -c x", "/bin/Sh -c x", "KILL 1", "Ssh host"] {
            assert_eq!(decide(never).verdict, Verdict::Deny, "{never}");
        }
        for spelled in [
            "\u{17F}h -c x",
            "/bin/\u{17F}h -c x",
            "\u{212A}ill 1",
            "/bin/\u{212A}ILL 1",
            "\u{17F}\u{17F}h host",
            "\u{DF}h host",
            "/usr/bin/\u{DF}h host",
            "\u{1E9E}H host",
            "\u{FB01}nd . -delete",
            "/usr/bin/\u{FB01}nd .",
            "\u{FB06}at -s",
            "\u{FB05}at -s",
            "\u{FB00}mpeg x",
            "\u{FB02}ock x",
            "\u{FB03}x",
            "\u{FB04}x",
            "./b\u{FC}cher/tool",
        ] {
            let decided = decide(spelled);
            assert_eq!(decided.verdict, Verdict::Deny, "{spelled}");
            let why = decided.segments[0].refused.as_deref().unwrap_or_default();
            assert!(why.contains("whose name isn't ASCII"), "{spelled}: {why}");
        }
        assert!(same_program("/bin/sh", "SH"));
        assert!(!same_program("sh", "sh2"));
    }

    #[test]
    fn what_two_rules_both_cover_is_what_the_narrower_one_does() {
        let narrower = |a: &str, b: &str| {
            let (a, b) = (rule(a, Mode::Always), rule(b, Mode::Always));
            let one_way = a.narrower(&b).map(|r| r.text.clone());
            let other_way = b.narrower(&a).map(|r| r.text.clone());
            assert_eq!(one_way, other_way, "{} {}", a.text, b.text);
            one_way
        };
        for (a, b) in [
            ("npm test", "npm test"),
            ("npm test …", "npm test"),
            ("npm test …", "npm test --watch"),
            ("npm …", "npm test …"),
            ("npm test …", "npm test …"),
        ] {
            assert_eq!(narrower(a, b).as_deref(), Some(b), "{a} and {b}");
        }
        for (a, b) in [
            ("npm test", "npm test --watch"),
            ("npm test --watch", "npm test"),
            ("npm test …", "npm run …"),
            ("npm test …", "npm"),
            ("npm test", "./npm test"),
            ("npm te", "npm test"),
            ("npm te …", "npm test …"),
        ] {
            assert_eq!(narrower(a, b), None, "{a} and {b}");
        }
    }

    /// No rule allows a command that sets a variable, or starts one through
    /// `env` in a way Forge doesn't read.
    #[test]
    fn no_rule_sets_a_variable() {
        let parsed = |text: &str| CommandRule::parse(text, Mode::Always, RuleSource::Bot);
        let sets = parsed("env A=1 cargo test");
        assert!(matches!(sets, Err(RuleError::SetsVariables(_))), "{sets:?}");
        for text in [
            "env …",
            "env cargo …",
            "/usr/bin/env …",
            "env -i …",
            "env A=1",
        ] {
            let refused = parsed(text);
            assert!(
                matches!(refused, Err(RuleError::Parse { .. })),
                "{text}: {refused:?}"
            );
        }
        parsed("env").expect("`env` alone shows the environment");
    }

    #[test]
    fn suggested_rules_cover_the_command_and_no_more_than_its_subcommand() {
        let cases = [
            (
                "pixelbots browser chrome click @e3",
                Some("pixelbots browser chrome click …"),
            ),
            ("cargo test", Some("cargo test")),
            (
                "npx playwright test web/tests/orders.spec.ts",
                Some("npx playwright test …"),
            ),
            ("cargo test --test orders", Some("cargo test …")),
            ("rm -rf target", Some("rm -rf target")),
            ("cat src/lib.rs", Some("cat src/lib.rs")),
            ("git push origin main --force", Some("git push origin …")),
            ("./gradlew build", Some("./gradlew build")),
            ("'my tool' run", Some("'my tool' run")),
            ("ls", Some("ls")),
            (
                "forge browser goto https://a.test/",
                Some("forge browser goto …"),
            ),
            (
                "forge browser chrome goto https://a.test/",
                Some("forge browser chrome goto …"),
            ),
            (
                "forge browser chrome snapshot",
                Some("forge browser chrome snapshot"),
            ),
            (
                "forge browser chrome click @e3",
                Some("forge browser chrome click …"),
            ),
            (
                "forge browser chrome fill @e1 hello there",
                Some("forge browser chrome fill …"),
            ),
            (
                "forge browser chrome press Enter",
                Some("forge browser chrome press …"),
            ),
        ];
        for (line, want) in cases {
            let args = argv(line);
            let got = suggest_rule(&args);
            assert_eq!(got.as_deref(), want, "{line}");
            let rule =
                CommandRule::parse(&got.unwrap(), Mode::Always, RuleSource::RunGrant).unwrap();
            assert!(rule.matches(&args), "{line}");
        }
        // A rule never reaches a different program.
        let rule = CommandRule::parse(
            &suggest_rule(&argv("cargo test")).unwrap(),
            Mode::Always,
            RuleSource::RunGrant,
        )
        .unwrap();
        assert!(!rule.matches(&argv("cargo test --release")));
        assert!(!rule.matches(&argv("cargo build")));
        // Without a subcommand, only the exact command is kept.
        let rule = CommandRule::parse(
            &suggest_rule(&argv("rm -rf target")).unwrap(),
            Mode::Always,
            RuleSource::RunGrant,
        )
        .unwrap();
        assert!(!rule.matches(&argv("rm -rf other")));
        assert!(!rule.matches(&argv("rm -rf target /")));
        assert_eq!(suggest_rule(&[]), None);
        for literal in [
            "echo …",
            "echo a…b",
            "cat 'x …'",
            "rm -rf ...",
            "rm -rf '...'",
            "npm run ... x",
        ] {
            assert_eq!(
                suggest_rule(&argv(literal)),
                None,
                "`{literal}` would become a wildcard"
            );
        }
        assert_eq!(
            suggest_rule(&["…".to_string()]),
            None,
            "an ellipsis can't be a program"
        );
    }

    #[test]
    fn grants_are_stored_as_tagged_json_and_checked() {
        let g = Grant::Command {
            rule: "cargo test …".into(),
            mode: Mode::Always,
        };
        let json = serde_json::to_string(&g).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"command","rule":"cargo test …","mode":"always"}"#
        );
        assert_eq!(serde_json::from_str::<Grant>(&json).unwrap(), g);
        let f: Grant =
            serde_json::from_str(r#"{"kind":"files","op":"write","mode":"always"}"#).unwrap();
        assert_eq!(f.to_rules(RuleSource::RunGrant).unwrap().files.len(), 1);
        serde_json::from_str::<Grant>(r#"{"kind":"files","op":"write","mode":"always","x":1}"#)
            .unwrap_err();
        serde_json::from_str::<Grant>(r#"{"kind":"network","mode":"always"}"#).unwrap_err();
        let board = Grant::Board {
            action: BoardAction::CreateCard,
            mode: Mode::Always,
        };
        let json = serde_json::to_string(&board).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"board","action":"create_card","mode":"always"}"#
        );
        let rules = serde_json::from_str::<Grant>(&json)
            .unwrap()
            .to_rules(RuleSource::RunGrant)
            .unwrap();
        assert_eq!(
            rules.board,
            [BoardRule {
                action: BoardAction::CreateCard,
                mode: Mode::Always,
                source: RuleSource::RunGrant
            }]
        );
        for bad in [
            r#"{"kind":"board","action":"move","mode":"always"}"#,
            r#"{"kind":"board","action":"assign","mode":"always"}"#,
            r#"{"kind":"board","mode":"always"}"#,
            r#"{"kind":"board","action":"comment","mode":"always","card":3}"#,
            r#"{"kind":"board","action":"comment","mode":"sometimes"}"#,
        ] {
            serde_json::from_str::<Grant>(bad).expect_err(bad);
        }
        let bad = Grant::Command {
            rule: "a && b".into(),
            mode: Mode::Always,
        };
        bad.to_rules(RuleSource::PersonalGrant).unwrap_err();
        assert_eq!(
            RuleSet::from_grants([&g], RuleSource::PersonalGrant)
                .unwrap()
                .commands
                .len(),
            1
        );
        RuleSet::from_grants([&g, &bad], RuleSource::PersonalGrant)
            .expect_err("a bad grant fails the whole set, never drops out");
    }
}
