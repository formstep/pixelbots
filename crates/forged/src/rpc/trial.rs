//! Trying a change to the factory before making it: the factory's files
//! are copied under Forge's data with the change in them, and loaded as
//! forged loads them, with the versions in force and the change's guarded
//! files as making it would trust them. Installing a template (ADR 21) and
//! adding starter bots (ADR 22) are tried so.

use super::Failure;
use super::factory_edit::blocking;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::trust;
use forge_core::config::{Factory, Verified, is_guarded, load_factory_with};
use forge_core::template;
use forge_proto::code;
use std::io;
use std::path::Path;

/// Under Forge's data: factories copied with a change in them, to load.
/// (Named when only templates were tried.)
pub const TRIED: &str = "template-tries";
/// What the loader reads in a factory's folder: what a copy holds.
const LOADED: &[&str] = &[
    "forge.toml",
    "channels.toml",
    "bots",
    "skills",
    "policies",
    "mcp",
    "automations",
    "workflows",
    template::FOLDER,
];

/// Why the factory wouldn't load with `files` (path, text) written into it
/// (empty if it would), and the factory as it would load.
pub(super) async fn tried(
    daemon: &Daemon,
    host: &FactoryHost,
    files: Vec<(String, String)>,
) -> Result<(Vec<String>, Option<Factory>), Failure> {
    tried_without(daemon, host, files, Vec::new()).await
}

/// [`tried`] with the files `removed` (paths) gone too.
pub(super) async fn tried_without(
    daemon: &Daemon,
    host: &FactoryHost,
    files: Vec<(String, String)>,
    removed: Vec<String>,
) -> Result<(Vec<String>, Option<Factory>), Failure> {
    let mut verified = trust::check(daemon, host).await?;
    for (rel, text) in &files {
        if is_guarded(rel) {
            verified.insert(rel.clone(), text.clone().into_bytes());
        }
    }
    // A guarded file is there for the loader while a version of it is in
    // force, even deleted from disk: one removed is in force no more.
    for rel in &removed {
        verified.remove(rel);
    }
    let (root, tries) = (host.path.clone(), daemon.cfg.data_dir.join(TRIED));
    blocking("the factory", move || {
        let copy = copied(&root, &tries, &files, &removed).map_err(|e| {
            Failure::new(code::INTERNAL, format!("the factory can't be tried: {e}"))
        })?;
        Ok(loaded(copy.path(), &verified))
    })
    .await
}

/// The factory at `root`, loaded with `verified`: why it doesn't load, or
/// what it is.
fn loaded(root: &Path, verified: &Verified) -> (Vec<String>, Option<Factory>) {
    match load_factory_with(root, verified) {
        Ok(factory) => (Vec::new(), Some(factory)),
        Err(issues) => (issues.iter().map(ToString::to_string).collect(), None),
    }
}

/// A copy, in `tries`, of what the loader reads in the factory at `root`,
/// with `files` written into it by path, in place of a file there, and the
/// files `removed` gone; dropped with what it returns.
fn copied(
    root: &Path,
    tries: &Path,
    files: &[(String, String)],
    removed: &[String],
) -> io::Result<tempfile::TempDir> {
    std::fs::create_dir_all(tries)?;
    let copy = tempfile::tempdir_in(tries)?;
    for name in LOADED {
        let from = root.join(name);
        let Ok(meta) = from.symlink_metadata() else {
            continue;
        };
        copy_entry(&from, &copy.path().join(name), &meta)?;
    }
    for (rel, text) in files {
        put_in(copy.path(), rel, text, Put::Replace)?;
    }
    for rel in removed {
        remove_in(copy.path(), rel)?;
    }
    Ok(copy)
}

/// Write `text` as the new file `rel` in `top`, making its folders one at
/// a time: never through a link (the copy keeps the factory's) or `..`,
/// so only into `top`.
pub(super) fn write_in(top: &Path, rel: &str, text: &str) -> io::Result<()> {
    put_in(top, rel, text, Put::New)
}

/// Whether [`put_in`] may replace a file there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Put {
    New,
    /// A file there, or a link, is removed first; a folder isn't. Only in
    /// a copy, which is Forge's own.
    Replace,
}

/// [`write_in`], or with `Put::Replace` in place of a file there: removed
/// only once its folders are known to be `top`'s own, never through a link.
fn put_in(top: &Path, rel: &str, text: &str, put: Put) -> io::Result<()> {
    folders_in(top, rel)?;
    let there = top.join(rel);
    if put == Put::Replace && there.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
        std::fs::remove_file(&there)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(there)?;
    io::Write::write_all(&mut file, text.as_bytes())
}

