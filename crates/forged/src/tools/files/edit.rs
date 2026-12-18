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

use super::{Outcome, PathError, Workspace, read_all, sha256_hex, unchanged};
use crate::tools::EditArgs;
use forge_core::approval::AskedWrite;
use forge_core::redact::{MARK, Redactor};
use serde_json::json;
use std::borrow::Cow;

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
pub fn run(
    ws: &Workspace,
    memory: &super::FileMemory,
    args: &EditArgs,
    secrets: &Redactor,
) -> Outcome {
    // An edit changes a file that's there; it never makes one, nor its
    // folders.
    if let Err(why) = existing(ws, &args.path) {
        return Outcome::refused(why);
    }
    let mut at = String::new();
    let put = super::put(ws, memory, &args.path, |old, shown| {
        let old = old.ok_or_else(|| missing(shown))?;
        let made = apply(old, args, secrets, shown)?;
        at = if made.places == 1 {
            format!("at line {}", made.line)
        } else {
            format!("in {} places, the first at line {}", made.places, made.line)
        };
        Ok(made.text.into_bytes())
    });
    match put {
        Ok(put) => Outcome::done(format!("Edited `{}` {at}.", put.shown), Some(put.change)),
        Err(why) => Outcome::refused(why),
    }
}

/// Whether the edit could be made now, changing nothing.
pub fn check(
    ws: &Workspace,
    memory: &super::FileMemory,
    args: &EditArgs,
    secrets: &Redactor,
) -> Result<(), String> {
    let (old, real, shown) = current(ws, &args.path)?;
    unchanged(memory.get(&real), Some(&sha256_hex(&old)), &shown)?;
    apply(&old, args, secrets, &shown).map(drop)
}

/// What the edit would change in its file as it is now, without `secrets`,
/// to ask about. `None` if it can't be made.
pub fn asked(ws: &Workspace, args: &EditArgs, secrets: &Redactor) -> Option<AskedWrite> {
    let (old, _, shown) = current(ws, &args.path).ok()?;
    let made = apply(&old, args, secrets, &shown).ok()?;
    super::asked_write(ws, &args.path, &made.text, secrets)
}

/// What the file at `path` holds now, its real path and how it's shown.
fn current(ws: &Workspace, path: &str) -> Result<(Vec<u8>, std::path::PathBuf, String), String> {
    let (file, real) = ws.open_read(path).map_err(|e| not_there(path, &e))?;
    let shown = ws.relative(&real);
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        return Err(format!("{}.", PathError::Folder(shown)));
    }
    let old = read_all(&file, &shown)?;
    Ok((old, real, shown))
}

fn existing(ws: &Workspace, path: &str) -> Result<(), String> {
    current(ws, path).map(drop)
}

fn not_there(path: &str, e: &PathError) -> String {
    match e {
        PathError::Io(_, io) if io.kind() == std::io::ErrorKind::NotFound => missing(path),
        e => format!("{e}."),
    }
}

fn missing(shown: &str) -> String {
    format!("`{shown}` doesn't exist; create it with write_file.")
}

/// A file's text after an edit.
#[derive(Debug, PartialEq, Eq)]
struct Edited {
    text: String,
    /// How many places were replaced.
    places: usize,
    /// The line of the first, from 1.
    line: usize,
}

/// The edit made to `old`, the bytes of the file shown as `shown`.
fn apply(old: &[u8], args: &EditArgs, secrets: &Redactor, shown: &str) -> Result<Edited, String> {
    let text = std::str::from_utf8(old)
        .map_err(|_not_utf8| format!("`{shown}` isn't text; edit_file changes text files."))?;
    let find = args.old_string.as_str();
    if find.is_empty() {
        return Err(
            "`old_string` is empty; give the text to replace. To write a whole file, \
                    use write_file."
                .into(),
        );
    }
    if find == args.new_string {
        return Err("`old_string` and `new_string` are the same; nothing would change.".into());
    }
    // Looked for as the bot sees the file.
    let seen = secrets.redact(text);
    let at: Vec<usize> = seen.match_indices(find).map(|(i, _)| i).collect();
    match at.len() {
        0 => {
            return Err(format!(
                "`old_string` isn't in `{shown}`. Give it exactly as the file has it, spaces \
                 and line ends too; read the file again if you're not sure."
            ));
        }
        n if n > 1 && !args.replace_all => {
            return Err(format!(
                "`old_string` is in `{shown}` {n} times. Give more of the text around the \
                 place you mean, so it's there once, or set replace_all to change every one."
            ));
        }
        _ => {}
    }
    let line = seen[..at[0]].matches('\n').count() + 1;
    let in_file = match &seen {
        Cow::Borrowed(_) => at.clone(),
        Cow::Owned(seen) => in_file(text, seen, &at, find.len()).ok_or_else(|| {
            format!(
                "What `old_string` covers in `{shown}` is on a line with a secret Forge hides \
                 from you (shown as `{MARK}`), so edit_file can't change it. Edit the lines \
                 around it, or ask the person to change it."
            )
        })?,
    };
    let mut out = String::with_capacity(text.len() + at.len() * args.new_string.len());
    let mut copied = 0;
    for start in in_file {
        out.push_str(&text[copied..start]);
        out.push_str(&args.new_string);
        copied = start + find.len();
    }
    out.push_str(&text[copied..]);
    Ok(Edited {
        text: out,
        places: at.len(),
        line,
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
    let of = |byte: usize| seen_lines.partition_point(|&s| s <= byte) - 1;
    at.iter()
        .map(|&found| {
            let (first, last) = (of(found), of(found + len - 1));
            let same = (first..=last)
                .all(|i| text[line(&lines, text, i)] == seen[line(&seen_lines, seen, i)]);
            let start = lines[first] + (found - seen_lines[first]);
            (same && text.get(start..start + len) == seen.get(found..found + len)).then_some(start)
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
        for old in [
            "hunter2s",
            "secret",
            "key = [redacted]",
            "key = ",
            "[redacted]",
            "= [red",
        ] {
            let refused = edit(text, old, "x", false, &secrets).unwrap_err();
            assert!(
                refused.contains("isn't in") || refused.contains("line with a secret"),
                "{old}: {refused}"
            );
            assert!(!refused.contains("hunter"), "{refused}");
        }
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
        use forge_core::run::FileOp;

        fn call(f: &mut Fixture, path: &str, old: &str, new: &str) -> Outcome {
            let args = EditArgs {
                path: path.into(),
                old_string: old.into(),
                new_string: new.into(),
                replace_all: false,
            };
            let out = run(&f.ws, &f.memory, &args, &Redactor::default());
            f.remember(&out);
            out
        }

        fn checked(f: &Fixture, path: &str, old: &str, new: &str) -> Result<(), String> {
            let args = EditArgs {
                path: path.into(),
                old_string: old.into(),
                new_string: new.into(),
                replace_all: false,
            };
            check(&f.ws, &f.memory, &args, &Redactor::default())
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
            let args = EditArgs {
                path: "app.env".into(),
                old_string: "PORT=1".into(),
                new_string: "PORT=2".into(),
                replace_all: false,
            };
            let asked = asked(&f.ws, &args, &secrets).expect("an ask");
            assert!(!asked.new);
            assert_eq!(asked.text, "KEY=[redacted]\nPORT=2\n");
            let shown = format!("{:?}", asked.change);
            assert!(
                shown.contains("PORT=2") && !shown.contains("hunter2"),
                "{shown}"
            );
        }
    }
}
