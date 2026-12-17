//! Permission asks (spec §8.4): what a run asks you, and what your answer
//! allows. The ask is stored as an approval keyed by the tool call, so it is
//! asked once; the answer is stored with it, and the run reads it when it
//! goes on.

mod notices;

pub use notices::{answered, asked, asking};

use crate::tools::command::Given;
use forge_core::approval::Keep;
use forge_core::command::CommandLine;
use forge_core::permissions::{
    Action, CommandRule, Mode, RuleError, RuleSet, RuleSource, Verdict, suggest_rule,
};
use forge_core::redact::Redactor;
use forge_core::secret::{SecretGrants, SecretName};

/// What an ask is about, to say what an `always` answer would keep.
#[derive(Debug, Clone, Copy)]
pub enum Asking<'a> {
    /// A command line, and the commands in it not allowed yet.
    Command {
        line: &'a CommandLine,
        asking: &'a [String],
        gives: Gives<'a>,
    },
    /// A file or board action.
    Action(Action),
    /// A tool of an MCP server.
    Tool { server: &'a str, tool: &'a str },
}

/// The secrets the bot's commands are given, and the ones an ask names:
/// your answer gives only those, so it keeps no rule that would give
/// another to a later command without asking (spec §16.2).
#[derive(Debug, Clone, Copy)]
pub struct Gives<'a> {
    pub grants: &'a SecretGrants,
    pub named: &'a [String],
}

impl Gives<'_> {
    /// A secret that `rule` would give to a command it covers, and that
    /// the ask didn't name for the command of `line` the rule is kept for,
    /// if there's one. The ask names a whole line's secrets, so what one
    /// command is given says nothing of the next.
    pub fn unnamed_under(
        &self,
        line: &CommandLine,
        rule: &str,
    ) -> Result<Option<SecretName>, RuleError> {
        let rule = CommandRule::parse(rule, Mode::Always, RuleSource::RunGrant)?;
        let covered = line.segments.iter().filter(|seg| rule.matches(&seg.argv));
        let told: Vec<SecretName> = covered
            .flat_map(|seg| self.grants.for_command(&seg.argv))
            .filter(|name| self.named.iter().any(|n| n == name.as_str()))
            .collect();
        let mut given = self.grants.under(&rule);
        Ok(given.find(|name| !told.contains(name)).cloned())
    }

    /// Why `rules` can't be kept for `line`, if they would give a secret
    /// the ask didn't name.
    fn refuses(&self, line: &CommandLine, rules: &[String]) -> Option<String> {
        if let Some(name) = Given::new(self.grants, line).unnamed(self.named) {
            return Some(format!(
                "the command would now be given the secret `{name}`, which the card didn't name"
            ));
        }
        rules
            .iter()
            .find_map(|rule| match self.unnamed_under(line, rule) {
                Ok(None) => None,
                Ok(Some(name)) => Some(format!(
                    "`{rule}` would also let commands run with the secret `{name}`, which this one \
                 isn't given"
                )),
                Err(e) => Some(e.to_string()),
            })
    }
}

/// Why a tainted run's ask can't be answered with a rule (spec §16.1).
pub const TAINTED: &str = "this run has read untrusted content, so it can't widen its permissions";

/// What an `always` answer to an ask would keep: one rule per command
/// asked about, or the file or board action. Only once or deny can be
/// answered when a factory policy asks each time (no grant could lift it),
/// a command can't be said as a rule, nothing in it needs a rule, or the
/// rule would give a secret the ask doesn't name; the reason says which,
/// without secrets.
pub fn keepable(what: Asking<'_>, rules: &RuleSet, secrets: &Redactor) -> Keep {
    let (line, asking, gives) = match what {
        Asking::Action(action) if rules.capped(action) => {
            return Keep::OnlyOnce(format!("a factory policy asks each time for {action}"));
        }
        Asking::Action(action) => return Keep::Rules(vec![action.to_string()]),
        Asking::Tool { server, tool } if rules.capped_tool(server, tool) => {
            return Keep::OnlyOnce(format!(
                "a factory policy asks each time for {server}.{tool}"
            ));
        }
        Asking::Tool { server, tool } => return Keep::Rules(vec![format!("{server}.{tool}")]),
        Asking::Command {
            line,
            asking,
            gives,
        } => (line, asking, gives),
    };
    // A redirect is a file action: the file rules decide it each time.
    let file_asks = rules.decide_redirects(line);
    if let Some(r) = file_asks.iter().find(|r| r.verdict == Verdict::Ask) {
        let shown = secrets.redact(&r.shown()).into_owned();
        return Keep::OnlyOnce(format!(
            "`{shown}` {}s a file, which this bot's file rules ask about each time",
            r.op
        ));
    }
    let mut kept = Vec::new();
    for seg in &line.segments {
        let words = seg.argv.join(" ");
        if !asking.contains(&words) {
            continue;
        }
        // What is said is kept and shown: never with a secret in it.
        let shown = secrets.redact(&words);
        if rules.capped_command(&seg.argv) {
            return Keep::OnlyOnce(format!("a factory policy asks each time for `{shown}`"));
        }
        if let Some(option) = unknown_git_option(&seg.argv) {
            let option = secrets.redact(&option);
            return Keep::OnlyOnce(format!(
                "`{shown}` has an option Forge doesn't know (`{option}`); it can't be kept as a rule"
            ));
        }
        match suggest_rule(&seg.argv) {
            Some(rule) if secrets.holds_secret(&rule) => {
                return Keep::OnlyOnce(format!(
                    "`{shown}` holds what looks like a secret; it can't be kept as a rule"
                ));
            }
            Some(rule) if !kept.contains(&rule) => kept.push(rule),
            Some(_) => {}
            None => return Keep::OnlyOnce(format!("`{shown}` can't be kept as a rule")),
        }
    }
    match gives.refuses(line, &kept) {
        Some(why) => Keep::OnlyOnce(why),
        None => Keep::rules(kept),
    }
}

