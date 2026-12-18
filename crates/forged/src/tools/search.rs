//! `search_files`: the project's text files searched line by line, like
//! `grep -rn`, so a bot finds code without a shell command to ask about.
//!
//! A search reads what `read_file` would: each file is opened through the
//! workspace's checks, nothing in `.git`, the factory checkout or Forge's
//! data folder, and no link is followed. The pattern is matched against the
//! text as `read_file` shows it, secrets already removed, so a pattern can't
//! tell what a secret holds. A search records no file as read: to change a
//! file, the bot reads it first.
//!
//! What a `.gitignore` names without wildcards (`target/`, `/dist`,
//! `node_modules`) is skipped, so a project's build output doesn't fill the
//! search; patterns with wildcards aren't read. Forge never runs git for
//! this: a project's git config could start a program.

use super::files::read_all;
use super::{Outcome, SearchArgs};
use crate::workspace::Workspace;
use forge_core::redact::Redactor;
use regex::{Regex, RegexBuilder};
use serde_json::json;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The most matching lines shown.
const MAX_MATCHES: usize = 100;
/// The most characters of a matching line shown.
const MAX_LINE: usize = 240;
/// Files larger than this aren't searched.
const MAX_FILE: u64 = 1024 * 1024;
/// How far one search goes.
const LIMITS: Limits = Limits {
    files: 20_000,
    bytes: 256 * 1024 * 1024,
    seen: 100_000,
};
/// The largest compiled pattern, in bytes.
const MAX_PATTERN: usize = 1024 * 1024;
/// The most skipped names listed by name.
const MAX_LISTED: usize = 5;

/// What the model is told about `search_files`.
pub fn spec() -> (&'static str, serde_json::Value) {
    (
        "Search the project's text files for lines that match a regular expression \
         (Rust's regex syntax, matched a line at a time), like `grep -rn`. Shows up to \
         100 lines as `path:line: text`. Skips `.git`, links, files over 1 MB or not \
         text, and what a `.gitignore` names without wildcards (like `target/`): give \
         one as `path` to search it. A search doesn't count as reading a file.",
        json!({
            "type": "object",
            "properties": {
                "pattern": { "type": "string", "description": "The regular expression, e.g. `fn \\w+_file` or `TODO`" },
                "path": { "type": "string", "description": "File or folder relative to the project folder; default `.`" },
                "name": { "type": "string", "description": "Only files whose name matches, with `*` and `?`, e.g. `*.rs`" },
                "ignore_case": { "type": "boolean", "description": "Match upper and lower case alike" }
            },
            "required": ["pattern"],
            "additionalProperties": false
        }),
    )
}

/// Search the file or folder at `args.path`.
pub fn search(ws: &Workspace, args: &SearchArgs, secrets: &Redactor) -> Outcome {
    let pattern = match compile(args) {
        Ok(pattern) => pattern,
        Err(why) => return Outcome::refused(why),
    };
    if let Some(name) = &args.name
        && (name.is_empty() || name.contains('/'))
    {
        return Outcome::refused(
            "`name` matches file names only, such as `*.rs`; give a folder as `path`.",
        );
    }
    let (file, real) = match ws.open_read(&args.path) {
        Ok(opened) => opened,
        Err(e) => return Outcome::refused(format!("{e}.")),
    };
    let mut found = Found::new(&pattern, secrets, LIMITS);
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        drop(file);
        let rules = above(ws, &real);
        found.walk(ws, real, rules, args.name.as_deref());
    } else {
        found.file(ws, &ws.relative(&real));
    }
    Outcome::done(found.said(), None)
}

/// The pattern as the bot wrote it, compiled with a size limit.
fn compile(args: &SearchArgs) -> Result<Regex, String> {
    if args.pattern.is_empty() {
        return Err("`pattern` is empty; give the text or regular expression to find.".into());
    }
    RegexBuilder::new(&args.pattern)
        .case_insensitive(args.ignore_case)
        .size_limit(MAX_PATTERN)
        .build()
        .map_err(|e| format!("`pattern` isn't a regular expression Forge can use: {e}"))
}

