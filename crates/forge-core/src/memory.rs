//! Memories (spec §5.3): a bot's private notes.
//!
//! A bot saves them during its runs with `save_memory`; you view, edit
//! and delete them. Local to this Mac and private to the bot; never in the
//! factory repo. Each bot keeps at most [`MAX_PER_BOT`]; the least used
//! are offered for pruning.

use crate::config::hides;

/// The most memories a bot keeps.
pub const MAX_PER_BOT: usize = 500;
/// The longest a memory is, in characters: a note, not a document.
pub const MAX_BODY: usize = 2000;
/// The most tags a memory has.
pub const MAX_TAGS: usize = 8;
/// The longest a tag is, in characters.
pub const MAX_TAG: usize = 32;

/// A memory's text and tags as they're stored, or why they can't be.
///
/// Refused: an empty or too long text, a character you wouldn't see (a
/// control character but a tab or a line end, or one that hides or
/// reorders text), too many tags, or a tag that isn't a word of lowercase
/// letters, digits and dashes. The text is trimmed; tags are lowercased,
/// each kept once.
pub fn checked(body: &str, tags: &[String]) -> Result<(String, Vec<String>), String> {
    let body = body.trim();
    if body.is_empty() {
        return Err("the memory is empty".into());
    }
    if body.chars().count() > MAX_BODY {
        return Err(format!(
            "a memory is at most {MAX_BODY} characters; keep the gist"
        ));
    }
    let unseen = |c: char| c.is_control() && !matches!(c, '\n' | '\t') || hides(c);
    if let Some(c) = body.chars().find(|c| unseen(*c)) {
        return Err(format!(
            "the memory holds a character you wouldn't see (U+{:04X})",
            u32::from(c)
        ));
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
            return Err(format!(
                "`{tag}` isn't a tag: lowercase letters, digits and dashes, at most \
                 {MAX_TAG} of them"
            ));
        }
        if !kept.contains(&tag) {
            kept.push(tag);
        }
    }
    if kept.len() > MAX_TAGS {
        return Err(format!("a memory has at most {MAX_TAGS} tags"));
    }
    Ok((body.to_string(), kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn a_memory_is_trimmed_and_its_tags_kept_once_in_lowercase() {
        assert_eq!(
            checked("  Seed the db first.\n", &tags(&["DB", "tests", "db"])),
            Ok(("Seed the db first.".to_string(), tags(&["db", "tests"])))
        );
        assert_eq!(
            checked("Line one.\n\tLine two.", &[]),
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
            let refused = checked(body, &t).unwrap_err();
            assert!(refused.contains(why), "{why}: {refused}");
        }
        checked(&"x".repeat(MAX_BODY), &[]).expect("as long as it may be");
    }
}
