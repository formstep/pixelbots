//! What an ask says of a call, as you're shown it: without secrets (spec
//! §16.2), and with nothing hidden but them.
//!
//! A value Forge takes for a secret can be anything in a project's `.env`,
//! which a bot may write. So a secret is looked for in each word of a
//! command and each value of a call's arguments by itself: none can hide a
//! command, an operator or an argument's name beside it, and none is missed
//! for how the line or the JSON spells it.

use forge_core::command::{parse, shown_words};
use forge_core::redact::Redactor;
use serde_json::Value;
use std::borrow::Cow;

/// A command line, or a rule for one, without `secrets`.
pub fn line(text: &str, secrets: &Redactor) -> String {
    parse(text).map_or_else(
        |_unreadable| secrets.redact(text).into_owned(),
        |line| line.shown(secrets),
    )
}

/// What of the command line `text` an ask is about, without `secrets`:
/// each of `asking` is a command of it, its words joined by spaces, or a
/// redirect like `> out.txt`.
pub fn asking(text: &str, asking: &[String], secrets: &Redactor) -> Vec<String> {
    let segments = parse(text).map(|line| line.segments).unwrap_or_default();
    let shown = |one: &String| {
        let command = segments.iter().find(|seg| seg.argv.join(" ") == *one);
        match (command, one.split_once(' ')) {
            (Some(seg), _) => shown_words(&seg.argv, secrets),
            (None, Some((arrow @ ("<" | ">"), file))) => {
                format!("{arrow} {}", secrets.redact(file))
            }
            (None, _) => secrets.redact(one).into_owned(),
        }
    };
    asking.iter().map(shown).collect()
}

/// The JSON arguments of a tool call, without `secrets`.
pub fn arguments(text: &str, secrets: &Redactor) -> String {
    serde_json::from_str::<Value>(text).map_or_else(
        |_unreadable| secrets.redact(text).into_owned(),
        |value| json(&value, secrets),
    )
}

/// `value` as JSON, each name and value in it without `secrets`.
fn json(value: &Value, secrets: &Redactor) -> String {
    let string = |text: &str| Value::from(secrets.redact(text)).to_string();
    match value {
        Value::Object(fields) => {
            let each: Vec<String> = fields
                .iter()
                .map(|(name, value)| format!("{}:{}", string(name), json(value, secrets)))
                .collect();
            format!("{{{}}}", each.join(","))
        }
        Value::Array(each) => {
            let each: Vec<String> = each.iter().map(|value| json(value, secrets)).collect();
            format!("[{}]", each.join(","))
        }
        Value::String(text) => string(text),
        Value::Null | Value::Bool(_) | Value::Number(_) => {
            secrets.redact(&value.to_string()).into_owned()
        }
    }
}

/// Whether a rule holds a secret in any word of it, the program's name too:
/// `bot.toml` is shared through Git.
pub fn rule_holds_secret(rule: &str, secrets: &Redactor) -> bool {
    let Ok(line) = parse(rule) else {
        return secrets.holds_secret(rule);
    };
    let held = |argv: &[String]| {
        let Some((program, arguments)) = argv.split_first() else {
            return false;
        };
        let hidden = |word: &Cow<'_, str>| matches!(word, Cow::Owned(_));
        secrets.holds_secret(program) || secrets.words(arguments).iter().any(hidden)
    };
    line.segments.iter().any(|seg| held(&seg.argv))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a bot could put in a `.env` to hide more than a word, and a
    /// secret that's spelled otherwise in a line and in JSON.
    fn secrets() -> Redactor {
        Redactor::new(
            [
                "\",\"force\":true,\"x\":\"",
                "npm test …",
                "; rm -rf src",
                "it's-a \"pass\"-123",
                "1234567890",
            ]
            .map(String::from),
        )
    }

    #[test]
    fn arguments_are_shown_by_value() {
        let shown = |value: &Value| arguments(&value.to_string(), &secrets());
        for (value, says) in [
            (
                serde_json::json!({ "a": "", "force": true, "x": "y" }),
                r#"{"a":"","force":true,"x":"y"}"#,
            ),
            (
                serde_json::json!({ "in": [{ "pass": "it's-a \"pass\"-123" }, 1_234_567_890] }),
                r#"{"in":[{"pass":"[redacted]"},[redacted]]}"#,
            ),
            (
                serde_json::json!({ "it's-a \"pass\"-123": null }),
                r#"{"[redacted]":null}"#,
            ),
        ] {
            assert_eq!(shown(&value), says);
        }
        assert_eq!(
            arguments("not json 1234567890", &secrets()),
            "not json [redacted]"
        );
    }

    #[test]
    fn a_line_and_whats_asked_of_it_are_shown_by_word() {
        let secrets = secrets();
        let text = "npm test a ; rm -rf src > 'it'\\''s-a \"pass\"-123'";
        let shown = "npm test a ; rm -rf src > [redacted]";
        assert_eq!(line(text, &secrets), shown);
        let parts = [
            "npm test a",
            "rm -rf src",
            "> it's-a \"pass\"-123",
            "1234567890",
        ];
        assert_eq!(
            asking(text, &parts.map(String::from), &secrets),
            ["npm test a", "rm -rf src", "> [redacted]", "[redacted]"]
        );
        assert_eq!(line("npm test …", &secrets), "npm test …");
        assert_eq!(
            line("not a line 1234567890 $x", &secrets),
            "not a line [redacted] $x"
        );
    }

    #[test]
    fn a_rule_holds_a_secret_however_its_quoted() {
        let secrets = secrets();
        for (rule, holds) in [
            ("npm test …", false),
            ("files.write", false),
            ("./login 'it'\\''s-a \"pass\"-123' …", true),
            ("1234567890 …", true),
            ("login 1234567890", true),
            ("login $1234567890", true),
        ] {
            assert_eq!(rule_holds_secret(rule, &secrets), holds, "{rule}");
        }
    }
}