/// How far one search goes: no folder, however large or deep, holds
/// forged's thread for long or fills its memory.
#[derive(Debug, Clone, Copy)]
struct Limits {
    /// Files read.
    files: usize,
    /// Bytes read.
    bytes: u64,
    /// Entries looked at: every file, folder and link a listing gives,
    /// skipped or not.
    seen: usize,
}

/// What a search found and passed over.
struct Found<'a> {
    pattern: &'a Regex,
    secrets: &'a Redactor,
    limits: Limits,
    lines: Vec<String>,
    /// More lines matched than are shown.
    more: bool,
    files: usize,
    bytes: u64,
    seen: usize,
    /// It stopped at one of its [`Limits`].
    stopped: bool,
    large: usize,
    not_text: usize,
    unreadable: usize,
    links: usize,
    /// What a `.gitignore` named: the first few, and how many in all.
    ignored: Vec<String>,
    ignored_all: usize,
}

impl<'a> Found<'a> {
    fn new(pattern: &'a Regex, secrets: &'a Redactor, limits: Limits) -> Self {
        Self {
            pattern,
            secrets,
            limits,
            lines: Vec::new(),
            more: false,
            files: 0,
            bytes: 0,
            seen: 0,
            stopped: false,
            large: 0,
            not_text: 0,
            unreadable: 0,
            links: 0,
            ignored: Vec::new(),
            ignored_all: 0,
        }
    }

    fn done(&self) -> bool {
        self.more || self.stopped
    }

    /// Every file below `top`, a folder's files before its folders, each
    /// in name order, with `rules` from the `.gitignore`s above it.
    fn walk(&mut self, ws: &Workspace, top: PathBuf, rules: Rc<Vec<Ignore>>, name: Option<&str>) {
        let mut folders = vec![(top, rules)];
        while let Some((dir, inherited)) = folders.pop() {
            if self.done() {
                return;
            }
            let ignores = with_gitignore(ws, &dir, &inherited);
            let Ok(listing) = std::fs::read_dir(&dir) else {
                self.unreadable += 1;
                continue;
            };
            // A listing past what's left of the limit isn't held at all.
            let room = self.limits.seen.saturating_sub(self.seen);
            let mut paths: Vec<PathBuf> = listing
                .filter_map(|e| e.ok().map(|e| e.path()))
                .take(room.saturating_add(1))
                .collect();
            if paths.len() > room {
                self.stopped = true;
                return;
            }
            self.seen += paths.len();
            paths.sort();
            let mut below = Vec::new();
            for path in paths {
                if self.done() {
                    return;
                }
                // `.git`, the factory checkout and Forge's data folder.
                if ws.check(&path, "").is_err() {
                    continue;
                }
                let Ok(meta) = path.symlink_metadata() else {
                    continue;
                };
                if meta.is_symlink() {
                    self.links += 1;
                    continue;
                }
                if ignores.iter().any(|rule| rule.covers(&path, meta.is_dir())) {
                    if self.ignored.len() < MAX_LISTED {
                        self.ignored.push(ws.relative(&path));
                    }
                    self.ignored_all += 1;
                    continue;
                }
                if meta.is_dir() {
                    below.push(path);
                } else if meta.is_file() && name.is_none_or(|n| named(&path, n)) {
                    self.file(ws, &ws.relative(&path));
                }
            }
            folders.extend(below.into_iter().rev().map(|d| (d, Rc::clone(&ignores))));
        }
    }

