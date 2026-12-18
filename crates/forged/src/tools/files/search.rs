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
//! search.

mod gitignore;

use super::{check_read, read_all};
use crate::tools::{Outcome, SearchArgs};
use crate::workspace::Workspace;
use forge_core::redact::Redactor;
use gitignore::Rules;
use regex::{Regex, RegexBuilder};
use serde_json::json;
use std::fmt::Write as _;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
    time: Duration::from_secs(15),
};
/// The largest compiled pattern, in bytes. A pattern's work on a line
/// grows with its size; this is room for the patterns people write.
const MAX_PATTERN: usize = 256 * 1024;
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

/// Whether a search could go ahead, so one refused anyway is never asked
/// about: what it looks for, and where.
pub fn check(ws: &Workspace, args: &SearchArgs) -> Result<(), String> {
    Query::new(args)?;
    check_read(ws, &args.path)
}

/// Search the file or folder at `args.path`.
pub fn run(ws: &Workspace, args: &SearchArgs, secrets: &Redactor) -> Outcome {
    let query = match Query::new(args) {
        Ok(query) => query,
        Err(why) => return Outcome::refused(why),
    };
    let (file, real) = match ws.open_read(&args.path) {
        Ok(opened) => opened,
        Err(e) => return Outcome::refused(format!("{e}.")),
    };
    let mut found = Found::new(&query, secrets, LIMITS);
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        drop(file);
        let rules = Rules::above(ws, &real, &mut found.read);
        found.walk(ws, real, rules);
    } else {
        let searched = found.file(ws, &file, &real);
        found.skipped.add(searched);
    }
    Outcome::done(found.said(), None)
}

/// What a search looks for: lines that match its pattern, in files whose
/// names match its name.
#[derive(Debug)]
struct Query {
    pattern: Regex,
    name: Option<Regex>,
}

impl Query {
    fn new(args: &SearchArgs) -> Result<Self, String> {
        if args.pattern.is_empty() {
            return Err("`pattern` is empty; give the text or regular expression to find.".into());
        }
        let pattern = RegexBuilder::new(&args.pattern)
            .case_insensitive(args.ignore_case)
            .size_limit(MAX_PATTERN)
            .build()
            .map_err(|e| format!("`pattern` isn't a regular expression Forge can use: {e}"))?;
        let name = args.name.as_deref().map(glob).transpose()?;
        Ok(Self { pattern, name })
    }

    /// Whether the file at `path` is one to search.
    fn names(&self, path: &Path) -> bool {
        self.name.as_ref().is_none_or(|name| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| name.is_match(n))
        })
    }
}

/// A file name with `*` for any run of characters and `?` for any one, as
/// a pattern that matches whole names.
fn glob(name: &str) -> Result<Regex, String> {
    if name.is_empty() || name.contains('/') {
        return Err(
            "`name` matches file names only, such as `*.rs`; give a folder as `path`.".into(),
        );
    }
    let mut pattern = String::from("(?s)^");
    for c in name.chars() {
        match c {
            '*' => pattern.push_str(".*"),
            '?' => pattern.push('.'),
            c => pattern.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
        }
    }
    pattern.push('$');
    RegexBuilder::new(&pattern)
        .size_limit(MAX_PATTERN)
        .build()
        .map_err(|e| format!("`name` isn't one Forge can use: {e}"))
}

/// How far one search goes: no folder, however large or deep, holds
/// forged's thread for long or fills its memory.
#[derive(Debug, Clone, Copy)]
struct Limits {
    /// Files read, `.gitignore`s too.
    files: usize,
    /// Bytes read.
    bytes: u64,
    /// Entries looked at: every file, folder and link a listing gives,
    /// skipped or not.
    seen: usize,
    /// How long it goes on, whatever its pattern, files or secrets make
    /// slow. Its thread can't be stopped.
    time: Duration,
}

/// What a search read.
#[derive(Debug, Default, Clone, Copy)]
struct Reads {
    files: usize,
    bytes: u64,
}

/// Why a search ended before it looked at everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// More lines matched than are shown.
    Matches,
    /// It reached one of its [`Limits`].
    Limit,
}

