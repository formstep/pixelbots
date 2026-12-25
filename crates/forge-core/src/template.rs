//! Templates (spec §13.2, ADR 21), and `forge.lock`, which pins them.
//!
//! A template is a folder in a Git repository with bots, skills and
//! routines, installed into a factory's `templates/<name>/`; the
//! factory's `forge.lock` pins each installed one to its commit.
//!
//! What a template may hold is decided here, by path, before anything of
//! it is read as a factory file.

use crate::ids::Slug;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod source;
pub mod update;
pub use source::{Source, check_at, check_folder};

/// The folder of the factory installed templates go in.
pub const FOLDER: &str = "templates";
/// A template's own file, at its top.
pub const TEMPLATE_TOML: &str = "template.toml";
/// The factory's list of installed templates.
pub const LOCK: &str = "forge.lock";

/// The folder in the factory a file of the installed template `template`
/// goes under, with its `/`; the factory's own top for none.
pub fn top(template: Option<&Slug>) -> String {
    template.map_or_else(String::new, |t| format!("{FOLDER}/{t}/"))
}

/// The most files a template may hold.
pub const MAX_FILES: usize = 500;
/// The most one of its files may hold.
pub const MAX_FILE: u64 = 1024 * 1024;
/// The most all its files may hold together.
pub const MAX_TOTAL: u64 = 16 * 1024 * 1024;

/// `template.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateToml {
    pub template: About,
    #[serde(default)]
    pub requires: Requires,
}

/// `[template]`: what it is, as its author says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    /// Its folder under `templates/`.
    pub name: Slug,
    pub author: String,
    pub version: String,
    pub description: String,
}

/// `[requires]`: what it needs to work.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Requires {
    /// The oldest Forge it runs on, `MAJOR.MINOR.PATCH`.
    pub forge: Option<String>,
    /// The MCP servers its bots use, by name.
    pub mcp: Vec<Slug>,
}

impl TemplateToml {
    /// Read `template.toml`, refusing what this Forge can't install: a
    /// Forge newer than `ours` required, or a line too long to show.
    pub fn parse(text: &str, ours: &str) -> Result<Self, String> {
        let read: Self = toml::from_str(text).map_err(|e| e.message().to_string())?;
        let about = &read.template;
        for (key, value) in [
            ("author", &about.author),
            ("version", &about.version),
            ("description", &about.description),
        ] {
            if value.trim().is_empty() || value.chars().any(char::is_control) {
                return Err(format!("template.{key} must be one line of text"));
            }
            if value.chars().count() > MAX_ABOUT {
                return Err(format!(
                    "template.{key} is longer than {MAX_ABOUT} characters"
                ));
            }
        }
        if let Some(needed) = &read.requires.forge {
            let needed_at = version(needed)
                .ok_or_else(|| format!("requires.forge `{needed}` isn't MAJOR.MINOR.PATCH"))?;
            if version(ours).is_some_and(|ours| ours < needed_at) {
                return Err(format!(
                    "requires.forge {needed}: this Forge is {ours}; upgrade Forge first"
                ));
            }
        }
        Ok(read)
    }
}

/// The most characters `template.toml`'s author, version or description
/// may have.
const MAX_ABOUT: usize = 300;

/// `MAJOR.MINOR.PATCH` as numbers; anything after a `-` or `+` is left out.
fn version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let read = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(read)
}

/// What a file of a template is, by its path in the template's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// `template.toml`.
    About,
    /// `bots/<id>/bot.toml`.
    Bot(Slug),
    /// `bots/<id>/system.md`.
    Instructions(Slug),
    /// A file in `skills/<id>/`.
    Skill(Slug),
    /// `routines/<name>.toml`.
    Routine(Slug),
}

impl Part {
    /// The part of a template the file at `path` is, or why the layout has
    /// no place for it. `path` is `/`-separated, as git names it.
    pub fn of(path: &str) -> Result<Self, String> {
        let parts: Vec<&str> = path.split('/').collect();
        if let Some(bad) = parts.iter().find(|p| !fit(p)) {
            return Err(format!("`{path}`: `{bad}` can't be a name in a template"));
        }
        let slug = |name: &str| Slug::new(name).map_err(|e| format!("`{path}`: {e}"));
        match parts.as_slice() {
            [TEMPLATE_TOML] => Ok(Self::About),
            ["bots", id, "bot.toml"] => slug(id).map(Self::Bot),
            ["bots", id, "system.md"] => slug(id).map(Self::Instructions),
            ["skills", id, _, ..] => slug(id).map(Self::Skill),
            ["routines", file] => match file.strip_suffix(".toml") {
                Some(name) => slug(name).map(Self::Routine),
                None => Err(format!("`{path}`: a routine is a `.toml` file")),
            },
            _ => Err(format!(
                "`{path}` isn't part of a template: it holds template.toml, bots/<id>/bot.toml \
                 and system.md, skills/<id>/ and routines/<name>.toml"
            )),
        }
    }
}

