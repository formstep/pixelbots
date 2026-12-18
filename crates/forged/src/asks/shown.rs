//! What an ask says of a call, as you're shown it: without secrets (spec
//! §16.2), and with nothing hidden but them.
//!
//! A value Forge takes for a secret can be anything in a project's `.env`,
//! which a bot may write. So a secret is looked for in each word of a
//! command and each value of a call's arguments by itself: none can hide a
//! command, an operator or an argument beside it, and none is missed for
//! how the line or the JSON spells it.
//!
//! No such value hides what a call acts on: the program is always shown,
//! and a file, a folder, a server, its tool and the names of its arguments
//! are cleared only of what no bot can choose (see [`Redactor::name`]).

use crate::redaction;
use forge_core::command::{CommandLine, parse, shown_words};
use forge_core::permissions::is_ellipsis;
use forge_core::redact::{MARK, Redactor};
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
    let mut segments = parse(text).map(|line| line.segments).unwrap_or_default();
    let shown = |one: &String| {
        let command = segments.iter().position(|seg| seg.words.join(" ") == *one);
        match (command, one.split_once(' ')) {
            // Each once: two commands' words may read the same joined.
            (Some(at), _) => shown_words(&segments.remove(at).words, secrets),
            (None, Some((arrow @ ("<" | ">"), file))) => {
                format!("{arrow} {}", secrets.name(file))
            }
            (None, _) => secrets.redact(one).into_owned(),
        }
    };
    asking.iter().map(shown).collect()
}

/// The JSON arguments of a tool call, without `secrets`, as JSON again:
/// an ask's are cleared as it's stored and each time it's shown. A text
/// that isn't JSON is hidden whole, as no part of it can be told apart.
pub fn arguments(text: &str, secrets: &Redactor) -> String {
    serde_json::from_str::<Value>(text).map_or_else(
        |_unreadable| MARK.into(),
        |value| redaction::json(value, secrets).to_string(),
    )
}

/// What isn't Forge's to say, as code in a sentence of Forge's; a backquote
/// in it, which would end the code, is marked.
pub fn code(clear: &str) -> String {
    format!("`{}`", clear.replace('`', "⟨U+0060⟩"))
}

/// Whether a rule holds a secret in any word of it, the program's name too:
/// `bot.toml` is shared through Git.
pub fn rule_holds_secret(rule: &str, secrets: &Redactor) -> bool {
    let Ok(line) = parse(rule) else {
        return secrets.holds_secret(rule);
    };
    line.segments.iter().any(|seg| {
        // The last word may stand for any more of them: it's none itself.
        let open = seg.words.last().is_some_and(|word| is_ellipsis(word));
        let words = &seg.words[..seg.words.len() - usize::from(open)];
        hidden_in(words, secrets).next().is_some()
    })
}

/// Whether `rule`, kept for the command `argv`, would tell a secret: one in
/// it, or the first words of one that goes on in the command.
pub fn rule_tells_secret(rule: &str, argv: &[String], secrets: &Redactor) -> bool {
    let hidden: Vec<&String> = hidden_in(argv, secrets).collect();
    let tells = |line: CommandLine| {
        let mut words = line.segments.iter().flat_map(|seg| &seg.words);
        words.any(|word| hidden.contains(&word))
    };
    parse(rule).map_or_else(|_unreadable| secrets.holds_secret(rule), tells)
}

/// The words of `argv` that are a secret or a part of one, the program's
/// name too.
fn hidden_in<'w>(argv: &'w [String], secrets: &Redactor) -> impl Iterator<Item = &'w String> {
    let clear = secrets.words(argv);
    let hidden = argv.iter().zip(clear);
    hidden.filter_map(|(word, clear)| matches!(clear, Cow::Owned(_)).then_some(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a bot could put in a `.env` to hide more than a word, and a
    /// secret that's spelled otherwise in a line and in JSON.
    fn secrets() -> Redactor {
        Redactor::default().and_found(
            [
                "\",\"force\":true,\"x\":\"",
                "npm test …",
                "; rm -rf src",
                "it's-a \"pass\"-123",
                "correct horse battery",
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
                r#"{"in":[{"pass":"[redacted]"},"[redacted]"]}"#,
            ),
            // What a call names isn't hidden.
            (
                serde_json::json!({ "npm test …": true }),
                r#"{"npm test …":true}"#,
            ),
        ] {
            let once = shown(&value);
            assert_eq!(once, says);
            assert_eq!(arguments(&once, &secrets()), says, "shown again");
        }
        assert_eq!(arguments("not json 1234567890", &secrets()), "[redacted]");
    }

    #[test]
    fn a_line_and_whats_asked_of_it_are_shown_by_word() {
        let secrets = secrets();
        let text = "npm test a ; rm -rf src 'it'\\''s-a \"pass\"-123' > 1234567890";
        let shown = "npm test a ; rm -rf src [redacted] > 1234567890";
        assert_eq!(line(text, &secrets), shown);
        let parts = [
            "npm test a",
            "rm -rf src it's-a \"pass\"-123",
            "> 1234567890",
            "1234567890",
        ];
        assert_eq!(
            asking(text, &parts.map(String::from), &secrets),
            [
                "npm test a",
                "rm -rf src [redacted]",
                "> 1234567890",
                "[redacted]"
            ]
        );
        let alike = ["touch a b", "touch a b"].map(String::from);
        assert_eq!(
            asking("touch 'a b' ; touch a b", &alike, &secrets),
            ["touch 'a b'", "touch a b"]
        );
        // A redirect's file is a name: of it only what's kept is hidden.
        let kept = Redactor::new(["1234567890".to_string()]);
        let to = ["> logs/1234567890".to_string()];
        assert_eq!(
            asking("make > logs/1234567890", &to, &kept),
            ["> logs/[redacted]"]
        );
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
            ("PASS=correct horse battery …", true),
            ("./login 'it'\\''s-a \"pass\"-123' …", true),
            ("1234567890 …", true),
            ("login 1234567890", true),
            ("login $1234567890", true),
            ("correct horse battery", true),
            ("correct horse …", false),
        ] {
            assert_eq!(rule_holds_secret(rule, &secrets), holds, "{rule}");
        }
        // A part of a secret is one where the command has the rest.
        let tells = |rule: &str, command: &str| {
            let argv = parse(command).expect("a command").segments.remove(0).words;
            rule_tells_secret(rule, &argv, &secrets)
        };
        assert!(tells(
            "./login correct horse …",
            "./login correct horse battery"
        ));
        assert!(tells("correct horse battery", "correct horse battery"));
        assert!(!tells(
            "./login correct horse …",
            "./login correct horse shoe"
        ));
        assert!(!tells("./login …", "./login correct horse battery"));
    }
}
