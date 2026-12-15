//! Reading a repository's refs and stash entries the way Forge's snapshots
//! need them: every ref, however many, in a few git processes, and one
//! that leads to an object that's gone doesn't stop the rest being read.

use super::{git, git_input, lines};
use forge_core::git::RefName;
use std::path::Path;

/// A ref as git lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its full name, as git lists it: on a Mac's disk, in the case the
    /// file or the packed entry has.
    pub name: String,
    /// What it holds: its target's object, if it's symbolic.
    pub object: String,
    /// The ref it points to, if it's symbolic.
    pub symref: Option<String>,
    /// The commit it leads to, if any (a tag can be of a tree).
    pub commit: Option<String>,
    /// It leads to an object that isn't in the repository.
    pub broken: bool,
}

/// Nothing a snapshot would keep changes beside a ref that leads to an
/// object that's gone (spec §8.6): the first such ref git lists, any ref,
/// as the refusal.
pub fn refuse_broken(listed: &[Listed]) -> Result<(), String> {
    match listed.iter().find(|r| r.broken) {
        Some(broken) => Err(format!(
            "{} leads to an object that isn't in the repository (`git for-each-ref` lists it)",
            broken.name
        )),
        None => Ok(()),
    }
}

/// Every ref git lists, loose or packed. Neither `for-each-ref` nor
/// `cat-file` stops at a ref to an object that's gone, which is listed as
/// broken.
pub async fn list(repo: &Path, env: &[(String, String)]) -> Result<Vec<Listed>, String> {
    // A ref's name has no spaces.
    let format = "--format=%(refname) %(objectname) %(symref)";
    let listed = git(repo, env, &["for-each-ref", format]).await?;
    let mut refs: Vec<Listed> = listed
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            let (name, object) = (fields.next()?, fields.next()?);
            let symref = fields.next().filter(|s| !s.is_empty());
            Some(Listed {
                name: name.into(),
                object: object.into(),
                symref: symref.map(String::from),
                commit: None,
                broken: false,
            })
        })
        .collect();
    let mut objects: Vec<&str> = refs.iter().map(|r| r.object.as_str()).collect();
    objects.sort_unstable();
    objects.dedup();
    let commits = peel(repo, env, &objects).await?;
    let objects: Vec<String> = objects.into_iter().map(String::from).collect();
    let missing: Vec<&str> = objects
        .iter()
        .zip(&commits)
        .filter(|(_, commit)| commit.is_none())
        .map(|(object, _)| object.as_str())
        .collect();
    let gone = gone(repo, env, &missing).await?;
    for r in &mut refs {
        if let Ok(at) = objects.binary_search(&r.object) {
            r.commit.clone_from(&commits[at]);
        }
        r.broken = gone.binary_search(&r.object.as_str()).is_ok();
    }
    Ok(refs)
}

/// The commit each object leads to, if any, in one `cat-file`.
async fn peel(
    repo: &Path,
    env: &[(String, String)],
    objects: &[&str],
) -> Result<Vec<Option<String>>, String> {
    if objects.is_empty() {
        return Ok(Vec::new());
    }
    let input = lines(objects.iter().copied(), "^{commit}");
    let format = "--batch-check=%(objectname) %(objecttype)";
    let out = git_input(repo, env, &["cat-file", format], &input).await?;
    let found: Vec<Option<String>> = out
        .lines()
        .map(|line| match line.split_once(' ') {
            Some((sha, "commit")) => Some(sha.to_string()),
            _ => None,
        })
        .collect();
    if found.len() == objects.len() {
        Ok(found)
    } else {
        Err("`git cat-file` answered for fewer objects than asked".into())
    }
}

/// Which of `objects` aren't in the repository at all, sorted.
async fn gone<'a>(
    repo: &Path,
    env: &[(String, String)],
    objects: &[&'a str],
) -> Result<Vec<&'a str>, String> {
    if objects.is_empty() {
        return Ok(Vec::new());
    }
    let input = lines(objects.iter().copied(), "");
    let out = git_input(repo, env, &["cat-file", "--batch-check"], &input).await?;
    let mut gone: Vec<&str> = objects
        .iter()
        .zip(out.lines())
        .filter(|(_, line)| line.ends_with(" missing"))
        .map(|(object, _)| *object)
        .collect();
    gone.sort_unstable();
    Ok(gone)
}

/// The stash's entries, newest first, by commit: its reflog, or with none
/// to read, the one it holds. `listed` is every ref, to find the stash by
/// the name git lists it under.
pub async fn stash_entries(
    repo: &Path,
    env: &[(String, String)],
    listed: &[Listed],
) -> Result<Vec<String>, String> {
    let stash = RefName::from("refs/stash");
    let Some(top) = listed.iter().find(|r| stash.is(&r.name)) else {
        return Ok(Vec::new());
    };
    let list = git(repo, env, &["log", "-g", "--format=%H", &top.name]).await?;
    let mut entries: Vec<String> = list.lines().map(String::from).collect();
    if entries.is_empty() {
        entries.extend(top.commit.clone());
    }
    Ok(entries)
}
