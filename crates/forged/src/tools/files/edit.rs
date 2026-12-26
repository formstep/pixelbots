//! `edit_file`: exact text in a file replaced, so a bot changes a few lines
//! without writing the whole file again.
//!
//! An edit is a write: the file must be as the bot last saw it, and what
//! it then holds is what the bot saw, so it may edit again without reading.
//!
//! The bot sees a file with its secrets removed (spec §16.2), so the text
//! to replace is looked for in that, never in the file as it is: whether
//! it's found, and how often, says nothing a read doesn't. Removing a
//! secret keeps every line end, so a line that redaction left alone is the
//! same line in the file; an edit is made there, and one that touches a
//! line with a secret is refused. Telling it apart from a line that holds
//! the mark itself says only that the line has a secret, never what.

use super::{
    EditArgs, FileMemory, Held, MAX_READ, Outcome, PathError, Put, Workspace, asked_change, current,
};
use forge_core::approval::AskedWrite;
use forge_core::redact::{MARK, Redactor};
use serde_json::json;

/// What the model is told about `edit_file`.
pub fn spec() -> (&'static str, serde_json::Value) {
    (
        "Replace exact text in a file you've read. `old_string` must be in the file \
         exactly once, with the same spaces and line ends, unless `replace_all` is set. \
         If the file changed since you read it, the edit is refused: read it again. \
         After an edit you may edit again without reading. A line holding a secret \
         Forge hides from you (`[redacted]`) can't be edited.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path relative to the project folder" },
                "old_string": { "type": "string", "description": "The text to replace, exactly as it is in the file" },
                "new_string": { "type": "string", "description": "The text to put in its place" },
                "replace_all": { "type": "boolean", "description": "Replace every place `old_string` is, not just one" }
            },
            "required": ["path", "old_string", "new_string"],
            "additionalProperties": false
        }),
    )
}

/// Make the edit.
pub fn run(ws: &Workspace, memory: &FileMemory, args: &EditArgs, secrets: &Redactor) -> Outcome {
    match change(ws, memory, args, secrets) {
        Ok((put, made)) => Outcome::done(
            format!("Edited `{}` {}.", put.shown, made.at()),
            Some(put.change),
        ),
        Err(why) => Outcome::refused(why),
    }
}

fn change(
    ws: &Workspace,
    memory: &FileMemory,
    args: &EditArgs,
    secrets: &Redactor,
) -> Result<(Put, Edited), String> {
    // An edit changes a file that's there; it never makes one, nor its
    // folders.
    let (file, real) = ws.open_existing(&args.path).map_err(|e| match e {
        PathError::Io(_, io) if io.kind() == std::io::ErrorKind::NotFound => missing(&args.path),
        e => format!("{e}."),
    })?;
    let held = Held::seen(ws, memory, file, real)?;
    let made = apply(&held.old, args, secrets, &held.shown)?;
    let put = held.replace(made.text.as_bytes())?;
    Ok((put, made))
}

/// Whether the edit could be made now, changing nothing.
pub fn check(
    ws: &Workspace,
    memory: &FileMemory,
    args: &EditArgs,
    secrets: &Redactor,
) -> Result<(), String> {
    let now = current(ws, &args.path)?.ok_or_else(|| missing(&args.path))?;
    now.unchanged(memory)?;
    apply(&now.bytes, args, secrets, &now.shown).map(drop)
}

/// What the edit would change in its file as it is now, without `secrets`,
/// to ask about. `None` if it can't be made.
pub fn asked(ws: &Workspace, args: &EditArgs, secrets: &Redactor) -> Option<AskedWrite> {
    let now = current(ws, &args.path).ok()??;
    let made = apply(&now.bytes, args, secrets, &now.shown).ok()?;
    Some(asked_change(Some(&now.bytes), &made.text, secrets))
}

fn missing(path: &str) -> String {
    format!("`{path}` doesn't exist; create it with write_file.")
}

/// A file's text after an edit.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::tools) struct Edited {
    pub(in crate::tools) text: String,
    /// How many places were replaced.
    places: usize,
    /// The line of the first, from 1.
    line: usize,
}

