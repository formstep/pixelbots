//! What a project's `.gitignore`s name plainly, so a search passes over
//! build output. Lines with wildcards aren't read, and Forge never runs git
//! for this: a project's git config could start a program.
//!
//! A `.gitignore` is read like any file the search reads, and counts
//! against its limits. One over [`MAX_GITIGNORE`] isn't read, and no more
//! than [`MAX_RULES`] names, [`MAX_RULE_BYTES`] in all, are in force at
//! once, each looked up, not tried in turn, so no `.gitignore` makes a
//! search slow or large: what one past the limits names is searched, not
//! skipped.

use super::Reads;
use crate::tools::files::read_all;
use crate::workspace::Workspace;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The largest `.gitignore` read.
const MAX_GITIGNORE: u64 = 64 * 1024;
/// The most names in force in one folder, and their bytes in all.
const MAX_RULES: usize = 1000;
const MAX_RULE_BYTES: usize = 64 * 1024;

/// The rules in force in a folder: those of the `.gitignore`s from the
/// project's top down to it. Folders below share them.
#[derive(Debug, Clone, Default)]
pub(super) struct Rules(Rc<Named>);

/// What the rules name, each with whether it names folders only.
#[derive(Debug, Clone, Default)]
struct Named {
    /// Names, anywhere below their `.gitignore`'s folder.
    anywhere: HashMap<String, bool>,
    /// Paths from their `.gitignore`'s folder.
    at: HashMap<PathBuf, bool>,
    /// The bytes of the names and paths.
    bytes: usize,
}

impl Rules {
    /// The rules in force in `top`, from the `.gitignore`s above it, so a
    /// search of a folder skips what one of them names in it.
    pub(super) fn above(ws: &Workspace, top: &Path, read: &mut Reads) -> Self {
        let mut rules = Self::default();
        let Ok(inside) = top.strip_prefix(ws.root()) else {
            return rules;
        };
        let mut dir = ws.root().to_path_buf();
        for part in inside.components() {
            rules = rules.within(ws, &dir, read);
            dir.push(part);
        }
        rules
    }

    /// The rules in force in `dir`, a folder where these are: these and
    /// those of its own `.gitignore`, read through the workspace's checks
    /// like any file.
    pub(super) fn within(&self, ws: &Workspace, dir: &Path, read: &mut Reads) -> Self {
        if self.full() {
            return self.clone();
        }
        let own = dir.join(".gitignore");
        let Ok(meta) = own.symlink_metadata() else {
            return self.clone();
        };
        if !meta.is_file() || meta.len() > MAX_GITIGNORE {
            return self.clone();
        }
        let shown = ws.relative(&own);
        let Ok((file, _)) = ws.open_read(&shown) else {
            return self.clone();
        };
        let Ok(bytes) = read_all(&file, &shown) else {
            return self.clone();
        };
        read.files += 1;
        read.bytes += bytes.len() as u64;
        self.with(dir, &String::from_utf8_lossy(&bytes))
    }

    /// These and the rules `text`, a `.gitignore` in `base`, gives, up to
    /// [`MAX_RULES`] and [`MAX_RULE_BYTES`] in all.
    fn with(&self, base: &Path, text: &str) -> Self {
        let mut rules = text.lines().filter_map(|l| Rule::read(base, l)).peekable();
        if rules.peek().is_none() {
            return self.clone();
        }
        let mut named = Named::clone(&self.0);
        for rule in rules {
            let size = match &rule.kind {
                Kind::Anywhere(name) => name.len(),
                Kind::At(at) => at.as_os_str().len(),
            };
            if named.len() >= MAX_RULES || named.bytes + size > MAX_RULE_BYTES {
                break;
            }
            // Named twice, once for files too: it covers both.
            let merge = |f: &mut bool| *f &= rule.folders_only;
            let fresh = match rule.kind {
                Kind::Anywhere(name) => {
                    let fresh = !named.anywhere.contains_key(&name);
                    named
                        .anywhere
                        .entry(name)
                        .and_modify(merge)
                        .or_insert(rule.folders_only);
                    fresh
                }
                Kind::At(at) => {
                    let fresh = !named.at.contains_key(&at);
                    named
                        .at
                        .entry(at)
                        .and_modify(merge)
                        .or_insert(rule.folders_only);
                    fresh
                }
            };
            if fresh {
                named.bytes += size;
            }
        }
        Self(Rc::new(named))
    }

