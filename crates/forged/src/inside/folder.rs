//! Changing what's in a folder Forge owns: the factory folder, or a copy
//! of it under Forge's data. A folder is opened and checked once, and what
//! changes there is changed by the opened folder, never by a path walked
//! again: a folder on the way that a process a bot left running swaps for a
//! link since leads no write and no removal elsewhere.
//!
//! What may be changed, and what's said of a refusal, is the caller's.

use super::{ReadError, held};
use crate::platform::beneath;
use nix::errno::Errno;
use nix::fcntl::{AtFlags, OFlag, openat, renameat};
use nix::sys::stat::{Mode, fstatat, mkdirat};
use nix::unistd::{UnlinkatFlags, linkat, unlinkat};
use std::fs::File;
use std::io::{self, Write as _};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Component, Path, PathBuf};

/// Why the folders of a path weren't opened.
#[derive(Debug, thiserror::Error)]
pub enum Astray {
    /// This path goes through a link, a file or a `..`.
    #[error("{0} leads out of the factory")]
    Out(String),
    /// This folder on the way can't be made or opened.
    #[error("{1}")]
    Io(PathBuf, #[source] io::Error),
}

impl From<Astray> for io::Error {
    fn from(e: Astray) -> Self {
        match e {
            Astray::Out(_) => Self::other(e.to_string()),
            Astray::Io(_, e) => e,
        }
    }
}

/// The folder and the name of the file `rel`: no folder for one at the top.
pub fn parted(rel: &str) -> (&str, &str) {
    rel.rsplit_once('/').unwrap_or(("", rel))
}

/// A folder, open.
#[derive(Debug)]
pub struct Folder(OwnedFd);

impl Folder {
    /// The folder `rel` in `root` (`root` itself for `""`), if it's really
    /// inside `root`: not a link in its place, nor one reached through a
    /// link that leads out.
    pub fn open(root: &Path, rel: &str) -> Result<Self, ReadError> {
        let at = if rel.is_empty() {
            root.to_path_buf()
        } else {
            root.join(rel)
        };
        let folder = held(root, &at)?;
        if !folder.metadata()?.is_dir() {
            return Err(ReadError::NotPlain);
        }
        Ok(Self(folder.into()))
    }

    /// The folder `rel` in it, each folder on the way opened from the one
    /// above, never through a link or a `..`, and made if it's missing.
    pub fn make(&self, rel: &str) -> Result<Self, Astray> {
        let parts = Path::new(rel).components().map(|part| match part {
            Component::Normal(name) => Ok(name),
            _ => Err(Astray::Out(rel.into())),
        });
        // Every part first, so nothing is made on the way to a refusal.
        let parts = parts.collect::<Result<Vec<_>, _>>()?;
        let mut way = PathBuf::new();
        let mut at = self.0.try_clone().map_err(|e| Astray::Io(way.clone(), e))?;
        for name in parts {
            way.push(name);
            let opened = match beneath::inner(at.as_fd(), name) {
                Err(Errno::ENOENT) => mkdirat(&at, name, Mode::from_bits_truncate(0o777))
                    .and_then(|()| beneath::inner(at.as_fd(), name)),
                opened => opened,
            };
            at = opened.map_err(|e| match e {
                Errno::ELOOP | Errno::ENOTDIR => Astray::Out(rel.into()),
                e => Astray::Io(way.clone(), e.into()),
            })?;
        }
        Ok(Self(at))
    }

    /// Whether anything in it has `name`: a link too, wherever it leads.
    pub fn has(&self, name: &str) -> bool {
        fstatat(&self.0, name, AtFlags::AT_SYMLINK_NOFOLLOW).is_ok()
    }

    /// Write `bytes` beside the file `name`, then rename it over the file:
    /// a reader sees the old file or the new one, never half of one, and a
    /// link there is replaced, never followed.
    pub fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let next = self.staged(name, bytes)?;
        Ok(renameat(&self.0, next.as_str(), &self.0, name)?)
    }

    /// Write `bytes` beside `name`, then link it there only if nothing has
    /// the name (`AlreadyExists` if something has): a reader sees no file
    /// or the whole one, and nothing there is replaced or followed.
    pub fn create(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let next = self.staged(name, bytes)?;
        let linked = linkat(&self.0, next.as_str(), &self.0, name, AtFlags::empty());
        let removed = self.unlink(&next);
        linked?;
        // It's made: a copy left beside it is removed by the next write there.
        if let Err(e) = removed {
            tracing::warn!(file = name, error = %e, "a written file's copy stays");
        }
        Ok(())
    }