/// Whether `name` may be a file or folder name in a template: not empty,
/// not `.` or `..`, not git's own (`.git` in any case, which macOS file
/// systems fold), no character a terminal or another tool would read, and
/// ASCII alone: macOS file systems take two spellings of an accented
/// letter as one name, so what's written could be another file than the
/// one you saw.
fn fit(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.eq_ignore_ascii_case(".git")
        && name.is_ascii()
        && !name
            .chars()
            .any(|c| c.is_ascii_control() || c == '\\' || c == ':')
}

/// A template's files, as found: each path and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub path: String,
    pub size: u64,
}

/// Every problem with what a template holds, as listed; none if it fits.
///
/// Checked before any of it is read: each path a part of the layout, each
/// size and their count and sum within Forge's limits, its `template.toml`
/// there and each bot with both its files.
pub fn check_listing(files: &[Listed]) -> Vec<String> {
    let mut problems = Vec::new();
    if files.len() > MAX_FILES {
        problems.push(format!(
            "it has {} files; a template holds at most {MAX_FILES}",
            files.len()
        ));
    }
    let total: u64 = files.iter().map(|f| f.size).sum();
    if total > MAX_TOTAL {
        let most = MAX_TOTAL >> 20;
        problems.push(format!("its files hold {total} bytes; at most {most} MB"));
    }
    let mut bots = BTreeMap::<Slug, (bool, bool)>::new();
    let mut about = false;
    // macOS file systems fold case: two such paths would be one file.
    let mut folded = BTreeMap::<String, &str>::new();
    for file in files {
        if let Some(other) = folded.insert(file.path.to_ascii_lowercase(), &file.path) {
            problems.push(format!(
                "`{}` and `{other}` differ only in case, which a Mac takes as one file",
                file.path
            ));
        }
        if file.size > MAX_FILE {
            let most = MAX_FILE >> 20;
            problems.push(format!("`{}` is over {most} MB", file.path));
        }
        match Part::of(&file.path) {
            Ok(Part::About) => about = true,
            Ok(Part::Bot(id)) => bots.entry(id).or_default().0 = true,
            Ok(Part::Instructions(id)) => bots.entry(id).or_default().1 = true,
            Ok(_) => {}
            Err(why) => problems.push(why),
        }
    }
    if !about {
        problems.push(format!("it has no {TEMPLATE_TOML}"));
    }
    for (id, (toml, system)) in bots {
        if !toml {
            problems.push(format!("bots/{id} has a system.md and no bot.toml"));
        }
        if !system {
            problems.push(format!("bots/{id} has a bot.toml and no system.md"));
        }
    }
    problems
}

/// `forge.lock`: the templates installed in the factory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForgeLock {
    #[serde(default, rename = "template", skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<Locked>,
}

/// One installed template, pinned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locked {
    pub name: Slug,
    /// The repository it was fetched from.
    pub url: String,
    /// Its folder in the repository; empty for the repository's top.
    #[serde(default)]
    pub folder: String,
    /// The commit it was installed from.
    pub commit: String,
    /// Each file's SHA-256, in hex, by its path in the template.
    pub files: BTreeMap<String, String>,
}

impl ForgeLock {
    /// Read `forge.lock`, refusing a name twice, a commit or hash that
    /// isn't hex of its length, and a path a template can't hold.
    pub fn parse(text: &str) -> Result<Self, String> {
        let lock: Self = toml::from_str(text).map_err(|e| e.message().to_string())?;
        let mut names = BTreeSet::new();
        for t in &lock.templates {
            let name = &t.name;
            if !names.insert(name) {
                return Err(format!("template `{name}` is listed twice"));
            }
            if !matches!(t.commit.len(), 40 | 64) || !is_hex(&t.commit) {
                return Err(format!(
                    "template `{name}`: commit `{}` isn't a commit",
                    t.commit
                ));
            }
            for (path, hash) in &t.files {
                if let Some(file) = path.strip_prefix("automations/") {
                    return Err(format!(
                        "template `{name}`: `{path}` is `routines/{file}` since schema_version 3; \
                         rename it in forge.lock"
                    ));
                }
                if path == "channels.toml" {
                    return Err(format!(
                        "template `{name}`: a template has no `{path}` any more; delete its line \
                         in forge.lock"
                    ));
                }
                Part::of(path).map_err(|why| format!("template `{name}`: {why}"))?;
                if hash.len() != 64 || !is_hex(hash) {
                    return Err(format!(
                        "template `{name}`: `{path}`'s hash isn't a SHA-256"
                    ));
                }
            }
        }
        Ok(lock)
    }

    /// The installed template called `name`.
    pub fn get(&self, name: &str) -> Option<&Locked> {
        self.templates.iter().find(|t| t.name.as_str() == name)
    }

    /// The file's text.
    pub fn to_toml(&self) -> String {
        let text = toml::to_string_pretty(self).unwrap_or_default();
        format!(
            "# Templates installed in this factory, each pinned to a commit (spec §13.2).\n\n{text}"
        )
    }
}

