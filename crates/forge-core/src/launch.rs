//! First launch (spec §13.1, ADR 22): what Forge reads in your repo, with
//! your OK, and the starter bots it suggests from that and from what you
//! say the bots should help with.
//!
//! Forge's own rules, not a model's: nothing leaves the Mac and nothing is
//! spent before you have a team. The read is bounded ([`Bounds`]): names
//! and a few known files, never through a link, never past a depth, a count
//! or a size.

use crate::config::{FilePerms, GitPerms, PermissionsSection};
use crate::permissions::Mode;
use crate::starter;
use crate::template::unfit;
use std::collections::VecDeque;
use std::io;
use std::path::Path;

/// How much of a folder [`read`] looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// Folders below the top it goes into.
    pub depth: usize,
    /// Names it looks at, files and folders, in all.
    pub entries: usize,
    /// The most of a file it reads; a bigger one is only named.
    pub bytes: u64,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            depth: 4,
            entries: 5000,
            bytes: 256 << 10,
        }
    }
}

/// Folders a repo's tools fill, not its people: never gone into.
const SKIPPED: &[&str] = &[
    "node_modules",
    "target",
    "vendor",
    "dist",
    "build",
    "out",
    "venv",
    "__pycache__",
];

/// The kinds of project Forge knows by their files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Rust,
    TypeScript,
    JavaScript,
    Python,
    Go,
    Ruby,
    Java,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::TypeScript => "TypeScript",
            Self::JavaScript => "JavaScript",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::Ruby => "Ruby",
            Self::Java => "Java",
        }
    }
}

/// A project found by its manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub kind: Kind,
    /// Its folder from the top, `""` for the top itself.
    pub at: String,
    /// A web app, by what it depends on.
    pub web: bool,
    /// How its tests run, if its files say.
    pub tests: Option<&'static str>,
}

/// What [`read`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Repo {
    pub projects: Vec<Project>,
    /// Where CI runs.
    pub ci: Option<&'static str>,
    pub signs: Signs,
    /// Files looked at.
    pub files: usize,
    /// It stopped at the bounds before it had seen everything.
    pub more: bool,
}

/// What a repo's files point to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Signs {
    /// Files that deploy it somewhere (a Dockerfile, `fly.toml`).
    pub deploys: bool,
    /// Files that draw screens (HTML, CSS, components).
    pub screens: bool,
    /// Tests, by their files or folders.
    pub tests: bool,
}

/// The most projects said.
const MOST_PROJECTS: usize = 8;

/// A folder's names, each a file or a folder; never a link.
type Names = Vec<(String, std::fs::FileType)>;

/// What the folder `top` holds, read within `bounds`.
pub fn read(top: &Path, bounds: Bounds) -> io::Result<Repo> {
    let mut repo = Repo::default();
    let mut left = bounds.entries;
    let mut folders = VecDeque::from([(top.to_path_buf(), String::new(), 0usize)]);
    while let Some((dir, at, depth)) = folders.pop_front() {
        let (names, cut) = listed(&dir, &mut left)?;
        repo.more = cut;
        for (name, kind) in &names {
            if !kind.is_dir() {
                repo.file(&dir, &at, name, &names, bounds.bytes);
                continue;
            }
            repo.folder(&dir, name);
            let skipped = name.starts_with('.') || SKIPPED.contains(&name.as_str());
            if depth < bounds.depth && !skipped {
                folders.push_back((dir.join(name), format!("{at}{name}/"), depth + 1));
            }
        }
        if repo.more {
            break;
        }
    }
    Ok(repo)
}

/// The names in `dir`, in order, no more than `left` (counted down), and
/// whether there were more; links left out, since one may lead anywhere.
fn listed(dir: &Path, left: &mut usize) -> io::Result<(Names, bool)> {
    let mut names = Names::new();
    let mut cut = false;
    for entry in std::fs::read_dir(dir)? {
        if *left == 0 {
            cut = true;
            break;
        }
        *left -= 1;
        let entry = entry?;
        let kind = entry.file_type()?;
        if !kind.is_symlink() {
            names.push((entry.file_name().to_string_lossy().into_owned(), kind));
        }
    }
    // In the order of their names, so the same repo is said the same way.
    names.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((names, cut))
}

impl Repo {
    /// What the folder `name` in `dir` says.
    fn folder(&mut self, dir: &Path, name: &str) {
        match name {
            ".github" if dir.join(".github/workflows").is_dir() => {
                self.ci.get_or_insert("GitHub Actions");
            }
            ".circleci" => {
                self.ci.get_or_insert("CircleCI");
            }
            "tests" | "test" | "spec" | "__tests__" | "e2e" => self.signs.tests = true,
            _ => {}
        }
    }