/// Text to find in a file, and what to put in its place.
#[derive(Debug, Clone, Copy)]
pub(in crate::tools) struct Passage<'a> {
    pub old: &'a str,
    pub new: &'a str,
    /// Every place it's found, not the only one.
    pub all: bool,
}

/// Why an edit can't be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tools) enum Unmade {
    /// There's no text to find.
    Empty,
    /// It would change nothing.
    Same,
    NotFound,
    /// Found at so many places, and only one was meant.
    Many(usize),
    /// It would make the file so many bytes, as the bot sees it.
    TooLarge(u64),
    /// It's on a line with a secret, which is hidden from the bot.
    Hidden,
}

impl Edited {
    /// Where it was made, as the bot is told.
    fn at(&self) -> String {
        if self.places == 1 {
            format!("at line {}", self.line)
        } else {
            format!("in {} places, the first at line {}", self.places, self.line)
        }
    }
}

/// The edit made to `old`, the bytes of the file shown as `shown`.
fn apply(old: &[u8], args: &EditArgs, secrets: &Redactor, shown: &str) -> Result<Edited, String> {
    let text = std::str::from_utf8(old)
        .map_err(|_not_utf8| format!("`{shown}` isn't text; edit_file changes text files."))?;
    let passage = Passage {
        old: &args.old_string,
        new: &args.new_string,
        all: args.replace_all,
    };
    replace(text, passage, secrets, MAX_READ).map_err(|why| match why {
        Unmade::Empty => "`old_string` is empty; give the text to replace. To write a whole \
                          file, use write_file."
            .into(),
        Unmade::Same => "`old_string` and `new_string` are the same; nothing would change.".into(),
        Unmade::NotFound => format!(
            "`old_string` isn't in `{shown}`. Give it exactly as the file has it, spaces and \
             line ends too; read the file again if you're not sure."
        ),
        Unmade::Many(times) => format!(
            "`old_string` is in `{shown}` {times} times. Give more of the text around the place \
             you mean, so it's there once, or set replace_all to change every one."
        ),
        Unmade::TooLarge(size) => format!(
            "The edit would make `{shown}` {size} bytes as you see it; edit_file makes no \
             file over {MAX_READ} bytes, as it couldn't be read again."
        ),
        Unmade::Hidden => format!(
            "What `old_string` covers in `{shown}` is on a line with a secret Forge hides from \
             you (shown as `{MARK}`), so edit_file can't change it. Edit the lines around it, \
             or ask the person to change it."
        ),
    })
}

/// `text` with the passage replaced, at most `most` bytes long as the bot
/// sees it.
pub(in crate::tools) fn replace(
    text: &str,
    passage: Passage<'_>,
    secrets: &Redactor,
    most: u64,
) -> Result<Edited, Unmade> {
    let Passage { old: find, new, .. } = passage;
    if find.is_empty() {
        return Err(Unmade::Empty);
    }
    if find == new {
        return Err(Unmade::Same);
    }
    // Looked for as the bot sees the file.
    let seen = secrets.redact(text);
    let at: Vec<usize> = seen.match_indices(find).map(|(i, _)| i).collect();
    let Some(&first) = at.first() else {
        return Err(Unmade::NotFound);
    };
    if at.len() > 1 && !passage.all {
        return Err(Unmade::Many(at.len()));
    }
    // Measured before it's made, as the bot sees it, so its size tells no
    // secret's length: a small edit in many places can make a file too
    // large to hold. What's written is then at most `most` larger.
    let size = (seen.len().saturating_sub(at.len() * find.len()) as u64)
        .saturating_add((at.len() as u64).saturating_mul(new.len() as u64));
    if size > most {
        return Err(Unmade::TooLarge(size));
    }
    let starts = in_file(text, &seen, &at, find.len()).ok_or(Unmade::Hidden)?;
    let mut out = String::with_capacity(text.len() + at.len() * new.len());
    let mut copied = 0;
    for start in starts {
        out.push_str(&text[copied..start]);
        out.push_str(new);
        copied = start + find.len();
    }
    out.push_str(&text[copied..]);
    Ok(Edited {
        text: out,
        places: at.len(),
        line: seen[..first].matches('\n').count() + 1,
    })
}