/// Why a file or folder wasn't searched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Skip {
    Large,
    NotText,
    Unreadable,
    Link,
}

/// What a search passed over.
#[derive(Debug, Default)]
struct Skipped {
    large: usize,
    not_text: usize,
    unreadable: usize,
    links: usize,
    /// What a `.gitignore` named: the first few, and how many in all.
    ignored: Vec<String>,
    ignored_all: usize,
}

impl Skipped {
    fn add(&mut self, searched: Result<(), Skip>) {
        match searched {
            Ok(()) => {}
            Err(Skip::Large) => self.large += 1,
            Err(Skip::NotText) => self.not_text += 1,
            Err(Skip::Unreadable) => self.unreadable += 1,
            Err(Skip::Link) => self.links += 1,
        }
    }

    fn ignore(&mut self, shown: String) {
        if self.ignored.len() < MAX_LISTED {
            self.ignored.push(shown);
        }
        self.ignored_all += 1;
    }

    /// The notes on what was passed over, each in brackets on its line.
    fn said(&self) -> String {
        let mut not = Vec::new();
        if self.large > 0 {
            not.push(format!(
                "{} over {} MB",
                files(self.large),
                MAX_FILE / (1024 * 1024)
            ));
        }
        if self.not_text > 0 {
            let are = if self.not_text == 1 {
                "isn't"
            } else {
                "aren't"
            };
            not.push(format!("{} that {are} text", files(self.not_text)));
        }
        if self.unreadable > 0 {
            not.push(format!("{} that can't be read", self.unreadable));
        }
        if self.links > 0 {
            let s = if self.links == 1 { "" } else { "s" };
            not.push(format!("{} link{s}", self.links));
        }
        let mut text = String::new();
        if !not.is_empty() {
            let _ = write!(text, "\n[not searched: {}]", not.join(", "));
        }
        if !self.ignored.is_empty() {
            let mut listed: Vec<String> = self.ignored.iter().map(|p| format!("`{p}`")).collect();
            if self.ignored_all > self.ignored.len() {
                listed.push(format!("{} more", self.ignored_all - self.ignored.len()));
            }
            let _ = write!(
                text,
                "\n[skipped as a .gitignore names them: {}; search one by giving it as `path`]",
                listed.join(", ")
            );
        }
        text
    }
}

/// What a search found and passed over.
struct Found<'a> {
    query: &'a Query,
    secrets: &'a Redactor,
    limits: Limits,
    started: Instant,
    lines: Vec<String>,
    /// Files searched.
    files: usize,
    read: Reads,
    seen: usize,
    stop: Option<Stop>,
    skipped: Skipped,
}

impl<'a> Found<'a> {
    fn new(query: &'a Query, secrets: &'a Redactor, limits: Limits) -> Self {
        Self {
            query,
            secrets,
            limits,
            started: Instant::now(),
            lines: Vec::new(),
            files: 0,
            read: Reads::default(),
            seen: 0,
            stop: None,
            skipped: Skipped::default(),
        }
    }

    /// Every file below `top`, a folder's files before its folders, each
    /// in name order, with `rules` from the `.gitignore`s above it.
    fn walk(&mut self, ws: &Workspace, top: PathBuf, rules: Rules) {
        let mut folders = vec![(top, rules)];
        while let Some((dir, inherited)) = folders.pop() {
            if self.stops() {
                return;
            }
            let rules = inherited.within(ws, &dir, &mut self.read);
            let Ok(listing) = std::fs::read_dir(&dir) else {
                self.skipped.add(Err(Skip::Unreadable));
                continue;
            };
            // A listing past what's left of the limit isn't held at all.
            let room = self.limits.seen.saturating_sub(self.seen);
            let mut paths: Vec<PathBuf> = listing
                .filter_map(|e| e.ok().map(|e| e.path()))
                .take(room.saturating_add(1))
                .collect();
            if paths.len() > room {
                self.stop = Some(Stop::Limit);
                return;
            }
            self.seen += paths.len();
            paths.sort();
            let mut below = Vec::new();
            for path in paths {
                if self.stops() {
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
                    self.skipped.add(Err(Skip::Link));
                } else if rules.cover(&path, meta.is_dir()) {
                    self.skipped.ignore(ws.relative(&path));
                } else if meta.is_dir() {
                    below.push(path);
                } else if meta.is_file() && self.query.names(&path) {
                    self.open(ws, &ws.relative(&path));
                }
            }
            folders.extend(below.into_iter().rev().map(|d| (d, rules.clone())));
        }
    }