    /// What the file `name` in `dir` (`at` from the top) says, among
    /// `names`; a file of no more than `most` bytes is read.
    fn file(&mut self, dir: &Path, at: &str, name: &str, names: &Names, most: u64) {
        self.files += 1;
        let has = |n: &str| names.iter().any(|(m, _)| m == n);
        let text = || small(&dir.join(name), most);
        let project = |kind, tests| Project {
            kind,
            at: at.to_string(),
            web: false,
            tests,
        };
        let found = match name {
            "Cargo.toml" => Some(project(Kind::Rust, Some("cargo test"))),
            "package.json" => Some(node(&text(), has("tsconfig.json"), at)),
            "pyproject.toml" | "requirements.txt" | "setup.py" => {
                let pytest = has("pytest.ini") || has("conftest.py") || text().contains("pytest");
                Some(project(Kind::Python, pytest.then_some("pytest")))
            }
            "go.mod" => Some(project(Kind::Go, Some("go test"))),
            "Gemfile" => Some(project(
                Kind::Ruby,
                text().contains("rspec").then_some("RSpec"),
            )),
            "pom.xml" | "build.gradle" | "build.gradle.kts" => Some(project(Kind::Java, None)),
            ".gitlab-ci.yml" => {
                self.ci.get_or_insert("GitLab CI");
                None
            }
            "Dockerfile" | "docker-compose.yml" | "compose.yaml" | "fly.toml" | "vercel.json"
            | "netlify.toml" | "render.yaml" | "Procfile" | "app.yaml" | "serverless.yml" => {
                self.signs.deploys = true;
                None
            }
            _ => None,
        };
        let lower = name.to_ascii_lowercase();
        let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
        self.signs.screens |= matches!(
            ext,
            "html" | "css" | "scss" | "tsx" | "jsx" | "vue" | "svelte"
        );
        self.signs.tests |= lower.contains(".test.")
            || lower.contains(".spec.")
            || lower.ends_with("_test.go")
            || (lower.starts_with("test_") && ext == "py");
        if let Some(p) = found {
            let same = self
                .projects
                .iter()
                .any(|q| q.at == p.at && q.kind == p.kind);
            if !same && self.projects.len() < MOST_PROJECTS {
                self.signs.tests |= p.tests.is_some();
                self.signs.screens |= p.web;
                self.projects.push(p);
            }
        }
    }
}

/// A JavaScript or TypeScript project, by its `package.json`.
fn node(text: &str, tsconfig: bool, at: &str) -> Project {
    let dep = |name: &str| text.contains(&format!("\"{name}\""));
    let kind = if tsconfig || dep("typescript") {
        Kind::TypeScript
    } else {
        Kind::JavaScript
    };
    let web = [
        "react",
        "vue",
        "svelte",
        "next",
        "@angular/core",
        "solid-js",
        "vite",
    ]
    .iter()
    .any(|d| dep(d));
    let tests = if dep("@playwright/test") {
        Some("Playwright tests")
    } else if dep("vitest") {
        Some("Vitest")
    } else if dep("jest") {
        Some("Jest")
    } else if dep("test") {
        Some("npm test")
    } else {
        None
    };
    Project {
        kind,
        at: at.to_string(),
        web,
        tests,
    }
}