    /// Search one file, opened as `read_file` opens it.
    fn file(&mut self, ws: &Workspace, shown: &str) {
        if self.files >= self.limits.files || self.bytes >= self.limits.bytes {
            self.stopped = true;
            return;
        }
        let Ok((file, real)) = ws.open_read(shown) else {
            self.unreadable += 1;
            return;
        };
        if file.metadata().is_ok_and(|m| m.len() > MAX_FILE) {
            self.large += 1;
            return;
        }
        let shown = ws.relative(&real);
        let Ok(bytes) = read_all(&file, &shown) else {
            self.unreadable += 1;
            return;
        };
        self.files += 1;
        self.bytes += bytes.len() as u64;
        let Ok(text) = std::str::from_utf8(&bytes) else {
            self.not_text += 1;
            return;
        };
        // As `read_file` shows it: what the pattern sees holds no secret.
        let shown_text = self.secrets.redact(text);
        for (at, line) in shown_text.lines().enumerate() {
            if !self.pattern.is_match(line) {
                continue;
            }
            if self.lines.len() == MAX_MATCHES {
                self.more = true;
                return;
            }
            self.lines
                .push(format!("{shown}:{}: {}", at + 1, cut(line)));
        }
    }

    /// What the bot is told: the lines, then what was passed over.
    fn said(&self) -> String {
        let mut text = if self.lines.is_empty() {
            format!(
                "No matches in {} file{}.",
                self.files,
                if self.files == 1 { "" } else { "s" }
            )
        } else {
            self.lines.join("\n")
        };
        let mut notes = Vec::new();
        if self.more {
            notes.push(format!(
                "only the first {MAX_MATCHES} matching lines are shown; narrow the search with \
                 `path`, `name` or a longer pattern"
            ));
        }
        if self.stopped {
            notes.push(format!(
                "the search stopped after {} and {} entries looked at; search a smaller folder",
                files(self.files),
                self.seen
            ));
        }
        if self.large > 0 {
            notes.push(format!(
                "{} over {} MB not searched",
                files(self.large),
                MAX_FILE / (1024 * 1024)
            ));
        }
        if self.not_text > 0 {
            notes.push(format!(
                "{} that aren't text not searched",
                files(self.not_text)
            ));
        }
        if self.unreadable > 0 {
            notes.push(format!(
                "{} that can't be read not searched",
                files(self.unreadable)
            ));
        }
        if self.links > 0 {
            notes.push(format!("{} not followed", links(self.links)));
        }
        if !self.ignored.is_empty() {
            let mut listed: Vec<String> = self
                .ignored
                .iter()
                .take(MAX_LISTED)
                .map(|p| format!("`{p}`"))
                .collect();
            if self.ignored_all > self.ignored.len() {
                listed.push(format!("{} more", self.ignored_all - self.ignored.len()));
            }
            notes.push(format!(
                "skipped as a .gitignore names them: {}; search one by giving it as `path`",
                listed.join(", ")
            ));
        }
        for note in notes {
            let _ = write!(text, "\n[{note}]");
        }
        text
    }
}

fn files(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

fn links(n: usize) -> String {
    format!("{n} link{}", if n == 1 { "" } else { "s" })
}

/// A line cut to [`MAX_LINE`] characters. It's cut after secrets are
/// removed, so no part of one is left at the cut.
fn cut(line: &str) -> String {
    match line.char_indices().nth(MAX_LINE) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

/// Whether the file's name matches `glob`, where `*` is any run of
/// characters and `?` any one.
fn named(path: &Path, glob: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| wildcard(glob, n))
}

fn wildcard(glob: &str, name: &str) -> bool {
    let (glob, name): (Vec<char>, Vec<char>) = (glob.chars().collect(), name.chars().collect());
    let (mut g, mut n) = (0, 0);
    // Where the last `*` was, and where in the name it was tried up to.
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match glob.get(g) {
            Some('*') => {
                star = Some((g, n));
                g += 1;
            }
            Some(&c) if c == '?' || c == name[n] => {
                g += 1;
                n += 1;
            }
            _ => match star {
                Some((at, tried)) => {
                    g = at + 1;
                    n = tried + 1;
                    star = Some((at, tried + 1));
                }
                None => return false,
            },
        }
    }
    glob[g..].iter().all(|&c| c == '*')
}

/// A line of a `.gitignore` that names a file or folder plainly.
#[derive(Debug, Clone)]
struct Ignore {
    kind: Named,
    /// It ends in `/`: folders only.
    folders_only: bool,
}

#[derive(Debug, Clone)]
enum Named {
    /// A name, anywhere below the `.gitignore`'s folder.
    Anywhere(String),
    /// A path from the `.gitignore`'s folder.
    At(PathBuf),
}