    /// Search a file the walk passed, opened through the workspace's checks
    /// again, as it may have changed since.
    fn open(&mut self, ws: &Workspace, shown: &str) {
        let searched = match ws.open_read(shown) {
            Ok((file, real)) => self.file(ws, &file, &real),
            Err(_refused) => Err(Skip::Unreadable),
        };
        self.skipped.add(searched);
    }

    /// Search one file, opened as `read_file` opens it.
    fn file(&mut self, ws: &Workspace, file: &File, real: &Path) -> Result<(), Skip> {
        if self.full() {
            return Ok(());
        }
        if file.metadata().is_ok_and(|m| m.len() > MAX_FILE) {
            return Err(Skip::Large);
        }
        let shown = ws.relative(real);
        let bytes = read_all(file, &shown).map_err(|_unreadable| Skip::Unreadable)?;
        self.files += 1;
        self.read.files += 1;
        self.read.bytes += bytes.len() as u64;
        let text = std::str::from_utf8(&bytes).map_err(|_not_text| Skip::NotText)?;
        // As `read_file` shows it: what the pattern sees holds no secret.
        let seen = self.secrets.redact(text);
        for (at, line) in seen.lines().enumerate() {
            if self.late() {
                return Ok(());
            }
            if !self.query.pattern.is_match(line) {
                continue;
            }
            if self.lines.len() == MAX_MATCHES {
                self.stop = Some(Stop::Matches);
                return Ok(());
            }
            self.lines
                .push(format!("{shown}:{}: {}", at + 1, cut(line)));
        }
        Ok(())
    }

    /// Whether the search stops here: it found enough, or went as far as
    /// its [`Limits`] let it in files, bytes or time.
    fn stops(&mut self) -> bool {
        self.full() || self.late()
    }

    /// Whether it found enough, or read as much as its [`Limits`] let it.
    fn full(&mut self) -> bool {
        if self.read.files >= self.limits.files || self.read.bytes >= self.limits.bytes {
            self.stop.get_or_insert(Stop::Limit);
        }
        self.stop.is_some()
    }

    /// Whether its time is up: asked between lines too, as one file's can
    /// take long.
    fn late(&mut self) -> bool {
        if self.started.elapsed() >= self.limits.time {
            self.stop.get_or_insert(Stop::Limit);
        }
        self.stop.is_some()
    }

    /// What the bot is told: the lines, then what was passed over.
    fn said(&self) -> String {
        let mut text = if self.lines.is_empty() {
            format!("No matches in {}.", files(self.files))
        } else {
            self.lines.join("\n")
        };
        let _ = match self.stop {
            Some(Stop::Matches) => write!(
                text,
                "\n[only the first {MAX_MATCHES} matching lines are shown; narrow the search \
                 with `path`, `name` or a longer pattern]"
            ),
            Some(Stop::Limit) => write!(
                text,
                "\n[the search stopped at its limits, after {} searched; search a smaller \
                 folder]",
                files(self.files)
            ),
            None => Ok(()),
        };
        text + &self.skipped.said()
    }
}