/// The file at `path` if it's no bigger than `most`; empty otherwise.
fn small(path: &Path, most: u64) -> String {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() <= most => {
            std::fs::read_to_string(path).unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// What Forge says it read, in a sentence.
///
/// "a Rust project in api/ with cargo test, and CI on GitHub Actions". A
/// folder's name is the repo's words, not Forge's: shown with what a
/// screen wouldn't show as it is escaped, and cut short.
pub fn said(repo: &Repo) -> String {
    let mut parts: Vec<String> = repo
        .projects
        .iter()
        .map(|p| {
            let what = if p.web { "web app" } else { "project" };
            let at = if p.at.is_empty() {
                String::new()
            } else {
                format!(" in {}", shown(&p.at))
            };
            let tests = p.tests.map(|t| format!(" with {t}")).unwrap_or_default();
            format!("a {} {what}{at}{tests}", p.kind.name())
        })
        .collect();
    if parts.is_empty() {
        parts.push("no code I know by its files".into());
    }
    if let Some(ci) = repo.ci {
        parts.push(format!("CI on {ci}"));
    }
    let mut out = match parts.as_slice() {
        [one] => one.clone(),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
        [] => String::new(),
    };
    if repo.more {
        out.push_str(" (I stopped before the end: it's big)");
    }
    out
}

/// The most of a folder's name said.
const MOST_SHOWN: usize = 40;

/// The repo's `name`, as Forge says it: [`escaped`], and cut short.
pub fn shown(name: &str) -> String {
    escaped(name, MOST_SHOWN)
}

/// `text` as Forge says it, at most `most` characters of it: what a
/// screen wouldn't show as it is escaped.
pub fn escaped(text: &str, most: usize) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i == most {
            out.push('…');
            break;
        }
        if unfit(c).is_some() || c.is_whitespace() && c != ' ' {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// A starter bot, ticked or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub bot: &'static str,
    /// Why it starts unticked; `None` if it starts ticked.
    pub why: Option<&'static str>,
}

/// The files that point a bot's way, or the words in your answer that do:
/// a word as it is, one ending in `*` as the start of one, a phrase as it
/// is anywhere.
struct Rule {
    bot: &'static str,
    repo: fn(&Repo) -> bool,
    words: &'static [&'static str],
    why: &'static str,
}

/// Bots not in here are always ticked.
const RULES: &[Rule] = &[
    Rule {
        bot: "designer",
        repo: |r| r.signs.screens,
        words: &[
            "design*",
            "screen*",
            "ui",
            "ux",
            "page*",
            "mock*",
            "frontend*",
        ],
        why: "no screens found in the repo",
    },
    Rule {
        bot: "qa",
        repo: |r| r.signs.tests,
        words: &["test*", "qa", "quality", "bug*", "regression*"],
        why: "no tests found in the repo",
    },
    Rule {
        bot: "ops",
        repo: |r| r.signs.deploys,
        words: &[
            "production",
            "prod",
            "deploy*",
            "monitor*",
            "error*",
            "uptime",
            "incident*",
            "outage*",
        ],
        why: "nothing in the repo deploys it yet",
    },
    Rule {
        bot: "architect",
        repo: |r| r.files >= 2000,
        words: &[
            "architect*",
            "structure",
            "refactor*",
            "design system",
            "module*",
        ],
        why: "add later if the codebase grows",
    },
];

/// The starter's bots, in order, each ticked or not: by what the repo
/// holds (`None` if it wasn't read) and what you said the bots should help
/// with.
pub fn suggest(repo: Option<&Repo>, answer: &str) -> Vec<Suggestion> {
    let answer = answer.to_lowercase();
    let words: Vec<&str> = answer
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let asked = |keys: &[&str]| {
        keys.iter().any(|k| match k.strip_suffix('*') {
            _ if k.contains(' ') => answer.contains(k),
            Some(start) => words.iter().any(|w| w.starts_with(start)),
            None => words.contains(k),
        })
    };
    starter::BOTS
        .iter()
        .map(|&bot| {
            let rule = RULES.iter().find(|r| r.bot == bot);
            let why = rule.and_then(|r| {
                let wanted = repo.is_some_and(|repo| (r.repo)(repo)) || asked(r.words);
                (!wanted).then_some(r.why)
            });
            Suggestion { bot, why }
        })
        .collect()
}

/// A bot's main permissions in words: "edits files, commits, asks before
/// pushing".
pub fn summary(p: &PermissionsSection) -> String {
    let FilePerms { read, write, .. } = p.files;
    let GitPerms {
        write: commit,
        push,
        ..
    } = p.git;
    let mut out = Vec::new();
    match (write, read) {
        (Mode::Always, _) => out.push("edits files"),
        (Mode::Ask, _) => out.push("asks before it edits files"),
        (Mode::Never, Mode::Never) => {}
        (Mode::Never, _) => out.push("reads files only"),
    }
    match commit {
        Mode::Always => out.push("commits on its branch"),
        Mode::Ask => out.push("asks before it commits"),
        Mode::Never => {}
    }
    match push {
        Mode::Always => out.push("pushes"),
        Mode::Ask if commit != Mode::Never => out.push("asks before it pushes"),
        _ => {}
    }
    let always = |mode| mode == Some(Mode::Always);
    if always(p.board.create_card) {
        out.push(if always(p.board.move_card) && always(p.board.edit_card) {
            "makes and changes cards"
        } else {
            "makes cards"
        });
    }
    if p.commands.is_empty() {
        out.push("asks before commands");
    }
    out.join(", ")
}

#[cfg(test)]
mod tests;
