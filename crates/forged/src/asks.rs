//! Permission asks (spec §8.4): what a run asks you, and what your answer
//! allows. The ask is stored as an approval keyed by the tool call, so it is
//! asked once; the answer is stored with it, and the run reads it when it
//! goes on.

use forge_core::approval::{AskTarget, GrantScope, Keep, PermissionAsk, Resolution};
use forge_core::command::CommandLine;
use forge_core::permissions::{RuleSet, Verdict, suggest_rule};
use forge_core::redact::Redactor;
use forge_core::run::FileOp;
use std::fmt::Write as _;

/// What an ask is about, to say what an `always` answer would keep.
#[derive(Debug, Clone, Copy)]
pub enum Asking<'a> {
    /// A command line, and the commands in it not allowed yet.
    Command {
        line: &'a CommandLine,
        asking: &'a [String],
    },
    File(FileOp),
}

/// What an `always` answer to an ask would keep: one rule per command
/// asked about, or the file action. Only once or deny can be answered when
/// a factory policy asks each time (no grant could lift it), a command
/// can't be said as a rule, or nothing in it needs a rule; the reason says
/// which, without secrets.
pub fn keepable(what: Asking<'_>, rules: &RuleSet, secrets: &Redactor) -> Keep {
    let (line, asking) = match what {
        Asking::File(op) if rules.capped_file(op) => {
            return Keep::OnlyOnce(format!("a factory policy asks each time for files.{op}"));
        }
        Asking::File(op) => return Keep::Rules(vec![format!("files.{op}")]),
        Asking::Command { line, asking } => (line, asking),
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
            Some(rule) if secrets.redact(&rule) != rule => {
                return Keep::OnlyOnce(format!(
                    "`{shown}` holds what looks like a secret; it can't be kept as a rule"
                ));
            }
            Some(rule) if !kept.contains(&rule) => kept.push(rule),
            Some(_) => {}
            None => return Keep::OnlyOnce(format!("`{shown}` can't be kept as a rule")),
        }
    }
    Keep::rules(kept)
}

/// The option of a git command Forge can't tell the meaning of, if any: a
/// rule kept for the command would allow whatever it does.
fn unknown_git_option(argv: &[String]) -> Option<String> {
    if !forge_core::git::is_git(argv) {
        return None;
    }
    forge_core::git::classify(argv).ok()?.unknown
}

/// What a run asks, in a line: ``developer asks to run `cargo test` ``.
pub fn asking(bot: &str, ask: &PermissionAsk) -> String {
    match &ask.target {
        AskTarget::Command { line, .. } => format!("{bot} asks to run `{line}`"),
        AskTarget::File { op, path } => format!("{bot} asks to {op} `{path}`"),
    }
}

/// The notice posted where the run asks: what it asks (its [`asking`]
/// line), the bot's reason and how to answer.
pub fn asked(what: &str, id: i64, ask: &PermissionAsk) -> String {
    let mut text = what.to_string();
    if let Some(reason) = ask.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        let _ = write!(text, " (reason: {})", reason.trim());
    }
    let _ = write!(
        text,
        ". It waits for your answer: in the TUI, or \
         `forge approval resolve {id} once|run|mac|team|deny`."
    );
    text
}

/// The notice posted when you answer.
pub fn answered(bot: &str, ask: &PermissionAsk, resolution: &Resolution) -> String {
    let what = match (&resolution.command, &ask.target) {
        (Some(edited), _) => format!("`{edited}` (as you edited it)"),
        (None, AskTarget::Command { line, .. }) => format!("`{line}`"),
        (None, AskTarget::File { op, path }) => format!("{op} `{path}`"),
    };
    let rules = resolution
        .rules
        .iter()
        .map(|r| format!("`{r}`"))
        .collect::<Vec<_>>()
        .join(", ");
    match resolution.answer {
        GrantScope::Once => format!("You allowed {what} once."),
        GrantScope::Run => format!("You allowed {rules} for the rest of this run."),
        GrantScope::Mac => format!("You allowed {rules} for {bot} on this Mac, from now on."),
        GrantScope::Team => format!(
            "You allowed {rules} for this run and proposed it for the team \
             (bots/{bot}/bot.toml); it applies to other runs once you accept the proposal."
        ),
        GrantScope::Deny => format!("You denied {what}; {bot} is told nothing ran."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask() -> PermissionAsk {
        PermissionAsk {
            tool: "run_command".into(),
            target: AskTarget::Command {
                line: "cargo test".into(),
                asking: vec!["cargo test".into()],
                cwd: "/p".into(),
            },
            reason: Some("check my fix".into()),
            keep: Keep::Rules(vec!["cargo test".into()]),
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
            keepable(Asking::File(FileOp::Delete), &none, &secrets),
            Keep::Rules(vec!["files.delete".into()])
        );
    }

    #[test]
    fn a_git_option_forge_doesnt_know_is_never_kept() {
        let line = forge_core::command::parse("git commit --frobnicate").unwrap();
        let asking = vec![line.segments[0].argv.join(" ")];
        let command = Asking::Command {
            line: &line,
            asking: &asking,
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
        };
        assert!(
            matches!(
                keepable(command, &RuleSet::default(), &known),
                Keep::OnlyOnce(_)
            ),
            "a known secret is never kept"
        );
    }

    #[test]
    fn notices_say_what_was_asked_and_answered() {
        let what = asking("developer", &ask());
        assert_eq!(what, "developer asks to run `cargo test`");
        assert_eq!(
            asked(&what, 3, &ask()),
            "developer asks to run `cargo test` (reason: check my fix). It waits for your \
             answer: in the TUI, or `forge approval resolve 3 once|run|mac|team|deny`."
        );
        let once = Resolution {
            answer: GrantScope::Once,
            command: Some("cargo test -p a".into()),
            rules: Vec::new(),
        };
        assert_eq!(
            answered("developer", &ask(), &once),
            "You allowed `cargo test -p a` (as you edited it) once."
        );
        let mac = Resolution {
            answer: GrantScope::Mac,
            command: None,
            rules: vec!["cargo test".into()],
        };
        assert_eq!(
            answered("developer", &ask(), &mac),
            "You allowed `cargo test` for developer on this Mac, from now on."
        );
    }

    #[test]
    fn a_stored_answer_refuses_fields_it_doesnt_know() {
        serde_json::from_str::<Resolution>(r#"{"answer":"once"}"#).unwrap();
        serde_json::from_str::<Resolution>(r#"{"answer":"once","scope":"all"}"#).unwrap_err();
        serde_json::from_str::<Resolution>(r#"{"answer":"forever"}"#).unwrap_err();
    }
}
