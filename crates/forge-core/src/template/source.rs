//! Where a template comes from (ADR 21): the repository's URL, the
//! template's folder in it and the commit to take, as you name them to
//! `pixelbots template`, checked before git is given any of them.
//!
//! Only `https://` and a repository on this Mac are taken, never with a
//! credential: what's named here is written to `forge.lock`, which is
//! shared through Git, and git is started with it as an argument.

use std::fmt;
use std::path::{Path, PathBuf};

/// A repository a template may be fetched from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// `https://host/path`, with no user, password, query or fragment.
    Https(String),
    /// A repository on this Mac, by its path from `/` (`file://` taken
    /// off).
    Local(PathBuf),
}

impl Source {
    /// The source `url` names, or why it can't be one.
    pub fn parse(url: &str) -> Result<Self, String> {
        let refused = |why: &str| Err(format!("`{}`: {why}", shown(url)));
        if url.is_empty() {
            return Err("name the template's repository".into());
        }
        if !url.chars().all(|c| c.is_ascii_graphic()) {
            return refused("a repository's URL is printable ASCII, with no space");
        }
        if let Some(rest) = url.strip_prefix("https://") {
            let host = rest.split('/').next().unwrap_or_default();
            if host.is_empty() {
                return refused("it names no host");
            }
            if host.contains('@') {
                return refused(
                    "a URL with a user or password in it would be written to forge.lock; \
                     Forge fetches a template without credentials (clone a private one and \
                     install it from its folder)",
                );
            }
            if url.contains(['?', '#']) {
                return refused("a repository's URL has no query or fragment");
            }
            return Ok(Self::Https(url.to_string()));
        }
        let path = url.strip_prefix("file://").unwrap_or(url);
        if path.starts_with('/') {
            return Ok(Self::Local(PathBuf::from(path)));
        }
        if url.contains("::") {
            return refused("git's other transports aren't taken: use https:// or a folder");
        }
        refused(
            "only https:// and a repository on this Mac (its path from /, or file://) are \
             taken; not http, ssh, git:// or host:path",
        )
    }

    /// What git is given: the URL, or the path.
    pub fn git_arg(&self) -> &str {
        match self {
            Self::Https(url) => url,
            // Checked to be ASCII.
            Self::Local(path) => path.to_str().unwrap_or_default(),
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.git_arg())
    }
}

/// `text` as shown back in a refusal: at most 200 characters, none a
/// terminal would read.
fn shown(text: &str) -> String {
    text.chars()
        .take(200)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The branch, tag or commit `at` names, checked: what git would read as
/// one name, never an option, a range, a pattern or a refspec.
pub fn check_at(at: &str) -> Result<(), String> {
    let refused = |why: &str| Err(format!("`{}`: {why}", shown(at)));
    if at.is_empty() || at.len() > 200 {
        return refused("a branch, tag or commit is a name of 1 to 200 characters");
    }
    // A Mac's file system folds case: `.LOCK` is git's lock file too.
    let lock = at.to_ascii_lowercase().ends_with(".lock");
    if at.starts_with(['-', '/', '.']) || at.ends_with(['/', '.']) || lock {
        return refused("that can't be a branch, tag or commit");
    }
    let odd = |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'));
    if at.chars().any(odd) || at.contains("..") || at.contains("//") || at.contains("/.") {
        return refused("a branch, tag or commit has letters, digits, `-`, `_`, `.` and `/` alone");
    }
    Ok(())
}

/// The template's folder in its repository, checked: names of the
/// repository, from its top, with no way out of it. `None` and the empty
/// folder are its top.
pub fn check_folder(folder: &str) -> Result<(), String> {
    if folder.is_empty() {
        return Ok(());
    }
    let bad = Path::new(folder).is_absolute()
        || folder
            .split('/')
            .any(|name| !super::fit(name) || name.starts_with('-'));
    if bad {
        return Err(format!(
            "`{}`: the template's folder is a path in its repository from its top, of plain \
             names",
            shown(folder)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