/// Make `rel`'s folders in `top` one at a time, any that aren't there:
/// never through a link or `..`, so only in `top`.
pub(super) fn folders_in(top: &Path, rel: &str) -> io::Result<()> {
    let path = Path::new(rel);
    let out = || io::Error::other(format!("{rel} leads out of the factory"));
    if !path
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return Err(out());
    }
    let mut at = top.to_path_buf();
    for part in path.parent().into_iter().flat_map(Path::components) {
        at.push(part);
        match at.symlink_metadata() {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(out()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => std::fs::create_dir(&at)?,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Remove the file `rel` in `top`, if it's there, then each of its folders
/// it leaves empty: never through a link or `..`.
pub(super) fn remove_in(top: &Path, rel: &str) -> io::Result<()> {
    let path = Path::new(rel);
    let out = || io::Error::other(format!("{rel} leads out of the factory"));
    if !path
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return Err(out());
    }
    let mut folders = Vec::new();
    let mut at = top.to_path_buf();
    for part in path.parent().into_iter().flat_map(Path::components) {
        at.push(part);
        match at.symlink_metadata() {
            Ok(meta) if meta.is_dir() => folders.push(at.clone()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            _ => return Err(out()),
        }
    }
    match std::fs::remove_file(top.join(path)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    for folder in folders.iter().rev() {
        if std::fs::remove_dir(folder).is_err() {
            break;
        }
    }
    Ok(())
}

/// Copy `from` to `to` as it is: a folder with what's in it, a file, or a
/// link to the same place (which the loader still finds outside, if it
/// leads outside).
fn copy_entry(from: &Path, to: &Path, meta: &std::fs::Metadata) -> io::Result<()> {
    let kind = meta.file_type();
    if kind.is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
    } else if kind.is_dir() {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            if entry.file_name() == ".git" {
                continue;
            }
            copy_entry(
                &entry.path(),
                &to.join(entry.file_name()),
                &entry.metadata()?,
            )?;
        }
        Ok(())
    } else if kind.is_file() {
        std::fs::copy(from, to).map(drop)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy writes only into itself: not through a link the factory
    /// has, wherever it leads.
    #[test]
    fn a_copy_writes_through_no_link() {
        let (factory, outside, tries) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        forge_testkit::write(factory.path(), "forge.toml", "[factory]\n");
        let templates = factory.path().join(template::FOLDER);
        std::os::unix::fs::symlink(outside.path(), &templates).unwrap();
        forge_testkit::write(outside.path(), "retro/template.toml", "theirs\n");
        let files = [("templates/retro/template.toml".to_string(), "x".to_string())];
        let refused = copied(factory.path(), tries.path(), &files, &[]).unwrap_err();
        assert!(refused.to_string().contains("leads out"), "{refused}");
        // Nothing removed there either, though a copy replaces its files.
        let theirs = outside.path().join("retro/template.toml");
        assert_eq!(std::fs::read_to_string(theirs).unwrap(), "theirs\n");
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1);
    }

    /// Nor up and out by a path's `..`, which forged never sends but this
    /// mustn't count on.
    #[test]
    fn a_write_goes_up_no_folder() {
        let top = tempfile::tempdir().unwrap();
        let inner = top.path().join("in");
        std::fs::create_dir(&inner).unwrap();
        for rel in ["../out/x.md", "a/../../out/x.md", "./../x.md"] {
            let refused = write_in(&inner, rel, "x").unwrap_err();
            assert!(
                refused.to_string().contains("leads out"),
                "{rel}: {refused}"
            );
        }
        assert_eq!(std::fs::read_dir(top.path()).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(&inner).unwrap().count(), 0);
    }

    /// A removal takes the file and the folders it leaves empty, and
    /// nothing else: not what a link among its folders leads to, wherever
    /// that is, not a file up and out by `..`, and no folder that still
    /// holds something.
    #[test]
    fn a_removal_goes_through_no_link_and_up_no_folder() {
        let (top, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let inner = top.path().join("in");
        forge_testkit::write(&inner, "a/b/gone.md", "x");
        forge_testkit::write(&inner, "a/kept.md", "x");
        forge_testkit::write(top.path(), "x.md", "above");
        forge_testkit::write(outside.path(), "b/theirs.md", "theirs");
        std::os::unix::fs::symlink(outside.path(), inner.join("link")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("b"), inner.join("a/far")).unwrap();

        for rel in [
            "link/b/theirs.md",
            "a/far/theirs.md",
            "../x.md",
            "a/../../x.md",
            "./../x.md",
        ] {
            let refused = remove_in(&inner, rel).unwrap_err();
            assert!(
                refused.to_string().contains("leads out"),
                "{rel}: {refused}"
            );
        }
        assert!(outside.path().join("b/theirs.md").exists());
        assert!(top.path().join("x.md").exists());

        // One that isn't there is no failure, a folder of its path neither.
        remove_in(&inner, "a/b/never.md").unwrap();
        remove_in(&inner, "none/never.md").unwrap();
        assert!(inner.join("a/b/gone.md").exists());

        remove_in(&inner, "a/b/gone.md").unwrap();
        assert!(!inner.join("a/b").exists(), "the folder it left empty");
        assert!(inner.join("a/kept.md").exists(), "a folder that holds more");
    }

    /// A file the change replaces is replaced in the copy: a link the
    /// factory has there is dropped, not written through.
    #[test]
    fn a_file_replaced_in_a_copy_is_the_copys_own() {
        let (factory, outside, tries) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        forge_testkit::write(factory.path(), "forge.toml", "[factory]\n");
        forge_testkit::write(outside.path(), "channels.toml", "outside\n");
        let theirs = outside.path().join("channels.toml");
        std::os::unix::fs::symlink(&theirs, factory.path().join("channels.toml")).unwrap();
        let files = [("channels.toml".to_string(), "mine\n".to_string())];
        let copy = copied(factory.path(), tries.path(), &files, &[]).unwrap();
        let there = copy.path().join("channels.toml");
        assert!(!there.symlink_metadata().unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(there).unwrap(), "mine\n");
        assert_eq!(std::fs::read_to_string(theirs).unwrap(), "outside\n");
    }
}