/// Why the text of the file `path` can't be in a template, if it can't.
///
/// A preview shows a file's text, and a bot reads it as it is: so a file
/// holds nothing a screen shows otherwise or not at all. No control
/// character but a tab, a line break and a carriage return before one
/// (a terminal acts on the others, and a preview leaves them out); no
/// character that reorders the text around it (bidirectional controls);
/// none that's drawn as nothing (format characters such as U+200B, the
/// tag characters, which can spell text only a model reads, the
/// supplementary variation selectors and the Hangul fillers). Zero-width
/// joiners and non-joiners stay: emoji and some scripts need them.
pub fn check_text(path: &str, text: &str) -> Option<String> {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let why = match c {
            '\n' | '\t' => continue,
            '\r' if chars.peek() == Some(&'\n') => continue,
            c => match unfit(c) {
                Some(why) => why,
                None => continue,
            },
        };
        return Some(format!(
            "`{path}` holds U+{:04X}, {why}: what you'd read isn't what it says",
            u32::from(c)
        ));
    }
    None
}

/// Why `c` can't be shown as it is, if it can't: a control character
/// (a tab and a line break among them), one that reorders the text around
/// it, or one drawn as nothing.
pub fn unfit(c: char) -> Option<&'static str> {
    match c {
        '\u{061c}'
        | '\u{200e}'
        | '\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2066}'..='\u{2069}' => Some("which reorders text on screen"),
        c if c.is_control() => Some("a control character, which a terminal acts on"),
        c if unseen(c) => Some("which a screen draws as nothing"),
        _ => None,
    }
}

/// Why the TOML file `path`, `text`, can't be in a template, if it can't:
/// what it says once read, not only how it's written.
///
/// A TOML string can spell any character in ASCII (`"\u202e"`), and a
/// preview shows the strings read, so every key and string must pass
/// [`check_text`] read as well as written. Under `[permissions]`, where
/// a preview shows each rule on a line of its own, none holds a line
/// break or a tab either: one could start a line that reads as another
/// rule. A file that doesn't read is the loader's to say.
pub fn check_toml(path: &str, text: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(text).ok()?;
    let root = toml::Value::Table(table);
    // Each value with where it is and whether it's under `[permissions]`.
    let mut todo: Vec<(String, bool, &toml::Value)> = vec![(String::new(), false, &root)];
    while let Some((at, strict, value)) = todo.pop() {
        let mut strings: Vec<(String, &str)> = Vec::new();
        match value {
            toml::Value::String(s) => strings.push((at.clone(), s)),
            toml::Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    todo.push((format!("{at}[{i}]"), strict, item));
                }
            }
            toml::Value::Table(t) => {
                for (key, item) in t {
                    let here = if at.is_empty() {
                        key.clone()
                    } else {
                        format!("{at}.{key}")
                    };
                    let strict = strict || (at.is_empty() && key == "permissions");
                    strings.push((here.clone(), key));
                    todo.push((here, strict, item));
                }
            }
            _ => {}
        }
        for (here, s) in strings {
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                let why = match c {
                    '\n' | '\t' | '\r' if strict => Some("a line break or a tab, in a rule"),
                    '\n' | '\t' => None,
                    '\r' if chars.peek() == Some(&'\n') => None,
                    c => unfit(c),
                };
                if let Some(why) = why {
                    return Some(format!(
                        "`{path}`: `{}` holds U+{:04X}, {why}: what you'd read isn't what it says",
                        here.escape_default(),
                        u32::from(c)
                    ));
                }
            }
        }
    }
    None
}

/// Whether `c` is drawn as nothing and isn't a joiner: Unicode's format
/// characters, the tag characters, the supplementary variation selectors,
/// the combining grapheme joiner and the Hangul fillers.
fn unseen(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{0600}'..='\u{0605}'
            | '\u{06dd}'
            | '\u{070f}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08e2}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180e}'
            | '\u{200b}'
            | '\u{2060}'..='\u{2064}'
            | '\u{206a}'..='\u{206f}'
            | '\u{3164}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e007f}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// Each file's SHA-256, in hex, by its path in the template: what
/// `forge.lock` keeps.
pub fn hashes(files: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    files
        .iter()
        .map(|(path, text)| (path.clone(), crate::digest::sha256_hex(text.as_bytes())))
        .collect()
}

/// One hash for all of a template's files, by their paths and hashes: what
/// a preview shows and installing takes back, so what's installed is what
/// you saw.
pub fn digest(hashes: &BTreeMap<String, String>) -> String {
    let mut all = String::new();
    for (path, hash) in hashes {
        // A path holds no NUL or newline (`Part::of`).
        all.push_str(path);
        all.push('\0');
        all.push_str(hash);
        all.push('\n');
    }
    crate::digest::sha256_hex(all.as_bytes())
}

/// Lowercase hex digits only.
fn is_hex(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests;
