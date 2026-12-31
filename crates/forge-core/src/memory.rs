//! Memories (spec §5.3): a bot's private notes.
//!
//! A bot saves, replaces and drops them during its runs; you see them and
//! change none by hand. Local to this Mac and private to the bot; never in
//! the factory repo. Each bot keeps at most [`MAX_PER_BOT`]; the one with the
//! lowest [`score`] makes room for a new one.

pub mod score;

use crate::redact::Redactor;
use crate::text::{Lines, unseen};

/// The most memories a bot keeps.
pub const MAX_PER_BOT: usize = 500;
/// The longest a memory is, in characters: a note, not a document.
pub const MAX_BODY: usize = 2000;
/// The longest a bot's reason for a memory is, in characters: a line.
pub const MAX_WHY: usize = 300;
/// How long one that's replaced, dropped or deleted can still be read.
pub const GONE_KEPT_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// The most tags a memory has.
pub const MAX_TAGS: usize = 8;
/// The longest a tag is, in characters.
pub const MAX_TAG: usize = 32;

/// What a bot keeps for bots to read later, checked the same way: a
/// memory (spec §5.3), a note to another bot, or a question to one or to
/// you (§5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Memory,
    /// Why a bot saves or drops a memory.
    Why,
    Note,
    Question,
    /// A question to you.
    ToYou,
}

impl Kept {
    /// Where a secret in it would go.
    fn place(self) -> &'static str {
        match self {
            Self::Memory | Self::Why => "in memory",
            Self::Note | Self::Question => "to another bot",
            Self::ToYou => "in a question",
        }
    }

    /// The most characters it has.
    fn most(self) -> usize {
        match self {
            Self::Why => MAX_WHY,
            Self::Memory | Self::Note | Self::Question | Self::ToYou => MAX_BODY,
        }
    }
}

impl std::fmt::Display for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Memory => "memory",
            Self::Why => "reason",
            Self::Note => "note",
            Self::Question | Self::ToYou => "question",
        })
    }
}

/// Why a text can't be kept.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unkept {
    #[error("the {0} is empty")]
    Empty(Kept),
    #[error("a {0} is at most {most} characters; keep the gist", most = .0.most())]
    TooLong(Kept),
    #[error("the {0} holds a character you wouldn't see (U+{code:04X})", code = u32::from(*.1))]
    Unseen(Kept, char),
    #[error("`{0}` isn't a tag: lowercase letters, digits and dashes, at most {MAX_TAG} of them")]
    Tag(String),
    #[error("a memory has at most {MAX_TAGS} tags")]
    Tags,
    #[error("the {0} holds what looks like a secret, and secrets never go {place}", place = .0.place())]
    Secret(Kept),
}

/// A text and tags as they're kept, or why they can't be.
///
/// Refused: an empty or too long text, a character you wouldn't see (a
/// control character but a tab or a line end, or one that hides or
/// reorders text), what looks like a secret to `secrets`, too many tags,
/// or a tag that isn't a word of lowercase letters, digits and dashes.
/// The text is trimmed; tags are lowercased, each kept once.
pub fn checked(
    what: Kept,
    body: &str,
    tags: &[String],
    secrets: &Redactor,
) -> Result<(String, Vec<String>), Unkept> {
    let body = body.trim();
    if body.is_empty() {
        return Err(Unkept::Empty(what));
    }
    if body.chars().count() > what.most() {
        return Err(Unkept::TooLong(what));
    }
    if let Some(c) = unseen(body, Lines::Many) {
        return Err(Unkept::Unseen(what, c));
    }
    let mut kept: Vec<String> = Vec::new();
    for tag in tags {
        let tag = tag.trim().to_lowercase();
        let word = !tag.is_empty()
            && tag.chars().count() <= MAX_TAG
            && tag
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !word {
            return Err(Unkept::Tag(tag));
        }
        if !kept.contains(&tag) {
            kept.push(tag);
        }
    }
    if kept.len() > MAX_TAGS {
        return Err(Unkept::Tags);
    }
    if secrets.holds_secret(body) || kept.iter().any(|t| secrets.holds_secret(t)) {
        return Err(Unkept::Secret(what));
    }
    Ok((body.to_string(), kept))
}

/// A note's or a question's text as it's kept ([`checked`], no tags).
pub fn text(what: Kept, body: &str, secrets: &Redactor) -> Result<String, Unkept> {
    checked(what, body, &[], secrets).map(|(body, _)| body)
}