/// Where in `text` each place found in `seen`, its redacted form, is: if
/// every line each one touches is the same in both, at the same place in
/// that line. `None` if one touches a line redaction changed.
fn in_file(text: &str, seen: &str, at: &[usize], len: usize) -> Option<Vec<usize>> {
    let (lines, seen_lines) = (starts(text), starts(seen));
    // Redaction keeps every line end; if one went, nothing is matched up.
    if lines.len() != seen_lines.len() {
        return None;
    }
    let line = |starts: &[usize], t: &str, i: usize| -> std::ops::Range<usize> {
        starts[i]..starts.get(i + 1).copied().unwrap_or(t.len())
    };
    // Each line compared once, however many places are on it.
    let same: Vec<bool> = (0..lines.len())
        .map(|i| text[line(&lines, text, i)] == seen[line(&seen_lines, seen, i)])
        .collect();
    let of = |byte: usize| seen_lines.partition_point(|&s| s <= byte) - 1;
    at.iter()
        .map(|&found| {
            let (first, last) = (of(found), of(found + len - 1));
            same[first..=last]
                .iter()
                .all(|&same| same)
                .then(|| lines[first] + (found - seen_lines[first]))
        })
        .collect()
}

/// Where each line of `text` starts.
fn starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(old: &str, new: &str, all: bool) -> EditArgs {
        EditArgs {
            path: "a.rs".into(),
            old_string: old.into(),
            new_string: new.into(),
            replace_all: all,
        }
    }

    fn edit(
        text: &str,
        old: &str,
        new: &str,
        all: bool,
        secrets: &Redactor,
    ) -> Result<Edited, String> {
        apply(text.as_bytes(), &args(old, new, all), secrets, "a.rs")
    }

    #[test]
    fn one_place_is_replaced_and_its_line_said() {
        let made = edit(
            "fn a() {}\nfn b() {}\n",
            "fn b",
            "fn c",
            false,
            &Redactor::default(),
        )
        .expect("an edit");
        assert_eq!(
            made,
            Edited {
                text: "fn a() {}\nfn c() {}\n".into(),
                places: 1,
                line: 2
            }
        );
    }

    #[test]
    fn text_found_more_than_once_needs_replace_all() {
        let none = Redactor::default();
        let twice = edit("x = 1;\nx = 1;\n", "x = 1", "x = 2", false, &none).unwrap_err();
        assert!(
            twice.contains("2 times") && twice.contains("replace_all"),
            "{twice}"
        );
        let made = edit("x = 1;\nx = 1;\n", "x = 1", "x = 2", true, &none).expect("an edit");
        assert_eq!(
            (made.text.as_str(), made.places, made.line),
            ("x = 2;\nx = 2;\n", 2, 1)
        );
    }

    #[test]
    fn nothing_found_empty_or_the_same_is_refused() {
        let none = Redactor::default();
        let missing = edit("fn a() {}\n", "fn  a", "fn b", false, &none).unwrap_err();
        assert!(missing.contains("isn't in `a.rs`"), "{missing}");
        let empty = edit("fn a() {}\n", "", "fn b", false, &none).unwrap_err();
        assert!(empty.contains("is empty"), "{empty}");
        let same = edit("fn a() {}\n", "fn a", "fn a", false, &none).unwrap_err();
        assert!(same.contains("the same"), "{same}");
        let binary = apply(&[0xff, 0xfe, b'a'], &args("a", "b", false), &none, "a.rs").unwrap_err();
        assert!(binary.contains("isn't text"), "{binary}");
    }

    /// Lines without a secret are edited where they are in the file, even
    /// below a secret whose mark is longer or shorter than it.
    #[test]
    fn lines_beside_a_secret_are_edited_in_place() {
        let secrets = Redactor::new(["hunter2secret".to_string()]);
        let text = "key = hunter2secret\nport = 1\nkey2 = hunter2secret, again\nport = 2\n";
        let made = edit(text, "port = 2", "port = 3", false, &secrets).expect("an edit");
        assert_eq!(
            made.text,
            "key = hunter2secret\nport = 1\nkey2 = hunter2secret, again\nport = 3\n"
        );
        assert_eq!(made.line, 4);
        let all = edit(text, "port = ", "port: ", true, &secrets).expect("an edit");
        assert_eq!(
            all.text,
            "key = hunter2secret\nport: 1\nkey2 = hunter2secret, again\nport: 2\n"
        );
    }

    /// A short text in many places can't make a file too large to hold:
    /// it's measured before it's made, as the bot sees it, so no secret's
    /// length shows.
    #[test]
    fn an_edit_makes_no_file_too_large_to_read() {
        let none = Redactor::default();
        let text = "a".repeat(100_000);
        let long = "b".repeat(100);
        let refused = edit(&text, "a", &long, true, &none).unwrap_err();
        assert!(
            refused.starts_with("The edit would make `a.rs` 10000000 bytes as you see it"),
            "{refused}"
        );
        let made = edit(&text[..1000], "a", &long, true, &none).unwrap();
        assert_eq!(made.text.len(), 100_000);
        // `[redacted]\n` and the rest, not the secret's 5,000 bytes.
        let secret = "s".repeat(5000);
        let hidden = format!("{secret}\n{}", "x".repeat(100_000));
        let refused = edit(&hidden, "x", &long, true, &Redactor::new([secret])).unwrap_err();
        assert!(refused.contains(" 10000011 bytes "), "{refused}");
    }

    /// However many places are on one long line, it's compared once.
    #[test]
    fn many_places_on_one_line_are_found_at_once() {
        let text = "a".repeat(1_000_000);
        let began = std::time::Instant::now();
        let made = edit(&text, "a", "b", true, &Redactor::default()).unwrap();
        assert_eq!((made.places, made.text.len()), (1_000_000, 1_000_000));
        assert!(began.elapsed() < std::time::Duration::from_secs(10));
    }

    /// The text is looked for as the bot sees it: a part of a secret isn't
    /// found, so neither "found" nor "refused" tells what a secret holds,
    /// and a line holding one isn't changed, even where the bot's text is
    /// beside the secret or is the mark.

    #[test]
    fn a_secret_is_neither_found_nor_changed() {
        let secrets = Redactor::new(["hunter2secret".to_string()]);
        let text = "key = hunter2secret\nprobe: hunter2\n";
        // A probe written beside it is found once, as the bot sees it.
        let probe = edit(text, "hunter2", "x", true, &secrets).expect("an edit");
        assert_eq!(probe.text, "key = hunter2secret\nprobe: x\n");
        assert_eq!(probe.places, 1);
        // Text in the secret isn't found; text the bot sees on its line is
        // found, and refused.
        for (old, said) in [
            ("hunter2s", "isn't in"),
            ("secret", "isn't in"),
            ("key = hunter", "isn't in"),
            ("key = [redacted]", "line with a secret"),
            ("key = ", "line with a secret"),
            ("[redacted]", "line with a secret"),
            ("= [red", "line with a secret"),
        ] {
            let refused = edit(text, old, "x", false, &secrets).unwrap_err();
            assert!(refused.contains(said), "{old}: {refused}");
            assert!(!refused.contains("hunter"), "{refused}");
        }
        // Every place or none: one on a secret's line refuses them all.
        let both = "x = 1; key = hunter2secret\nx = 1;\n";
        let refused = edit(both, "x = 1;", "x = 2;", true, &secrets).unwrap_err();
        assert!(refused.contains("line with a secret"), "{refused}");
        // Across lines too: one of them holds the secret.
        let across = edit(text, "acted]\nprobe", "x", false, &secrets).unwrap_err();
        assert!(across.contains("line with a secret"), "{across}");
        let across = edit(text, "]\nprobe", "x", false, &secrets).unwrap_err();
        assert!(across.contains("line with a secret"), "{across}");
    }

    /// The mark written in a file, not standing for a secret, is text like
    /// any other.
    #[test]
    fn the_mark_itself_is_text() {
        let secrets = Redactor::new(["hunter2secret".to_string()]);
        let text = "assert_eq!(said, \"[redacted]\");\nkey = hunter2secret\n";
        let made = edit(text, "\"[redacted]\"", "MARK", false, &secrets).expect("an edit");
        assert_eq!(made.text, "assert_eq!(said, MARK);\nkey = hunter2secret\n");
    }

    /// A key block's lines are each a mark: none of them is edited, and
    /// the lines after it are, at their place.
    #[test]
    fn a_key_block_is_left_whole() {
        let none = Redactor::default();
        let text = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n\
                    QyNTUxOQAAACD0000000000\n-----END OPENSSH PRIVATE KEY-----\nafter\n";
        let inside = edit(text, "[redacted]\nafter", "x", false, &none).unwrap_err();
        assert!(inside.contains("line with a secret"), "{inside}");
        let made = edit(text, "after", "later", false, &none).expect("an edit");
        assert!(made.text.starts_with("-----BEGIN OPENSSH") && made.text.ends_with("later\n"));
    }

    mod in_a_workspace {
        use super::*;
        use crate::tools::files::tests::{Fixture, fixture};
        use forge_core::diff::DiffKind;
        use forge_core::digest::sha256_hex;
        use forge_core::run::FileOp;

        fn edit_args(path: &str, old: &str, new: &str) -> EditArgs {
            EditArgs {
                path: path.into(),
                ..args(old, new, false)
            }
        }

        fn call(f: &mut Fixture, path: &str, old: &str, new: &str) -> Outcome {
            let out = run(
                &f.ws,
                &f.memory,
                &edit_args(path, old, new),
                &Redactor::default(),
            );
            f.remember(&out);
            out
        }

        fn checked(f: &Fixture, path: &str, old: &str, new: &str) -> Result<(), String> {
            check(
                &f.ws,
                &f.memory,
                &edit_args(path, old, new),
                &Redactor::default(),
            )
        }

        #[test]
        fn every_place_is_edited_and_counted() {
            let mut f = fixture();
            std::fs::write(f.root.join("src/twice.rs"), "a\nx\nx\n").unwrap();
            assert!(f.read("src/twice.rs").ok);
            let all = EditArgs {
                replace_all: true,
                ..edit_args("src/twice.rs", "x", "y")
            };
            let out = run(&f.ws, &f.memory, &all, &Redactor::default());
            assert_eq!(
                out.text,
                "Edited `src/twice.rs` in 2 places, the first at line 2."
            );
            assert_eq!(f.on_disk("src/twice.rs"), "a\ny\ny\n");
        }

        #[test]
        fn edits_follow_each_other_without_reading_again() {
            let mut f = fixture();
            assert!(f.read("src/lib.rs").ok);
            let out = call(&mut f, "src/lib.rs", "fn a", "fn b");
            assert!(out.ok, "{}", out.text);
            assert_eq!(out.text, "Edited `src/lib.rs` at line 1.");
            let change = out.change.expect("a change");
            assert_eq!(change.op, FileOp::Write);
            assert_eq!(change.before, Some(sha256_hex(b"fn a() {}\n")));
            assert_eq!(change.after, Some(sha256_hex(b"fn b() {}\n")));
            let again = call(&mut f, "src/lib.rs", "{}", "{ 1 }");
            assert!(again.ok, "{}", again.text);
            assert_eq!(f.on_disk("src/lib.rs"), "fn b() { 1 }\n");
        }

        #[test]
        fn a_file_not_read_isnt_edited() {
            let mut f = fixture();
            let refused = call(&mut f, "src/lib.rs", "fn a", "fn b");
            assert!(
                !refused.ok && refused.text.contains("haven't read it"),
                "{}",
                refused.text
            );
            assert!(checked(&f, "src/lib.rs", "fn a", "fn b").is_err());
            assert_eq!(f.on_disk("src/lib.rs"), "fn a() {}\n");
        }

        #[test]
        fn a_file_changed_since_it_was_read_isnt_edited() {
            let mut f = fixture();
            assert!(f.read("src/lib.rs").ok);
            std::fs::write(f.root.join("src/lib.rs"), "fn a() { yours }\n").unwrap();
            let check = checked(&f, "src/lib.rs", "fn a", "fn b").unwrap_err();
            assert!(check.contains("changed since"), "{check}");
            let refused = call(&mut f, "src/lib.rs", "fn a", "fn b");
            assert!(
                !refused.ok && refused.text.contains("changed since"),
                "{}",
                refused.text
            );
            assert_eq!(f.on_disk("src/lib.rs"), "fn a() { yours }\n");
        }

        /// A refused edit, checked or made, leaves the file as it was.
        #[test]
        fn a_refused_edit_changes_nothing() {
            let mut f = fixture();
            std::fs::write(f.root.join("src/twice.rs"), "x\nx\n").unwrap();
            assert!(f.read("src/twice.rs").ok);
            for (old, new, said) in [
                ("x", "y", "2 times"),
                ("z", "y", "isn't in"),
                ("x", "x", "the same"),
            ] {
                let check = checked(&f, "src/twice.rs", old, new).unwrap_err();
                assert!(check.contains(said), "{check}");
                let out = call(&mut f, "src/twice.rs", old, new);
                assert!(!out.ok && out.text.contains(said), "{}", out.text);
                assert_eq!(f.on_disk("src/twice.rs"), "x\nx\n");
            }
        }

        /// An edit makes no file and no folder.
        #[test]
        fn a_missing_file_isnt_made() {
            let mut f = fixture();
            let out = call(&mut f, "src/new/x.rs", "a", "b");
            assert!(
                !out.ok && out.text.contains("doesn't exist"),
                "{}",
                out.text
            );
            assert!(
                checked(&f, "src/new/x.rs", "a", "b")
                    .unwrap_err()
                    .contains("doesn't exist")
            );
            assert!(!f.root.join("src/new").exists());
            let beside = call(&mut f, "src/new.rs", "a", "b");
            assert!(beside.text.contains("doesn't exist"), "{}", beside.text);
            assert!(!f.root.join("src/new.rs").exists());
            let folder = call(&mut f, "src", "a", "b");
            assert!(!folder.ok, "{}", folder.text);
        }

        /// What a write may never touch, an edit can't either, through a
        /// link too.
        #[test]
        fn an_edit_goes_only_where_a_write_may() {
            let mut f = fixture();
            let outside = f.root.parent().unwrap().join("outside/secret.txt");
            std::os::unix::fs::symlink(&outside, f.root.join("escape.txt")).unwrap();
            for path in [
                ".git/config",
                "factory/forge.toml",
                "../outside/secret.txt",
                outside.to_str().unwrap(),
                "escape.txt",
            ] {
                let out = call(&mut f, path, "s", "t");
                assert!(!out.ok, "{path}: {}", out.text);
                assert!(checked(&f, path, "s", "t").is_err(), "{path}");
            }
            assert_eq!(std::fs::read_to_string(&outside).unwrap(), "s");
            assert_eq!(f.on_disk(".git/config"), "[core]");
        }

        /// What you're asked about is the file as the edit leaves it,
        /// without its secrets.
        #[test]
        fn the_ask_shows_the_edit_without_secrets() {
            let f = fixture();
            std::fs::write(f.root.join("app.env"), "KEY=hunter2secret\nPORT=1\n").unwrap();
            let secrets = Redactor::new(["hunter2secret".to_string()]);
            let args = edit_args("app.env", "PORT=1", "PORT=2");
            let asked = asked(&f.ws, &args, &secrets).expect("an ask");
            assert!(!asked.new);
            assert_eq!(asked.text, "KEY=[redacted]\nPORT=2\n");
            let lines: Vec<(DiffKind, &str)> = asked
                .change
                .lines
                .iter()
                .map(|l| (l.kind, l.text.as_str()))
                .collect();
            assert_eq!(
                lines,
                [
                    (DiffKind::Kept, "KEY=[redacted]"),
                    (DiffKind::Removed, "PORT=1"),
                    (DiffKind::Added, "PORT=2")
                ]
            );
        }
    }
}