    /// `bytes` in the file `name`, in place of a file or a link there, for
    /// a folder nobody reads until it's whole: not synced, nor written
    /// beside its place first.
    pub fn put(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.cleared(name)?;
        self.new_file(name, bytes).map(drop)
    }

    /// Publish a new folder in one exclusive rename. A previous staging
    /// folder or a racing destination belongs to somebody else.
    pub fn create_skill(
        &self,
        id: &forge_core::Slug,
        text: &str,
        ids: &dyn forge_core::IdGen,
    ) -> io::Result<()> {
        let stage = beside(&ids.new_uuid().to_string());
        mkdirat(&self.0, stage.as_str(), Mode::from_bits_truncate(0o755))?;
        let folder = self.make(&stage)?;
        let file = folder.new_file("SKILL.md", text.as_bytes())?;
        file.sync_all()?;
        // A failed parent sync can report an error after publication.
        // Never unlink through the stage descriptor after attempting the move.
        // An interrupted stage is hidden and the next attempt gets a fresh id.
        self.rename_folder(&stage, id.as_str())
    }

    /// Put the folder `name` in it, holding `files`, each a path in it and
    /// its text: made beside its place and moved there whole, so a load
    /// sees all of it or none. One of that name that holds anything stays,
    /// and nothing is left of what was made then. What a crash left beside
    /// it goes first; a link there is removed, not followed.
    pub fn put_whole<'f>(
        &self,
        name: &str,
        files: impl IntoIterator<Item = (&'f str, &'f str)>,
    ) -> io::Result<()> {
        let next = beside(name);
        self.remove_whole(&next)?;
        let put = self
            .fill(&next, files)
            .and_then(|()| Ok(renameat(&self.0, next.as_str(), &self.0, name)?));
        if put.is_err() {
            // What stopped it is what's said; a leftover goes the next time.
            let _ = self.remove_whole(&next);
        }
        put
    }

    fn fill<'f>(
        &self,
        name: &str,
        files: impl IntoIterator<Item = (&'f str, &'f str)>,
    ) -> io::Result<()> {
        let folder = self.make(name)?;
        for (rel, text) in files {
            let (within, file) = parted(rel);
            folder.make(within)?.new_file(file, text.as_bytes())?;
        }
        Ok(())
    }

    /// Move a child directory to a fresh name in this same opened parent.
    /// An existing destination is atomically refused, including an empty
    /// directory that appeared after the check. Names must be single components.
    pub fn rename_folder(&self, old: &str, new: &str) -> io::Result<()> {
        for name in [old, new] {
            let mut parts = Path::new(name).components();
            if !matches!(parts.next(), Some(Component::Normal(_))) || parts.next().is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "not a child name",
                ));
            }
        }
        let source = beneath::inner(self.0.as_fd(), old.as_ref())?;
        let source = File::from(source);
        if !source.metadata()?.is_dir() {
            return Err(io::Error::other("the bot folder isn't a plain directory"));
        }
        if self.has(new) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "the new bot folder already exists",
            ));
        }
        crate::platform::rename::exclusive(&self.0, Path::new(old), Path::new(new))
    }

    /// Remove what a crash in [`Self::put_whole`] left beside `name`.
    pub fn remove_unfinished(&self, name: &str) -> io::Result<()> {
        self.remove_whole(&beside(name))
    }

    /// Remove what has `name` in it, a folder with all it holds; a link is
    /// removed, not followed. Nothing there is no failure.
    pub fn remove_whole(&self, name: &str) -> io::Result<()> {
        match beneath::remove(self.0.as_fd(), name.as_ref()) {
            Ok(()) | Err(Errno::ENOENT) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Remove the file `rel` in it, if it's there, then each folder on the
    /// way that's empty without it: never through a link or a `..`.
    pub fn remove(&self, rel: &str) -> Result<(), Astray> {
        self.removed(Path::new(rel)).map_err(|e| match e {
            Errno::ELOOP | Errno::ENOTDIR | Errno::EINVAL => Astray::Out(rel.into()),
            e => Astray::Io(rel.into(), e.into()),
        })
    }

    fn removed(&self, rel: &Path) -> Result<(), Errno> {
        let mut parts = rel.components();
        let Some(Component::Normal(name)) = parts.next() else {
            return Err(Errno::EINVAL);
        };
        let rest = parts.as_path();
        let gone = if rest.as_os_str().is_empty() {
            unlinkat(&self.0, name, UnlinkatFlags::NoRemoveDir)
        } else {
            beneath::inner(self.0.as_fd(), name).and_then(|folder| {
                Self(folder).removed(rest)?;
                // It stays if it still holds something.
                let _ = unlinkat(&self.0, name, UnlinkatFlags::RemoveDir);
                Ok(())
            })
        };
        match gone {
            Err(Errno::ENOENT) => Ok(()),
            gone => gone,
        }
    }

    /// `bytes` written and synced beside `name`, to rename or link into its
    /// place; what a crash left there goes first.
    fn staged(&self, name: &str, bytes: &[u8]) -> io::Result<String> {
        let next = beside(name);
        self.cleared(&next)?;
        self.new_file(&next, bytes)?.sync_all()?;
        Ok(next)
    }

    /// `bytes` in a new file `name` only Forge opened: never one that's
    /// there, nor through a link someone put in its place.
    fn new_file(&self, name: &str, bytes: &[u8]) -> io::Result<File> {
        let flags = OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_CLOEXEC;
        let mode = Mode::from_bits_truncate(0o666);
        let mut file = File::from(openat(&self.0, name, flags, mode)?);
        file.write_all(bytes)?;
        Ok(file)
    }

    /// Nothing named `name`: a file or a link there is removed.
    fn cleared(&self, name: &str) -> io::Result<()> {
        match self.unlink(name) {
            Err(e) if e != Errno::ENOENT => Err(e.into()),
            _ => Ok(()),
        }
    }

    fn unlink(&self, name: &str) -> Result<(), Errno> {
        unlinkat(&self.0, name, UnlinkatFlags::NoRemoveDir)
    }
}

/// The name of what's written beside `name` before it takes its place: no
/// load reads one that starts with `.`.
fn beside(name: &str) -> String {
    format!(".{name}.forge-new")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn publishing_a_skill_never_claims_an_existing_folder() {
        let root = tempfile::tempdir().unwrap();
        let folder = opened(root.path(), "");
        let id = forge_core::Slug::new("review").unwrap();
        std::fs::create_dir(root.path().join("review")).unwrap();
        assert!(
            folder
                .create_skill(&id, "new", &forge_core::UuidV7)
                .is_err()
        );
        assert!(!root.path().join("review/SKILL.md").exists());
        std::fs::remove_dir(root.path().join("review")).unwrap();
        std::fs::create_dir(root.path().join(beside("review"))).unwrap();
        folder
            .create_skill(&id, "new", &forge_core::UuidV7)
            .unwrap();
        assert!(root.path().join(beside("review")).is_dir());
    }

    fn opened(root: &Path, rel: &str) -> Folder {
        Folder::open(root, rel).expect("a folder in it")
    }

    /// Every file under `top`, by path, with its text.
    fn files(top: &Path) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(top).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            if path.is_dir() {
                let within = files(&path).into_iter();
                found.extend(within.map(|(rel, text)| (format!("{name}/{rel}"), text)));
            } else {
                found.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
        found.sort();
        found
    }

    /// What a process a bot left running can do once a folder is checked:
    /// put a link to another in its place. What's written or removed then
    /// is in the folder that was checked, and nothing elsewhere.
    #[test]
    fn a_folder_swapped_for_a_link_once_opened_leads_nowhere_else() {
        let (top, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = top.path();
        forge_testkit::write(root, "bots/qa/bot.toml", "old");
        forge_testkit::write(outside.path(), "bot.toml", "theirs");
        let folder = opened(root, "bots/qa");

        std::fs::rename(root.join("bots/qa"), root.join("bots/was")).unwrap();
        symlink(outside.path(), root.join("bots/qa")).unwrap();

        folder.replace("bot.toml", b"new").unwrap();
        folder.create("made.md", b"new").unwrap();
        folder.put_whole("more", [("a/b.md", "new")]).unwrap();
        let there = |rel: &str| (rel.to_string(), "new".to_string());
        assert_eq!(
            files(&root.join("bots/was")),
            [there("bot.toml"), there("made.md"), there("more/a/b.md")]
        );
        folder.remove("more/a/b.md").unwrap();
        folder.remove("bot.toml").unwrap();
        assert_eq!(files(&root.join("bots/was")), [there("made.md")]);
        assert_eq!(
            files(outside.path()),
            [("bot.toml".to_string(), "theirs".to_string())]
        );
    }

    /// A folder is opened only where it really is in the one Forge owns: a
    /// link in its place isn't one, nor one behind a link that leads out.
    #[test]
    fn only_a_folder_inside_is_opened() {
        let (top, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = top.path();
        forge_testkit::write(root, "bots/qa/bot.toml", "x");
        std::fs::create_dir(outside.path().join("qa")).unwrap();
        symlink(outside.path(), root.join("away")).unwrap();
        symlink(root.join("bots"), root.join("near")).unwrap();
        opened(root, "");
        opened(root, "bots/qa");
        opened(root, "near/qa");
        for rel in ["away", "away/qa", "near", "bots/qa/bot.toml"] {
            let refused = Folder::open(root, rel).unwrap_err();
            assert!(matches!(refused, ReadError::NotPlain), "{rel}: {refused}");
        }
        let missing = Folder::open(root, "none").unwrap_err();
        assert!(matches!(missing, ReadError::NotFound), "{missing}");
    }

    /// A path's `..` leads up no folder, which forged never sends but this
    /// mustn't count on; a link on the way leads nowhere, nor does a file.
    #[test]
    fn folders_are_made_through_no_link_and_up_no_folder() {
        let (top, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let inner = top.path().join("in");
        std::fs::create_dir(&inner).unwrap();
        let folder = opened(&inner, "");
        for rel in ["../out", "a/../../out", "./.."] {
            let refused = folder.make(rel).unwrap_err();
            assert!(
                refused.to_string().contains("leads out"),
                "{rel}: {refused}"
            );
        }
        assert_eq!(std::fs::read_dir(top.path()).unwrap().count(), 1);
        let made = std::fs::read_dir(&inner).unwrap().count();
        assert_eq!(made, 0, "nor on the way to a refused one");
        std::fs::write(inner.join("file"), "x").unwrap();
        symlink(outside.path(), inner.join("link")).unwrap();
        for rel in ["file/a", "link", "link/a"] {
            let refused = folder.make(rel).unwrap_err();
            assert!(matches!(refused, Astray::Out(_)), "{rel}: {refused}");
        }
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);

        folder.make("b/c").unwrap().put("d.md", b"made").unwrap();
        folder.make("b/c").unwrap().put("d.md", b"again").unwrap();
        assert_eq!(
            std::fs::read_to_string(inner.join("b/c/d.md")).unwrap(),
            "again"
        );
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
        symlink(outside.path(), inner.join("link")).unwrap();
        symlink(outside.path().join("b"), inner.join("a/far")).unwrap();
        let folder = opened(&inner, "");

        for rel in [
            "link/b/theirs.md",
            "a/far/theirs.md",
            "../x.md",
            "a/../../x.md",
            "./../x.md",
        ] {
            let refused = folder.remove(rel).unwrap_err();
            assert!(
                refused.to_string().contains("leads out"),
                "{rel}: {refused}"
            );
        }
        assert!(outside.path().join("b/theirs.md").exists());
        assert!(top.path().join("x.md").exists());

        // One that isn't there is no failure, a folder of its path neither.
        folder.remove("a/b/never.md").unwrap();
        folder.remove("none/never.md").unwrap();
        assert!(inner.join("a/b/gone.md").exists());

        folder.remove("a/b/gone.md").unwrap();
        assert!(!inner.join("a/b").exists(), "the folder it left empty");
        assert!(inner.join("a/kept.md").exists(), "a folder that holds more");
    }

    /// A folder is put in its place whole or not at all, with nothing left
    /// beside it, and never in place of one that holds something.
    #[test]
    fn a_folder_is_put_there_whole_or_not_at_all() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path();
        forge_testkit::write(root, "bots/.qa.forge-new/half.md", "a crash's");
        forge_testkit::write(root, "bots/ops/bot.toml", "yours");
        forge_testkit::write(root, "bots/.docs.forge-new/half.md", "a crash's");
        let bots = opened(root, "bots");
        bots.remove_unfinished("docs").unwrap();
        bots.remove_unfinished("ops")
            .expect("nothing is no failure");

        bots.put_whole("qa", [("bot.toml", "a"), ("notes/b.md", "b")])
            .unwrap();
        bots.put_whole("ops", [("bot.toml", "ours")])
            .expect_err("yours stays");
        // The second file's folder is the first file: nothing is kept.
        bots.put_whole("lead", [("a", "x"), ("a/b", "x")])
            .expect_err("half of it");
        bots.put_whole("out", [("../../x.md", "x")])
            .expect_err("up and out");
        let there = |rel: &str, text: &str| (rel.to_string(), text.to_string());
        assert_eq!(
            files(root),
            [
                there("bots/ops/bot.toml", "yours"),
                there("bots/qa/bot.toml", "a"),
                there("bots/qa/notes/b.md", "b"),
            ]
        );
        assert_eq!(std::fs::read_dir(root.join("bots")).unwrap().count(), 2);
        assert!(bots.has("qa") && !bots.has("lead"));
    }
}
