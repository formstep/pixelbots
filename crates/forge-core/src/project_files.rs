//! Project files (spec §10.2, ADR 55): texts a project's bots keep for it.
//!
//! A project file has a name, never a path, so nothing in one can lead out
//! of the project. Bots write them without asking, so what a name and a
//! text may be is decided here, and how much a project keeps.

use crate::redact::Redactor;
use crate::text::{Lines, unseen};

/// The longest a name is, in characters, its ending included.
pub const MAX_NAME: usize = 40;
/// What a name ends in.
pub const ENDINGS: [&str; 5] = [".md", ".txt", ".csv", ".json", ".html"];
/// The most bytes one version of a file has.
pub const MAX_BYTES: usize = 256 * 1024;
/// The most files a project has, those removed not counted.
pub const MAX_FILES: usize = 200;
/// The most bytes a project's files have together, every version counted.
pub const MAX_PROJECT_BYTES: i64 = 20 * 1024 * 1024;
/// How many versions a file keeps.
pub const MAX_VERSIONS: u32 = 20;
/// How many of a file's newest versions stay when its project is full.
pub const SAFE_VERSIONS: u32 = 5;
/// The most bytes of a text that are read at a time.
pub const PART_BYTES: usize = 32 * 1024;
/// How long a removed file's versions are kept.
pub const REMOVED_KEPT_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// Why a name or a text can't be a project file's. None of them repeats
/// what was given: it may be a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Unfit {
    #[error(
        "a project file's name is a-z, 0-9 and single dashes, at most {MAX_NAME} characters, and \
         ends in .md, .txt, .csv, .json or .html, such as `websites.md`; it's never a path"
    )]
    Name,
    #[error("a project file has at most {most} KB, and this has {bytes} bytes", most = MAX_BYTES / 1024)]
    TooLong { bytes: usize },
    #[error("the text holds a character you wouldn't see (U+{code:04X})", code = u32::from(*.0))]
    Unseen(char),
    #[error("the {0} holds what looks like a secret, and secrets never go in a project file")]
    Secret(&'static str),
}

/// Whether `name` can be a project file's.
pub fn check_name(name: &str, secrets: &Redactor) -> Result<(), Unfit> {
    if secrets.holds_secret(name) {
        return Err(Unfit::Secret("name"));
    }
    let stem = ENDINGS.iter().find_map(|ending| name.strip_suffix(ending));
    let word = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    let fits = name.len() <= MAX_NAME && stem.is_some_and(|stem| stem.split('-').all(word));
    if fits { Ok(()) } else { Err(Unfit::Name) }
}

/// Whether `text` can be a version of a project file, kept as it is. An
/// empty one can.
pub fn check_text(text: &str, secrets: &Redactor) -> Result<(), Unfit> {
    if text.len() > MAX_BYTES {
        return Err(Unfit::TooLong { bytes: text.len() });
    }
    if let Some(c) = unseen(text, Lines::Many) {
        return Err(Unfit::Unseen(c));
    }
    if secrets.holds_secret(text) {
        return Err(Unfit::Secret("text"));
    }
    Ok(())
}

/// `text` in the parts it's read in, one at least: each at most
/// [`PART_BYTES`], cut after a line's end where it has one.
pub fn parts(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while rest.len() > PART_BYTES {
        let mut most = PART_BYTES;
        while !rest.is_char_boundary(most) {
            most -= 1;
        }
        let cut = rest[..most].rfind('\n').map_or(most, |end| end + 1);
        let (part, after) = rest.split_at(cut);
        parts.push(part);
        rest = after;
    }
    if parts.is_empty() || !rest.is_empty() {
        parts.push(rest);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "tok-4f9a2c7e1b";

    fn secrets() -> Redactor {
        Redactor::new([TOKEN.to_string()])
    }

    #[test]
    fn a_name_is_a_few_plain_words_and_an_ending() {
        let longest = format!("{}.md", "a".repeat(MAX_NAME - 3));
        for name in [
            "websites.md",
            "mail-texts-2.txt",
            "7.csv",
            "a.json",
            "b.html",
            &longest,
        ] {
            assert_eq!(check_name(name, &secrets()), Ok(()), "{name}");
        }
    }

    #[test]
    fn a_name_that_is_anything_else_is_refused() {
        let too_long = format!("{}.md", "a".repeat(MAX_NAME - 2));
        for name in [
            "",
            &too_long,
            "Websites.md",
            "WEBSITES.MD",
            "café.md",
            "wеbsites.md", // A Cyrillic `е`.
            ".x.md",
            ".md",
            "a/b.md",
            "/a.md",
            "a\\b.md",
            "..",
            "../a.md",
            "..md",
            "a..md",
            "websites",
            "websites.rs",
            "websites.md.sh",
            "a.b.md",
            "a b.md",
            "a_b.md",
            "-a.md",
            "a-.md",
            "a--b.md",
            "a.md\n",
            " a.md",
            "a\u{200B}.md",
            "a.md\u{202E}",
        ] {
            assert_eq!(check_name(name, &secrets()), Err(Unfit::Name), "{name:?}");
        }
    }

    #[test]
    fn a_text_may_be_empty_and_is_at_most_256_kb() {
        for text in ["", "# Sites\n\n\ta, b\r\n", &"x".repeat(MAX_BYTES)] {
            assert_eq!(check_text(text, &secrets()), Ok(()));
        }
        let refused = check_text(&"x".repeat(MAX_BYTES + 1), &secrets()).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "a project file has at most 256 KB, and this has 262145 bytes"
        );
    }

    #[test]
    fn a_hidden_character_in_a_text_is_refused() {
        for (text, c) in [
            ("a\u{202E}b", '\u{202E}'),
            ("a\u{E0041}b", '\u{E0041}'),
            ("a\u{1b}[2Jb", '\u{1b}'),
        ] {
            assert_eq!(check_text(text, &secrets()), Err(Unfit::Unseen(c)));
        }
    }

    #[test]
    fn a_secret_is_refused_and_never_repeated() {
        let named = check_name(&format!("{TOKEN}.md"), &secrets()).unwrap_err();
        // A key's shape, whatever values are known.
        let shaped = check_name("sk-abcdefghij0123456789.md", &Redactor::default());
        let written = check_text(&format!("The token is {TOKEN}."), &secrets()).unwrap_err();
        assert_eq!(named, Unfit::Secret("name"));
        assert_eq!(shaped, Err(Unfit::Secret("name")));
        assert_eq!(written, Unfit::Secret("text"));
        for refused in [named, written] {
            assert!(!refused.to_string().contains(TOKEN), "{refused}");
        }
    }

    #[test]
    fn a_long_text_is_read_in_parts_that_end_with_a_line() {
        assert_eq!(parts(""), [""]);
        assert_eq!(parts("one\ntwo"), ["one\ntwo"]);
        assert_eq!(parts(&"x".repeat(PART_BYTES)).len(), 1);
        let lines = "a line of the list\n".repeat(5000);
        let cut = parts(&lines);
        assert_eq!(cut.concat(), lines);
        assert!(cut.len() > 2);
        assert!(
            cut.iter()
                .all(|p| p.len() <= PART_BYTES && p.ends_with('\n'))
        );
        // One long line is cut between two characters.
        let line = "é".repeat(PART_BYTES);
        let cut = parts(&format!("x{line}")).concat();
        assert_eq!(cut, format!("x{line}"));
    }
}