/// The option of a git command Forge can't tell the meaning of, if any: a
/// rule kept for the command would allow whatever it does.
fn unknown_git_option(argv: &[String]) -> Option<String> {
    if !forge_core::git::is_git(argv) {
        return None;
    }
    forge_core::git::classify(argv).ok()?.unknown
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::approval::Resolution;
    use forge_core::board::BoardAction;
    use forge_core::run::FileOp;
    use std::sync::LazyLock;

    /// A bot none of whose commands are given a secret.
    fn nothing() -> Gives<'static> {
        static NO_GRANTS: LazyLock<SecretGrants> = LazyLock::new(SecretGrants::default);
        Gives {
            grants: &NO_GRANTS,
            named: &[],
        }
    }

    #[test]
    fn only_the_commands_asked_about_are_kept_and_a_policy_cap_keeps_none() {
        use forge_core::permissions::{CommandRule, Mode, RuleSource};
        let line = forge_core::command::parse("cargo build && npx playwright test a.spec.ts ; ls")
            .unwrap();
        let asking = vec![
            "cargo build".to_string(),
            "npx playwright test a.spec.ts".to_string(),
        ];
        let none = RuleSet::default();
        let secrets = Redactor::default();
        let command = |asking| Asking::Command {
            line: &line,
            asking,
            gives: nothing(),
        };
        assert_eq!(
            keepable(command(&asking), &none, &secrets),
            Keep::Rules(vec!["cargo build".into(), "npx playwright test …".into()])
        );
        assert_eq!(
            keepable(command(&[]), &none, &secrets),
            Keep::OnlyOnce("nothing in it needs a rule now".into())
        );
        let capped = RuleSet {
            commands: vec![
                CommandRule::parse("npx …", Mode::Ask, RuleSource::FactoryPolicy).unwrap(),
            ],
            ..RuleSet::default()
        };
        assert_eq!(
            keepable(command(&asking), &capped, &secrets),
            Keep::OnlyOnce(
                "a factory policy asks each time for `npx playwright test a.spec.ts`".into()
            )
        );
        assert_eq!(
            keepable(
                Asking::Action(Action::File(FileOp::Delete)),
                &none,
                &secrets
            ),
            Keep::Rules(vec!["files.delete".into()])
        );
    }

    #[test]
    fn a_board_action_keeps_its_rule_unless_a_policy_asks_each_time() {
        use forge_core::permissions::{BoardRule, Mode, RuleSource};
        let secrets = Redactor::default();
        let capped = RuleSet {
            board: vec![BoardRule {
                action: BoardAction::Comment,
                mode: Mode::Ask,
                source: RuleSource::FactoryPolicy,
            }],
            ..RuleSet::default()
        };
        assert_eq!(
            keepable(
                Asking::Action(Action::Board(BoardAction::Comment)),
                &capped,
                &secrets
            ),
            Keep::OnlyOnce("a factory policy asks each time for board.comment".into())
        );
        assert_eq!(
            keepable(
                Asking::Action(Action::Board(BoardAction::CreateCard)),
                &capped,
                &secrets
            ),
            Keep::Rules(vec!["board.create_card".into()]),
            "the cap is on the other action"
        );
    }

    #[test]
    fn a_git_option_forge_doesnt_know_is_never_kept() {
        let line = forge_core::command::parse("git commit --frobnicate").unwrap();
        let asking = vec![line.segments[0].argv.join(" ")];
        let command = Asking::Command {
            line: &line,
            asking: &asking,
            gives: nothing(),
        };
        assert_eq!(
            keepable(command, &RuleSet::default(), &Redactor::default()),
            Keep::OnlyOnce(
                "`git commit --frobnicate` has an option Forge doesn't know (`--frobnicate`); \
                 it can't be kept as a rule"
                    .into()
            )
        );
    }

    #[test]
    fn a_rule_with_a_secret_in_it_is_never_kept() {
        let line = forge_core::command::parse("curl -H ghp_abcdefghijklmnopqrstuvwxyz0123456789 x")
            .unwrap();
        let asking = vec![line.segments[0].argv.join(" ")];
        let command = Asking::Command {
            line: &line,
            asking: &asking,
            gives: nothing(),
        };
        assert_eq!(
            keepable(command, &RuleSet::default(), &Redactor::default()),
            Keep::OnlyOnce(
                "`curl -H [redacted] x` holds what looks like a secret; it can't be kept as a \
                 rule"
                    .into()
            )
        );
        let known = Redactor::new(["hunter2hunter2".to_string()]);
        let line = forge_core::command::parse("login hunter2hunter2").unwrap();
        let asking = vec!["login hunter2hunter2".to_string()];
        let command = Asking::Command {
            line: &line,
            asking: &asking,
            gives: nothing(),
        };
        assert!(
            matches!(
                keepable(command, &RuleSet::default(), &known),
                Keep::OnlyOnce(_)
            ),
            "a known secret is never kept"
        );
    }

    /// `npm test --watch` is given nothing, but the rule kept for it would
    /// cover `npm test`, which is.
    #[test]
    fn a_rule_that_would_give_a_secret_the_ask_doesnt_name_is_never_kept() {
        use forge_core::secret::SecretGrantToml;
        let grants = SecretGrants::parse(&[SecretGrantToml {
            name: SecretName::new("STRIPE_TEST_KEY").unwrap(),
            commands: vec!["npm test".into(), "deploy prod".into()],
        }])
        .unwrap();
        let kept = |cmd: &str, named: &[&str]| {
            let line = forge_core::command::parse(cmd).unwrap();
            let asking: Vec<String> = line.segments.iter().map(|s| s.argv.join(" ")).collect();
            let named: Vec<String> = named.iter().map(ToString::to_string).collect();
            let command = Asking::Command {
                line: &line,
                asking: &asking,
                gives: Gives {
                    grants: &grants,
                    named: &named,
                },
            };
            keepable(command, &RuleSet::default(), &Redactor::default())
        };
        assert_eq!(
            kept("npm test --watch", &[]),
            Keep::OnlyOnce(
                "`npm test …` would also let commands run with the secret `STRIPE_TEST_KEY`, \
                 which this one isn't given"
                    .into()
            )
        );
        assert_eq!(
            kept("npm test", &[]),
            Keep::OnlyOnce(
                "the command would now be given the secret `STRIPE_TEST_KEY`, which the card \
                 didn't name"
                    .into()
            )
        );
        let gives = Gives {
            grants: &grants,
            named: &[],
        };
        let line = forge_core::command::parse("npm test").unwrap();
        let unnamed = gives.unnamed_under(&line, "npm test …").unwrap();
        assert_eq!(
            unnamed.as_ref().map(SecretName::as_str),
            Some("STRIPE_TEST_KEY"),
            "its own command is given it, and the ask named none"
        );
        let line = forge_core::command::parse("npm run build").unwrap();
        assert!(
            gives
                .refuses(&line, &["npm run build && env".into()])
                .is_some(),
            "a rule that doesn't read is refused, not taken to give nothing"
        );
        for (cmd, named, rule) in [
            ("npm test", &["STRIPE_TEST_KEY"][..], "npm test"),
            ("npm run build", &[], "npm run build"),
        ] {
            assert_eq!(kept(cmd, named), Keep::Rules(vec![rule.into()]), "{cmd}");
        }
        // Named for `npm test`, not for the command after it.
        assert_eq!(
            kept("npm test && deploy prod --dry-run", &["STRIPE_TEST_KEY"]),
            Keep::OnlyOnce(
                "`deploy prod …` would also let commands run with the secret `STRIPE_TEST_KEY`, \
                 which this one isn't given"
                    .into()
            )
        );
    }

    #[test]
    fn a_stored_answer_refuses_fields_it_doesnt_know() {
        serde_json::from_str::<Resolution>(r#"{"answer":"once"}"#).unwrap();
        serde_json::from_str::<Resolution>(r#"{"answer":"once","scope":"all"}"#).unwrap_err();
        serde_json::from_str::<Resolution>(r#"{"answer":"forever"}"#).unwrap_err();
    }
}