    /// Whether no more rules are taken.
    fn full(&self) -> bool {
        self.0.len() >= MAX_RULES || self.0.bytes >= MAX_RULE_BYTES
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether one of them names the file or folder at `path`.
    pub(super) fn cover(&self, path: &Path, is_dir: bool) -> bool {
        let applies = |folders_only: &bool| is_dir || !folders_only;
        let by_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| self.0.anywhere.get(n));
        by_name.is_some_and(applies) || self.0.at.get(path).is_some_and(applies)
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A line of a `.gitignore` that names a file or folder plainly.
#[derive(Debug, Clone)]
struct Rule {
    kind: Kind,
    /// It ends in `/`: folders only.
    folders_only: bool,
}

#[derive(Debug, Clone)]
enum Kind {
    /// A name, anywhere below the `.gitignore`'s folder.
    Anywhere(String),
    /// A path from the `.gitignore`'s folder.
    At(PathBuf),
}

impl Rule {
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
            Kind::At(base.join(line))
        } else {
            Kind::Anywhere(line.to_string())
        };
        Some(Self { kind, folders_only })
    }
}

impl Named {
    fn len(&self) -> usize {
        self.anywhere.len() + self.at.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::files::tests::fixture;

    #[test]
    fn rules_are_read_from_plain_lines_only() {
        let base = Path::new("/p");
        for line in [
            "", "# x", "!x", "*.log", "a/**", "a?", "[ab]", "\\#x", "/", "a//b", "../x",
        ] {
            assert!(Rule::read(base, line).is_none(), "{line}");
        }
        let rules = Rules::default().with(base, "target/  \n/dist\nsrc/gen\n# x\n*.log\n");
        assert_eq!(rules.len(), 3);
        assert!(rules.cover(Path::new("/p/a/target"), true));
        assert!(!rules.cover(Path::new("/p/a/target"), false));
        assert!(rules.cover(Path::new("/p/dist"), false));
        assert!(!rules.cover(Path::new("/p/a/dist"), true));
        assert!(rules.cover(Path::new("/p/src/gen"), true));
        assert!(!rules.cover(Path::new("/p/x/src/gen"), true));
        // Named for files too, a name covers them, whichever came first.
        let both = rules.with(base, "target\n");
        assert!(both.cover(Path::new("/p/a/target"), false));
    }

    /// No more than [`MAX_RULES`] names are in force: those past it aren't
    /// read, so they're searched.
    #[test]
    fn rules_past_the_limit_arent_read() {
        let base = Path::new("/p");
        let names: Vec<String> = (0..=MAX_RULES).map(|n| format!("g{n}")).collect();
        let rules = Rules::default().with(base, &names.join("\n"));
        assert_eq!(rules.len(), MAX_RULES);
        assert!(rules.full());
        assert!(rules.cover(Path::new("/p/g0"), true));
        assert!(!rules.cover(&base.join(&names[MAX_RULES]), true));
        let more = rules.with(base, "more\n");
        assert!(!more.cover(Path::new("/p/more"), true));
        // Nor more than their bytes, however few.
        let long: Vec<String> = (0..70).map(|n| format!("{n:0>1024}")).collect();
        let rules = Rules::default().with(base, &long.join("\n"));
        assert_eq!(rules.len(), MAX_RULE_BYTES / 1024);
        assert!(rules.cover(&base.join(&long[0]), true));
        assert!(!rules.cover(&base.join(&long[69]), true));
        assert!(rules.full());
    }

    /// A `.gitignore` too large isn't read, and what it names is searched.
    #[test]
    fn a_gitignore_too_large_isnt_read() {
        let f = fixture();
        let large = format!("src\n{}", "#\n".repeat(40_000));
        std::fs::write(f.root.join(".gitignore"), large).unwrap();
        let mut read = Reads::default();
        assert!(
            Rules::default()
                .within(&f.ws, &f.root, &mut read)
                .is_empty()
        );
        assert_eq!(read.files, 0);
        std::fs::write(f.root.join(".gitignore"), "src\n").unwrap();
        assert!(
            !Rules::default()
                .within(&f.ws, &f.root, &mut read)
                .is_empty()
        );
        assert_eq!((read.files, read.bytes), (1, 4));
    }
}
