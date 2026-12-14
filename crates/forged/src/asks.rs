//! Permission asks (spec §8.4): what a run asks you, and what your answer
//! allows. The ask is stored as an approval keyed by the tool call, so it is
//! asked once; the answer is stored with it, and the run reads it when it
//! goes on.

use forge_core::command::CommandLine;
use forge_core::permissions::suggest_rule;
use forge_proto::{GrantScope, PermissionAsk};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Your answer, as stored with the approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolution {
    pub answer: GrantScope,
    /// The command as you edited it, if you did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The rules the answer granted (run, Mac or team).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

/// The rules an `always` answer would add: one per command asked about.
/// Empty if any of them can't be said as a rule, so only `once` is offered.
pub fn suggested_rules(line: &CommandLine, asking: &[String]) -> Vec<String> {
    let mut rules = Vec::new();
    for seg in &line.segments {
        if !asking.contains(&seg.argv.join(" ")) {
            continue;
        }
        match suggest_rule(&seg.argv) {
            Some(rule) if !rules.contains(&rule) => rules.push(rule),
            Some(_) => {}
            None => return Vec::new(),
        }
    }
    rules
}

/// The notice posted where the run asks.
pub fn asked(bot: &str, id: i64, ask: &PermissionAsk) -> String {
    let mut text = match (&ask.command, &ask.file_op, &ask.path) {
        (Some(line), _, _) => format!("{bot} asks to run `{line}`"),
        (None, Some(op), Some(path)) => format!("{bot} asks to {op} `{path}`"),
        _ => format!("{bot} asks to use {}", ask.tool),
    };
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
    let what = match (&resolution.command, &ask.command, &ask.path) {
        (Some(edited), _, _) => format!("`{edited}` (as you edited it)"),
        (None, Some(line), _) => format!("`{line}`"),
        (None, None, Some(path)) => {
            format!("{} `{path}`", ask.file_op.as_deref().unwrap_or("changing"))
        }
        _ => ask.tool.clone(),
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
            command: Some("cargo test".into()),
            asking: vec!["cargo test".into()],
            file_op: None,
            path: None,
            cwd: "/p".into(),
            reason: Some("check my fix".into()),
            rules: vec!["cargo test".into()],
        }
    }

    #[test]
    fn grants_are_suggested_for_the_commands_asked_about_only() {
        let line = forge_core::command::parse("cargo build && npx playwright test a.spec.ts ; ls")
            .unwrap();
        let asking = vec![
            "cargo build".to_string(),
            "npx playwright test a.spec.ts".to_string(),
        ];
        assert_eq!(
            suggested_rules(&line, &asking),
            ["cargo build", "npx playwright test …"]
        );
        assert!(suggested_rules(&line, &[]).is_empty());
    }

    #[test]
    fn notices_say_what_was_asked_and_answered() {
        assert_eq!(
            asked("developer", 3, &ask()),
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