/// Why a bot saves or drops a memory, as it's kept: a [`text`] on one line.
pub fn why(why: &str, secrets: &Redactor) -> Result<String, Unkept> {
    let line = why.split_whitespace().collect::<Vec<_>>().join(" ");
    text(Kept::Why, &line, secrets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Redactor {
        Redactor::new(Vec::new())
    }

    fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn a_memory_is_trimmed_and_its_tags_kept_once_in_lowercase() {
        assert_eq!(
            checked(
                Kept::Memory,
                "  Seed the db first.\n",
                &tags(&["DB", "tests", "db"]),
                &none()
            ),
            Ok(("Seed the db first.".to_string(), tags(&["db", "tests"])))
        );
        assert_eq!(
            checked(Kept::Memory, "Line one.\n\tLine two.", &[], &none()),
            Ok(("Line one.\n\tLine two.".to_string(), Vec::new()))
        );
    }

    #[test]
    fn an_empty_long_or_hidden_memory_and_bad_tags_are_refused() {
        for (body, t, why) in [
            (" \n", tags(&[]), "the memory is empty"),
            (
                &*"x".repeat(MAX_BODY + 1),
                tags(&[]),
                "at most 2000 characters",
            ),
            ("a\u{202E}b", tags(&[]), "U+202E"),
            ("a\u{E0041}b", tags(&[]), "U+E0041"),
            ("a\u{1b}[2Jb", tags(&[]), "U+001B"),
            ("a\rb", tags(&[]), "U+000D"),
            ("ok", tags(&["has space"]), "`has space` isn't a tag"),
            ("ok", tags(&[""]), "`` isn't a tag"),
            ("ok", tags(&["ü"]), "`ü` isn't a tag"),
            ("ok", vec!["t".repeat(MAX_TAG + 1)], "isn't a tag"),
            (
                "ok",
                (0..=MAX_TAGS).map(|n| format!("t{n}")).collect(),
                "at most 8 tags",
            ),
        ] {
            let refused = checked(Kept::Memory, body, &t, &none())
                .unwrap_err()
                .to_string();
            assert!(refused.contains(why), "{why}: {refused}");
        }
        checked(Kept::Memory, &"x".repeat(MAX_BODY), &[], &none()).expect("as long as it may be");
    }

    #[test]
    fn a_reason_is_one_short_line_without_a_secret() {
        let secrets = Redactor::new(["tok-4f9a2c7e1b".to_string()]);
        assert_eq!(
            why(" you said so\n\tin the chat ", &secrets),
            Ok("you said so in the chat".to_string())
        );
        for (reason, refused) in [
            (" \n".to_string(), "the reason is empty"),
            (
                "x".repeat(MAX_WHY + 1),
                "a reason is at most 300 characters",
            ),
            ("a\u{202E}b".into(), "U+202E"),
            ("it was tok-4f9a2c7e1b".into(), "secrets never go in memory"),
        ] {
            let said = why(&reason, &secrets).unwrap_err().to_string();
            assert!(said.contains(refused), "{refused}: {said}");
        }
    }

    #[test]
    fn a_secret_is_never_kept_in_a_memory_a_note_or_a_question() {
        let secrets = Redactor::new(["tok-4f9a2c7e1b".to_string()]);
        let told = |what, body: &str, t: &[String]| {
            checked(what, body, t, &secrets).unwrap_err().to_string()
        };
        assert_eq!(
            told(Kept::Memory, "The token is tok-4f9a2c7e1b.", &[]),
            "the memory holds what looks like a secret, and secrets never go in memory"
        );
        assert_eq!(
            told(Kept::Memory, "ok", &tags(&["tok-4f9a2c7e1b"])),
            "the memory holds what looks like a secret, and secrets never go in memory",
            "in a tag too"
        );
        assert_eq!(
            text(
                Kept::Note,
                "use ghp_0123456789abcdefghijABCDEFGHIJ012345",
                &none()
            )
            .unwrap_err()
            .to_string(),
            "the note holds what looks like a secret, and secrets never go to another bot",
            "a key's shape, whatever the values known"
        );
        assert_eq!(
            text(Kept::Question, " \n", &secrets).unwrap_err(),
            Unkept::Empty(Kept::Question)
        );
    }
}