fn files(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

/// A line cut to [`MAX_LINE`] characters. It's cut after secrets are
/// removed, so no part of one is left at the cut.
fn cut(line: &str) -> String {
    match line.char_indices().nth(MAX_LINE) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::files::tests::{Fixture, fixture};
    use forge_testkit::write;

    fn args(pattern: &str, path: &str) -> SearchArgs {
        SearchArgs {
            pattern: pattern.into(),
            path: path.into(),
            name: None,
            ignore_case: false,
        }
    }

    fn found(f: &Fixture, args: &SearchArgs, secrets: &Redactor) -> Outcome {
        let out = run(&f.ws, args, secrets);
        // A search reads no file for the stale-write check.
        assert_eq!(out.change, None);
        out
    }

    /// What a search of `top` with `query` found, `limits` aside.
    fn walked(
        f: &Fixture,
        query: &Query,
        top: &str,
        limits: Limits,
    ) -> (usize, Option<Stop>, usize, String, Skipped) {
        let none = Redactor::default();
        let mut found = Found::new(query, &none, limits);
        found.walk(&f.ws, f.root.join(top), Rules::default());
        let said = found.said();
        (
            found.lines.len(),
            found.stop,
            found.seen,
            said,
            found.skipped,
        )
    }

    #[test]
    fn lines_are_found_like_grep() {
        let f = fixture();
        write(&f.root, "src/b.rs", "fn b() {}\n// fn a is above\n");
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
        write(&f.root, "src/b.ts", "fn b\n");
        write(&f.root, "src/c.rs", "fn c\n");
        let mut named = args("fn", ".");
        named.name = Some("?.rs".into());
        let out = found(&f, &named, &Redactor::default());
        assert_eq!(out.text, "src/c.rs:1: fn c");
        // A name is a file's name, refused before it's asked about.
        for name in ["src/*.rs", ""] {
            named.name = Some(name.into());
            assert!(!found(&f, &named, &Redactor::default()).ok, "{name}");
            assert!(check(&f.ws, &named).is_err(), "{name}");
        }
        let matches = |name: &str, file: &str| glob(name).unwrap().is_match(file);
        assert!(matches("*.rs", "lib.rs") && matches("l?b.*", "lib.rs") && matches("*", ""));
        assert!(!matches("*.rs", "lib.ts") && !matches("?", "") && !matches("a*b", "acbx"));
        assert!(matches("a*b*c", "aXbYbZc") && !matches("a*b*c", "aXbYbZ"));
        // A name too large to use is refused.
        let huge = glob(&"?".repeat(10_000)).unwrap_err();
        assert!(huge.starts_with("`name` isn't one Forge can use"), "{huge}");
        // Only `*` and `?` are wildcards.
        assert!(matches("a.b(1)+", "a.b(1)+") && !matches("a.b", "axb") && !matches("x", "xx"));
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
        assert!(out.text.contains("[not searched: 3 links]"), "{}", out.text);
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
        write(&f.root, "config.toml", "key = \"hunter2secret\"\n");
        let long = format!("{}hunter2secret\n", "x".repeat(MAX_LINE - 5));
        write(&f.root, "long.txt", &long);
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
        write(
            &f.root,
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
            write(&f.root, rel, "needle\n");
        }
        write(&f.root, "web/.gitignore", "cache\n");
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
        assert_eq!(out.text, "src/lib.rs:1: fn a() {}\n[not searched: 1 link]");
    }

    /// What the walk passed may change before it's opened, so each file
    /// and `.gitignore` is opened through the workspace's checks again.
    #[test]
    fn what_the_walk_passed_is_checked_again_as_its_opened() {
        let f = fixture();
        std::fs::write(f.root.join("factory/forge.toml"), "needle\n").unwrap();
        std::fs::write(f.root.join("factory/.gitignore"), "src\n").unwrap();
        let query = Query::new(&args("needle", ".")).unwrap();
        let none = Redactor::default();
        let mut found = Found::new(&query, &none, LIMITS);
        found.open(&f.ws, "factory/forge.toml");
        assert_eq!((found.lines.len(), found.skipped.unreadable), (0, 1));
        let rules = Rules::default().within(&f.ws, &f.root.join("factory"), &mut Reads::default());
        assert!(rules.is_empty(), "{rules:?}");
    }

    #[test]
    fn a_search_is_bounded() {
        let f = fixture();
        write(&f.root, "many.txt", &"hit\n".repeat(MAX_MATCHES + 5));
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
            "[not searched: 1 file over 1 MB, 1 file that isn't text]",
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
            write(&f.root, &format!("many/{n}.txt"), "hit\n");
        }
        let hit = Query::new(&args("hit", ".")).unwrap();
        let (lines, stop, _, said, _) = walked(&f, &hit, "many", Limits { files: 2, ..LIMITS });
        assert_eq!((lines, stop), (2, Some(Stop::Limit)));
        assert!(
            said.ends_with(
                "[the search stopped at its limits, after 2 files searched; search a \
                            smaller folder]"
            ),
            "{said}"
        );
        let (lines, stop, ..) = walked(&f, &hit, "many", Limits { bytes: 9, ..LIMITS });
        assert_eq!((lines, stop), (3, Some(Stop::Limit)));
        // Too many entries in one folder: it isn't listed whole.
        let none = Query::new(&SearchArgs {
            name: Some("*.zzz".into()),
            ..args("hit", ".")
        })
        .unwrap();
        let (lines, stop, seen, ..) = walked(&f, &none, "many", Limits { seen: 5, ..LIMITS });
        assert_eq!((lines, stop, seen), (0, Some(Stop::Limit), 0));
        let (lines, stop, seen, ..) = walked(&f, &hit, "many", LIMITS);
        assert_eq!((lines, stop, seen), (6, None, 6));
        // However slow its pattern, files or secrets make it.
        let (lines, stop, ..) = walked(
            &f,
            &hit,
            "many",
            Limits {
                time: Duration::ZERO,
                ..LIMITS
            },
        );
        assert_eq!((lines, stop), (0, Some(Stop::Limit)));
        // Between one file's lines too.
        let none = Redactor::default();
        let mut found = Found::new(
            &hit,
            &none,
            Limits {
                time: Duration::ZERO,
                ..LIMITS
            },
        );
        found.open(&f.ws, "many/0.txt");
        assert_eq!(
            (found.lines.len(), found.files, found.stop),
            (0, 1, Some(Stop::Limit))
        );
    }

    /// A `.gitignore` is read like any file the search reads, and counts
    /// against its limits.
    #[test]
    fn what_a_gitignore_reads_counts_against_the_limits() {
        let f = fixture();
        write(&f.root, "fenced/.gitignore", "build\n");
        write(&f.root, "fenced/a.txt", "hit\n");
        // Not searched itself: it's read for its rules only.
        let hit = Query::new(&SearchArgs {
            name: Some("*.txt".into()),
            ..args("hit", ".")
        })
        .unwrap();
        for limits in [Limits { files: 1, ..LIMITS }, Limits { bytes: 6, ..LIMITS }] {
            let (lines, stop, ..) = walked(&f, &hit, "fenced", limits);
            assert_eq!((lines, stop), (0, Some(Stop::Limit)), "{limits:?}");
        }
        let (lines, stop, ..) = walked(&f, &hit, "fenced", Limits { files: 2, ..LIMITS });
        assert_eq!((lines, stop), (1, None));
    }

    /// What a `.gitignore` names is listed by its first few names, however
    /// many there are.
    #[test]
    fn skipped_names_are_counted_not_kept() {
        let f = fixture();
        let names: Vec<String> = (0..9).map(|n| format!("gen{n}")).collect();
        write(&f.root, ".gitignore", &names.join("\n"));
        for name in &names {
            write(&f.root, &format!("{name}/a.txt"), "hit\n");
        }
        let hit = Query::new(&args("hit", ".")).unwrap();
        let (.., said, skipped) = walked(&f, &hit, ".", LIMITS);
        assert_eq!(
            (skipped.ignored.len(), skipped.ignored_all),
            (MAX_LISTED, 9)
        );
        assert!(said.contains("`gen4`, 4 more;"), "{said}");
    }

    /// Searching a folder, the `.gitignore`s above it count too.
    #[test]
    fn a_gitignore_above_the_folder_counts() {
        let f = fixture();
        write(&f.root, ".gitignore", "node_modules\n/web/dist\n");
        write(&f.root, "web/node_modules/a.js", "hit\n");
        write(&f.root, "web/dist/a.js", "hit\n");
        write(&f.root, "web/src/a.js", "hit\n");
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
        // The last compiles to over 256 KB, and took 12 s on a 1 MB line.
        for pattern in [
            "",
            "(unclosed",
            r"\w{1000}{1000}",
            "(?:[ab]{0,30}a[ab]{15}){1,100}[^ab]",
        ] {
            let refused = found(&f, &args(pattern, "."), &Redactor::default());
            assert!(!refused.ok, "{pattern}: {}", refused.text);
            // Refused before it's asked about.
            assert!(check(&f.ws, &args(pattern, ".")).is_err(), "{pattern}");
        }
    }
}