impl Ignore {
    /// The rule a line of the `.gitignore` in `base` gives, if it names
    /// something plainly. Comments, negations and wildcards give none.
    fn read(base: &Path, line: &str) -> Option<Self> {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            return None;
        }
        if line.contains(['*', '?', '[', '\\']) {
            return None;
        }
        let (line, folders_only) = match line.strip_suffix('/') {
            Some(rest) => (rest, true),
            None => (line, false),
        };
        let anchored = line.starts_with('/');
        let line = line.trim_start_matches('/');
        if line.is_empty() || line.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return None;
        }
        let kind = if anchored || line.contains('/') {
            Named::At(base.join(line))
        } else {
            Named::Anywhere(line.to_string())
        };
        Some(Self { kind, folders_only })
    }

    fn covers(&self, path: &Path, is_dir: bool) -> bool {
        if self.folders_only && !is_dir {
            return false;
        }
        match &self.kind {
            Named::Anywhere(name) => path.file_name().is_some_and(|n| n == name.as_str()),
            Named::At(at) => path == at,
        }
    }
}

/// The rules from the `.gitignore`s above `top`, from the project's top
/// down, so a search of a folder skips what one of them names in it.
fn above(ws: &Workspace, top: &Path) -> Rc<Vec<Ignore>> {
    let mut rules = Rc::new(Vec::new());
    let Ok(inside) = top.strip_prefix(ws.root()) else {
        return rules;
    };
    let mut dir = ws.root().to_path_buf();
    for part in inside.components() {
        rules = with_gitignore(ws, &dir, &rules);
        dir.push(part);
    }
    rules
}

/// The rules in force in `dir`: those above it and its own `.gitignore`'s,
/// read through the workspace's checks like any file.
fn with_gitignore(ws: &Workspace, dir: &Path, inherited: &Rc<Vec<Ignore>>) -> Rc<Vec<Ignore>> {
    let own = dir.join(".gitignore");
    let Ok(meta) = own.symlink_metadata() else {
        return Rc::clone(inherited);
    };
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Rc::clone(inherited);
    }
    let shown = ws.relative(&own);
    let Ok((file, _)) = ws.open_read(&shown) else {
        return Rc::clone(inherited);
    };
    let Ok(bytes) = read_all(&file, &shown) else {
        return Rc::clone(inherited);
    };
    let text = String::from_utf8_lossy(&bytes);
    let own: Vec<Ignore> = text.lines().filter_map(|l| Ignore::read(dir, l)).collect();
    if own.is_empty() {
        return Rc::clone(inherited);
    }
    let mut all: Vec<Ignore> = Vec::with_capacity(inherited.len() + own.len());
    all.extend(inherited.iter().cloned());
    all.extend(own);
    Rc::new(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::files::tests::{Fixture, fixture};

    fn args(pattern: &str, path: &str) -> SearchArgs {
        SearchArgs {
            pattern: pattern.into(),
            path: path.into(),
            name: None,
            ignore_case: false,
        }
    }

    fn found(f: &Fixture, args: &SearchArgs, secrets: &Redactor) -> Outcome {
        let out = search(&f.ws, args, secrets);
        // A search reads no file for the stale-write check.
        assert_eq!(out.change, None);
        out
    }

    fn put(f: &Fixture, rel: &str, text: &str) {
        let path = f.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn lines_are_found_like_grep() {
        let f = fixture();
        put(&f, "src/b.rs", "fn b() {}\n// fn a is above\n");
        let out = found(&f, &args(r"fn \w\(", "."), &Redactor::default());
        assert!(out.ok, "{}", out.text);
        assert_eq!(out.text, "src/b.rs:1: fn b() {}\nsrc/lib.rs:1: fn a() {}");
        let one = found(&f, &args("above", "src/b.rs"), &Redactor::default());
        assert_eq!(one.text, "src/b.rs:2: // fn a is above");
        let none = found(&f, &args("nowhere", "."), &Redactor::default());
        assert!(
            none.ok && none.text.starts_with("No matches in 3 files."),
            "{}",
            none.text
        );
        let mut loud = args("FN B", "src");
        loud.ignore_case = true;
        assert_eq!(
            found(&f, &loud, &Redactor::default()).text,
            "src/b.rs:1: fn b() {}"
        );
    }

    #[test]
    fn only_files_named_so_are_searched() {
        let f = fixture();
        put(&f, "src/b.ts", "fn b\n");
        put(&f, "src/c.rs", "fn c\n");
        let mut named = args("fn", ".");
        named.name = Some("?.rs".into());
        let out = found(&f, &named, &Redactor::default());
        assert_eq!(out.text, "src/c.rs:1: fn c");
        named.name = Some("src/*.rs".into());
        assert!(!found(&f, &named, &Redactor::default()).ok);
        named.name = Some(String::new());
        assert!(!found(&f, &named, &Redactor::default()).ok);
        assert!(wildcard("*.rs", "lib.rs") && wildcard("l?b.*", "lib.rs") && wildcard("*", ""));
        assert!(!wildcard("*.rs", "lib.ts") && !wildcard("?", "") && !wildcard("a*b", "acbx"));
        assert!(wildcard("a*b*c", "aXbYbZc") && !wildcard("a*b*c", "aXbYbZ"));
    }

    /// A search reads only what `read_file` may: nothing in `.git`, the
    /// factory or Forge's data, nothing outside, and no link is followed.
    #[test]
    fn a_search_reads_only_what_a_read_may() {
        let f = fixture();
        let base = f.root.parent().unwrap().to_path_buf();
        for at in [
            f.root.join(".git/config"),
            f.root.join("factory/forge.toml"),
            base.join("outside/secret.txt"),
            base.join("forge-data/forge.db"),
        ] {
            std::fs::write(at, "needle\n").unwrap();
        }
        std::os::unix::fs::symlink(base.join("outside/secret.txt"), f.root.join("out.txt"))
            .unwrap();
        std::os::unix::fs::symlink(base.join("outside"), f.root.join("out")).unwrap();
        std::os::unix::fs::symlink(f.root.join("src"), f.root.join("code")).unwrap();
        let out = found(&f, &args("needle", "."), &Redactor::default());
        assert!(out.text.starts_with("No matches"), "{}", out.text);
        assert!(out.text.contains("[3 links not followed]"), "{}", out.text);
        for path in [
            ".git",
            ".git/config",
            "factory",
            "../outside",
            "out",
            "out.txt",
            // A link to a folder inside, as `read_file` and `list_files`
            // refuse it.
            "code",
        ] {
            let refused = found(&f, &args("needle", path), &Redactor::default());
            assert!(!refused.ok, "{path}: {}", refused.text);
        }
    }

    /// The pattern sees the text as `read_file` shows it: no part of a
    /// secret is found, and what's shown is cut after the secret went.
    #[test]
    fn a_pattern_cant_see_a_secret() {
        let f = fixture();
        put(&f, "config.toml", "key = \"hunter2secret\"\n");
        let long = format!("{}hunter2secret\n", "x".repeat(MAX_LINE - 5));
        put(&f, "long.txt", &long);
        let secrets = Redactor::new(["hunter2secret".to_string()]);
        for pattern in ["hunter2", "hunter2secret", "h.nter", r#"= "h"#, "secret"] {
            let out = found(&f, &args(pattern, "."), &secrets);
            assert!(
                out.text.starts_with("No matches"),
                "{pattern}: {}",
                out.text
            );
        }
        let shown = found(&f, &args(r"key = .\[redacted\]", "."), &secrets);
        assert_eq!(shown.text, "config.toml:1: key = \"[redacted]\"");
        let cut = found(&f, &args("^x", "long.txt"), &secrets);
        assert!(
            cut.text.ends_with("[reda…") && !cut.text.contains("hunt"),
            "{}",
            cut.text
        );
    }

    /// Plain names in a `.gitignore`, at any depth, are skipped; lines with
    /// wildcards aren't read; one given as the path is searched.
    #[test]
    fn what_a_gitignore_names_is_skipped() {
        let f = fixture();
        put(
            &f,
            ".gitignore",
            "# built\ntarget/\n/dist\n*.log\n!keep\nsrc/gen\n",
        );
        for rel in [
            "target/debug/a.rs",
            "dist/a.js",
            "src/dist/a.js",
            "src/gen/a.rs",
            "app.log",
            "web/target",
            "web/.gitignore",
            "web/cache/a",
        ] {
            put(&f, rel, "needle\n");
        }
        put(&f, "web/.gitignore", "cache\n");
        let out = found(&f, &args("needle", "."), &Redactor::default());
        assert_eq!(
            out.text,
            "app.log:1: needle\nsrc/dist/a.js:1: needle\nweb/target:1: needle\n[skipped as a \
             .gitignore names them: `dist`, `target`, `src/gen`, `web/cache`; search one by \
             giving it as `path`]"
        );
        let inside = found(&f, &args("needle", "target"), &Redactor::default());
        assert_eq!(inside.text, "target/debug/a.rs:1: needle");
    }

    /// A `.gitignore` that leads elsewhere isn't read: what it holds would
    /// show in what's skipped.
    #[test]
    fn a_gitignore_outside_isnt_read() {
        let f = fixture();
        let base = f.root.parent().unwrap();
        std::fs::write(base.join("outside/ignore"), "src\n").unwrap();
        std::os::unix::fs::symlink(base.join("outside/ignore"), f.root.join(".gitignore")).unwrap();
        let out = found(&f, &args("fn", "."), &Redactor::default());
        assert_eq!(out.text, "src/lib.rs:1: fn a() {}\n[1 link not followed]");
    }

    /// What the walk passed may change before it's opened, so each file
    /// and `.gitignore` is opened through the workspace's checks again.
    #[test]
    fn what_the_walk_passed_is_checked_again_as_its_opened() {
        let f = fixture();
        std::fs::write(f.root.join("factory/forge.toml"), "needle\n").unwrap();
        std::fs::write(f.root.join("factory/.gitignore"), "src\n").unwrap();
        let pattern = Regex::new("needle").unwrap();
        let none = Redactor::default();
        let mut found = Found::new(&pattern, &none, LIMITS);
        found.file(&f.ws, "factory/forge.toml");
        assert_eq!((found.lines.len(), found.unreadable), (0, 1));
        let rules = with_gitignore(&f.ws, &f.root.join("factory"), &Rc::new(Vec::new()));
        assert!(rules.is_empty(), "{rules:?}");
    }

    #[test]
    fn a_search_is_bounded() {
        let f = fixture();
        put(&f, "many.txt", &"hit\n".repeat(MAX_MATCHES + 5));
        let big = vec![b'a'; usize::try_from(MAX_FILE).unwrap() + 1];
        std::fs::write(f.root.join("big.txt"), big).unwrap();
        std::fs::write(f.root.join("blob.bin"), [0xff, 0xfe, b'h', b'i', b't']).unwrap();
        let out = found(&f, &args("hit|a", "."), &Redactor::default());
        assert_eq!(
            out.text
                .lines()
                .filter(|l| l.starts_with("many.txt:"))
                .count(),
            MAX_MATCHES
        );
        for note in [
            "[only the first 100 matching lines are shown",
            "[1 file over 1 MB not searched]",
            "[1 file that aren't text not searched]",
        ] {
            assert!(out.text.contains(note), "{note}: {}", out.text);
        }
    }

    /// A search stops at each of its limits and says so: files read,
    /// bytes read, and entries looked at, skipped ones too, so a huge
    /// folder of files that don't match `name` holds it no longer.
    #[test]
    fn a_search_stops_at_its_limits() {
        let f = fixture();
        for n in 0..6 {
            put(&f, &format!("many/{n}.txt"), "hit\n");
        }
        let pattern = Regex::new("hit").unwrap();
        let none = Redactor::default();
        let walk = |limits: Limits, name: Option<&str>| {
            let mut found = Found::new(&pattern, &none, limits);
            found.walk(&f.ws, f.root.join("many"), Rc::new(Vec::new()), name);
            (found.lines.len(), found.stopped, found.seen, found.said())
        };
        let (lines, stopped, _, said) = walk(Limits { files: 2, ..LIMITS }, None);
        assert_eq!((lines, stopped), (2, true));
        assert!(
            said.contains("[the search stopped after 2 files and 6 entries"),
            "{said}"
        );
        let (lines, stopped, ..) = walk(Limits { bytes: 9, ..LIMITS }, None);
        assert_eq!((lines, stopped), (3, true));
        // Too many entries in one folder: it isn't listed whole.
        let (lines, stopped, seen, _) = walk(Limits { seen: 5, ..LIMITS }, Some("*.zzz"));
        assert_eq!((lines, stopped, seen), (0, true, 0));
        let (lines, stopped, seen, _) = walk(LIMITS, None);
        assert_eq!((lines, stopped, seen), (6, false, 6));
    }

    /// What a `.gitignore` names is listed by its first few names, however
    /// many there are.
    #[test]
    fn skipped_names_are_counted_not_kept() {
        let f = fixture();
        let names: Vec<String> = (0..9).map(|n| format!("gen{n}")).collect();
        put(&f, ".gitignore", &names.join("\n"));
        for name in &names {
            put(&f, &format!("{name}/a.txt"), "hit\n");
        }
        let pattern = Regex::new("hit").unwrap();
        let none = Redactor::default();
        let mut found = Found::new(&pattern, &none, LIMITS);
        found.walk(&f.ws, f.root.clone(), Rc::new(Vec::new()), None);
        assert_eq!((found.ignored.len(), found.ignored_all), (MAX_LISTED, 9));
        assert!(found.said().contains("`gen4`, 4 more;"), "{}", found.said());
    }

    /// Searching a folder, the `.gitignore`s above it count too.
    #[test]
    fn a_gitignore_above_the_folder_counts() {
        let f = fixture();
        put(&f, ".gitignore", "node_modules\n/web/dist\n");
        put(&f, "web/node_modules/a.js", "hit\n");
        put(&f, "web/dist/a.js", "hit\n");
        put(&f, "web/src/a.js", "hit\n");
        let out = found(&f, &args("hit", "web"), &Redactor::default());
        assert!(
            out.text.starts_with("web/src/a.js:1: hit\n[skipped"),
            "{}",
            out.text
        );
        assert!(
            out.text.contains("`web/dist`, `web/node_modules`"),
            "{}",
            out.text
        );
        // One named itself is searched.
        let named = found(&f, &args("hit", "web/node_modules"), &Redactor::default());
        assert_eq!(named.text, "web/node_modules/a.js:1: hit");
    }

    #[test]
    fn a_pattern_must_be_one_forge_can_use() {
        let f = fixture();
        for pattern in ["", "(unclosed", r"\w{1000}{1000}"] {
            let refused = found(&f, &args(pattern, "."), &Redactor::default());
            assert!(!refused.ok, "{pattern}: {}", refused.text);
        }
    }

    #[test]
    fn rules_are_read_from_plain_lines_only() {
        let base = Path::new("/p");
        for line in [
            "", "# x", "!x", "*.log", "a/**", "a?", "[ab]", "\\#x", "/", "a//b", "../x",
        ] {
            assert!(Ignore::read(base, line).is_none(), "{line}");
        }
        let anywhere = Ignore::read(base, "target/  ").expect("a rule");
        assert!(anywhere.covers(Path::new("/p/a/target"), true));
        assert!(!anywhere.covers(Path::new("/p/a/target"), false));
        let at = Ignore::read(base, "/dist").expect("a rule");
        assert!(at.covers(Path::new("/p/dist"), false) && !at.covers(Path::new("/p/a/dist"), true));
        let deep = Ignore::read(base, "src/gen").expect("a rule");
        assert!(deep.covers(Path::new("/p/src/gen"), true));
        assert!(!deep.covers(Path::new("/p/x/src/gen"), true));
    }
}
