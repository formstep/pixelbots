//! `local.toml`: a factory's settings that belong to this Mac, not to Git
//! (spec §4, §8.5, §14.4): the folders its projects work in, each with its
//! GitHub repository, because where they are differs per person, how many
//! bots work at once, because one Mac takes more than another, and personal
//! grants, which are never shared. Which project works in which folder is
//! the store's.
//!
//! The daemon owns the file: it reads it when the factory opens and writes it
//! (atomically) whenever something here changes. Before the store kept
//! projects, they stood in it: [`before`] reads those once.

mod before;

use crate::at_once::{AtOnce, Kept};
use anyhow::Context;
use before::AsWritten;
use forge_core::Slug;
use forge_core::github::Repo;
use forge_core::permissions::{Grant, RuleError, RuleSource};
use forge_store::projects::Before;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE: &str = "local.toml";

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LocalToml {
    /// Folders that were linked and aren't now. Bots may have committed
    /// there, so `trust` still counts them, and written of what's in them,
    /// so `redaction` still hides their `.env` values.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub once_linked: Vec<PathBuf>,
    /// How many bots work at once here, once you set it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bots_at_once: Option<Kept>,
    pub folders: BTreeMap<Slug, FolderEntry>,
    /// Personal grants per bot: "always for this bot on this Mac".
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub grants: BTreeMap<Slug, Vec<Grant>>,
}

impl LocalToml {
    /// Remember each folder that was linked `before`, and isn't now.
    fn remember_left(&mut self, before: &BTreeMap<Slug, FolderEntry>) {
        for FolderEntry { path, .. } in before.values() {
            if !self.once_linked.contains(path) {
                self.once_linked.push(path.clone());
            }
        }
        let linked = &self.folders;
        self.once_linked
            .retain(|at| linked.values().all(|f| f.path != *at));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderEntry {
    /// The checkout on this Mac.
    pub path: PathBuf,
    /// Its repository on GitHub, once you connected it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github: Option<Repo>,
    /// How its cards' copies are made and checked; not written while it's as it comes.
    #[serde(default, skip_serializing_if = "Copying::is_default")]
    pub copying: Copying,
}

/// How the copies its cards work in are made of a folder, and what's
/// checked before their work comes into it (spec §7.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Copying {
    /// Whether a card gets one, and doesn't work in the folder itself.
    pub copies: bool,
    /// What Git ignores in the folder and a copy is to have all the same.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bring: Vec<String>,
    /// The commands that have to pass first, in their order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<String>,
}

impl Copying {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for Copying {
    fn default() -> Self {
        Self {
            copies: true,
            bring: Vec::new(),
            checks: Vec::new(),
        }
    }
}

/// A folder projects may work in, and where it is on this Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub name: Slug,
    pub path: PathBuf,
}

/// Why a folder's link can't be changed as asked.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("no folder `{0}` is linked on this Mac; `pixelbots folder list` shows which are")]
    NotLinked(Slug),
    /// Or one commit there would be an event of each.
    #[error("{} is linked already, as `{name}`; name that one", .path.display())]
    Linked { path: PathBuf, name: Slug },
    #[error(transparent)]
    Write(#[from] anyhow::Error),
}

#[derive(Debug)]
pub struct Local {
    path: PathBuf,
    state: Mutex<LocalToml>,
}

impl Local {
    /// Read `local.toml` in `dir`; a missing file is an empty one. One from
    /// before the store kept projects says what it had of them too: once the
    /// store has it, [`Local::rewrite`] writes the file without it.
    pub fn open(dir: &Path) -> anyhow::Result<(Self, Option<Before>)> {
        let path = dir.join(FILE);
        let written: AsWritten = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| anyhow::anyhow!("{} is invalid: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => AsWritten::default(),
            Err(e) => return Err(e.into()),
        };
        let (state, before) = written.now();
        // A grant that doesn't parse is refused here, not dropped later.
        for (bot, grants) in &state.grants {
            for g in grants {
                g.to_rules(RuleSource::PersonalGrant).map_err(|e| {
                    anyhow::anyhow!("{}: a grant for {bot} is invalid: {e}", path.display())
                })?;
            }
        }
        let local = Self {
            path,
            state: Mutex::new(state),
        };
        if let Some(why) = local.at_once_problem() {
            tracing::warn!(file = %local.path.display(), %why, "bots_at_once isn't heeded");
        }
        Ok((local, before))
    }

    /// Write the file as it's kept now.
    pub fn rewrite(&self) -> anyhow::Result<()> {
        self.update(|_| Ok(()))
    }

    pub fn snapshot(&self) -> LocalToml {
        self.lock().clone()
    }

    /// The folders linked here, by name.
    pub fn folders(&self) -> Vec<Folder> {
        let folder = |(name, entry): (&Slug, &FolderEntry)| Folder {
            name: name.clone(),
            path: entry.path.clone(),
        };
        self.lock().folders.iter().map(folder).collect()
    }

    pub fn folder(&self, name: &Slug) -> Option<Folder> {
        let path = self.lock().folders.get(name)?.path.clone();
        let name = name.clone();
        Some(Folder { name, path })
    }

    /// Say where the folder `name` is on this Mac.
    pub fn link(&self, name: Slug, path: PathBuf) -> Result<Folder, LinkError> {
        self.update(|state| {
            let other = |(n, f): &(&Slug, &FolderEntry)| **n != name && f.path == path;
            if let Some((name, _)) = state.folders.iter().find(other) {
                let name = name.clone();
                return Err(LinkError::Linked { path, name });
            }
            let entry = state.folders.entry(name.clone());
            let entry = entry.or_insert_with(|| FolderEntry {
                path: path.clone(),
                github: None,
                copying: Copying::default(),
            });
            entry.path.clone_from(&path);
            Ok(Folder { name, path })
        })
    }

    /// Forget where the folder `name` is on this Mac, and its GitHub
    /// repository.
    pub fn unlink(&self, name: &Slug) -> Result<Folder, LinkError> {
        self.update(|state| {
            let Some(entry) = state.folders.remove(name) else {
                return Err(LinkError::NotLinked(name.clone()));
            };
            Ok(Folder {
                name: name.clone(),
                path: entry.path,
            })
        })
    }

    /// Where bots work or have worked: each linked folder, and those that
    /// were linked.
    pub fn once_worked_in(&self) -> Vec<PathBuf> {
        let state = self.lock();
        let linked = state.folders.values().map(|f| &f.path);
        linked.chain(&state.once_linked).cloned().collect()
    }

    /// How copies are made of the folder `name`.
    pub fn copying(&self, name: &Slug) -> Copying {
        let state = self.lock();
        let entry = state.folders.get(name);
        entry.map(|f| f.copying.clone()).unwrap_or_default()
    }

    /// Have copies made of the folder `name` as `change` says.
    pub fn change_copying(
        &self,
        name: &Slug,
        change: impl FnOnce(&mut Copying),
    ) -> Result<Copying, LinkError> {
        self.update(|state| {
            let Some(entry) = state.folders.get_mut(name) else {
                return Err(LinkError::NotLinked(name.clone()));
            };
            change(&mut entry.copying);
            Ok(entry.copying.clone())
        })
    }

    /// The GitHub repository of the folder `name`, if you connected one.
    pub fn github(&self, name: &Slug) -> Option<Repo> {
        self.lock().folders.get(name)?.github.clone()
    }

    /// Whether `repo` is a folder's here.
    pub fn is_connected(&self, repo: &Repo) -> bool {
        let state = self.lock();
        let mut repos = state.folders.values().map(|f| f.github.as_ref());
        repos.any(|connected| connected == Some(repo))
    }

    /// The repository on GitHub of the folder `name` is `repo`.
    pub fn connect_github(&self, name: &Slug, repo: Repo) -> Result<(), LinkError> {
        self.update(|state| {
            let Some(entry) = state.folders.get_mut(name) else {
                return Err(LinkError::NotLinked(name.clone()));
            };
            entry.github = Some(repo);
            Ok(())
        })
    }

    /// No folder has a GitHub repository any more.
    pub fn disconnect_github(&self) -> anyhow::Result<()> {
        self.update(|state| {
            for entry in state.folders.values_mut() {
                entry.github = None;
            }
            Ok(())
        })
    }

    /// How many bots work at once here, if you set it.
    pub fn at_once(&self) -> Option<AtOnce> {
        self.lock().bots_at_once.as_ref()?.number()
    }

    /// Why what the file has for that isn't heeded, if it can't be.
    pub fn at_once_problem(&self) -> Option<String> {
        self.lock().bots_at_once.as_ref()?.problem()
    }

    pub fn set_at_once(&self, runs: AtOnce) -> anyhow::Result<()> {
        self.update(|state| {
            state.bots_at_once = Some(Kept::Set(runs));
            Ok(())
        })
    }

    /// Your personal grants for a bot.
    pub fn grants(&self, bot: &Slug) -> Vec<Grant> {
        self.lock().grants.get(bot).cloned().unwrap_or_default()
    }

    /// Add a personal grant for a bot; giving the same one twice keeps one.
    pub fn grant(&self, bot: &Slug, grant: Grant) -> anyhow::Result<()> {
        self.grant_all(bot, [grant])
    }

    /// Add personal grants for a bot in one write: all are kept, or none.
    pub fn grant_all(
        &self,
        bot: &Slug,
        grants: impl IntoIterator<Item = Grant>,
    ) -> anyhow::Result<()> {
        let grants: Vec<Grant> = grants.into_iter().collect();
        for grant in &grants {
            grant
                .to_rules(RuleSource::PersonalGrant)
                .map_err(|e: RuleError| anyhow::anyhow!("{e}"))?;
        }
        self.update(|state| {
            let list = state.grants.entry(bot.clone()).or_default();
            for grant in grants {
                if !list.contains(&grant) {
                    list.push(grant);
                }
            }
            Ok(())
        })
    }

    /// Capture the actual entry, preserving the difference between no entry
    /// and an empty one. Never plan from a stale in-memory local file.
    pub fn rename_grants(&self, bot: &Slug, new: &Slug) -> anyhow::Result<Option<Vec<Grant>>> {
        let state = self.lock();
        self.unchanged(&state)?;
        anyhow::ensure!(
            !state.grants.contains_key(new),
            "`{new}` already has personal grants"
        );
        Ok(state.grants.get(bot).cloned())
    }

    fn unchanged(&self, state: &LocalToml) -> anyhow::Result<()> {
        let parent = self.path.parent().context("local file has no parent")?;
        let (disk, _) = Self::open(parent)?;
        anyhow::ensure!(
            disk.snapshot() == *state,
            "local.toml changed outside Pixelbots; restart forged before renaming"
        );
        Ok(())
    }

    /// Recovery accepts only the captured original or exactly moved entry.
    pub fn rename_bot(
        &self,
        old: &Slug,
        new: &Slug,
        expected: Option<&[Grant]>,
    ) -> anyhow::Result<()> {
        self.update(|state| {
            self.unchanged(state)?;
            let from = state.grants.get(old).map(Vec::as_slice);
            let to = state.grants.get(new).map(Vec::as_slice);
            if from.is_none() && to == expected {
                return Ok(());
            }
            anyhow::ensure!(from == expected && to.is_none(), "personal grants changed since the rename was planned; restore the planned entries before recovery");
            if let Some(grants) = state.grants.remove(old) {
                state.grants.insert(new.clone(), grants);
            }
            Ok(())
        })
    }

    /// Drop every personal grant for the bots with these `ids`, as Forge
    /// makes new ones with them.
    pub fn forget_grants(&self, ids: &[String]) -> anyhow::Result<()> {
        self.update(|state| {
            let stays = |bot: &Slug| !ids.iter().any(|id| id == bot.as_str());
            state.grants.retain(|bot, _| stays(bot));
            Ok(())
        })
    }

    /// Change the state and write the file; nothing changes if `change`
    /// refuses or writing fails.
    fn update<T, E: From<anyhow::Error>>(
        &self,
        change: impl FnOnce(&mut LocalToml) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut state = self.lock();
        let mut next = state.clone();
        let changed = change(&mut next)?;
        next.remember_left(&state.folders);
        self.write(&next)
            .with_context(|| format!("can't write {}", self.path.display()))?;
        *state = next;
        Ok(changed)
    }

    fn write(&self, state: &LocalToml) -> anyhow::Result<()> {
        let text = toml::to_string(state)?;
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(
            &tmp,
            format!("# Written by forged; settings for this Mac only.\n{text}"),
        )?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LocalToml> {
        self.state.lock().expect("local.toml lock poisoned")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slug(s: &str) -> Slug {
        Slug::new(s).unwrap()
    }

    /// The settings in `dir`, which are none from before.
    fn open(dir: &Path) -> Local {
        let (local, before) = Local::open(dir).unwrap();
        assert_eq!(before, None);
        local
    }

    fn paths(local: &Local) -> Vec<String> {
        let mut at = local.once_worked_in();
        at.sort();
        at.iter().map(|at| at.display().to_string()).collect()
    }

    #[test]
    fn links_folders_and_remembers_them() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        assert_eq!(local.folders(), []);
        let app = local.link(slug("app"), "/code/app".into()).unwrap();
        let web = local.link(slug("web"), "/code/web".into()).unwrap();

        let again = open(dir.path());
        assert_eq!(again.folders(), [app.clone(), web]);
        assert_eq!(again.folder(&slug("app")), Some(app));
        assert_eq!(again.folder(&slug("docs")), None);
        let moved = again.link(slug("app"), "/code/app2".into()).unwrap();
        assert_eq!(open(dir.path()).folder(&slug("app")), Some(moved));
    }

    /// Or what's committed there would be an event of each name.
    #[test]
    fn a_folder_has_one_name() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        local.link(slug("app"), "/code/app".into()).unwrap();
        local.link(slug("web"), "/code/web".into()).unwrap();
        for named in ["shop", "web"] {
            let refused = local.link(slug(named), "/code/app".into()).unwrap_err();
            assert_eq!(
                refused.to_string(),
                "/code/app is linked already, as `app`; name that one"
            );
        }
        local.link(slug("app"), "/code/app".into()).unwrap();
        assert_eq!(open(dir.path()).folders().len(), 2);
    }

    #[test]
    fn an_unlinked_folder_is_forgotten_with_its_repository() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        let shop = Repo::parse("acme/shop").unwrap();
        local.link(slug("web"), "/code/web".into()).unwrap();
        local.connect_github(&slug("web"), shop).unwrap();
        let refused = local.unlink(&slug("docs")).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "no folder `docs` is linked on this Mac; `pixelbots folder list` shows which are"
        );

        let gone = local.unlink(&slug("web")).unwrap();
        assert_eq!(gone.path, PathBuf::from("/code/web"));
        let again = open(dir.path());
        assert_eq!(again.folders(), []);
        again.link(slug("web"), "/code/web".into()).unwrap();
        assert_eq!(again.github(&slug("web")), None, "forgotten with its link");
    }

    /// A folder counts as bots' after its link is gone or names another
    /// one.
    #[test]
    fn a_folder_bots_worked_in_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        local.link(slug("app"), "/code/desk".into()).unwrap();
        for docs in ["/code/docs", "/code/docs2"] {
            local.link(slug("docs"), docs.into()).unwrap();
        }
        let all = ["/code/desk", "/code/docs", "/code/docs2"];
        assert_eq!(paths(&open(dir.path())), all);
        for name in ["docs", "app"] {
            local.unlink(&slug(name)).unwrap();
        }
        assert_eq!(paths(&open(dir.path())), all);
        local.link(slug("shop"), "/code/desk".into()).unwrap();
        assert_eq!(paths(&open(dir.path())), all, "listed once");
    }

    #[test]
    fn a_change_that_cant_be_written_changes_nothing_and_names_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        for name in ["app", "web"] {
            let path = format!("/code/{name}").into();
            local.link(slug(name), path).unwrap();
        }
        let before = local.snapshot();
        let in_the_way = dir.path().join("local.toml.tmp");
        std::fs::create_dir(&in_the_way).unwrap();
        let refused = local.unlink(&slug("web")).unwrap_err();
        assert!(matches!(refused, LinkError::Write(_)), "{refused}");
        let named = format!("can't write {}", dir.path().join(FILE).display());
        assert!(refused.to_string().starts_with(&named), "{refused}");
        assert_eq!(local.snapshot(), before);
        assert_eq!(open(dir.path()).snapshot(), before);
    }

    #[test]
    fn a_folders_repository_stays_until_you_disconnect() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        let shop = Repo::parse("acme/shop").unwrap();
        local
            .connect_github(&slug("app"), shop.clone())
            .unwrap_err();
        local.link(slug("app"), "/code/app".into()).unwrap();
        local.connect_github(&slug("app"), shop.clone()).unwrap();
        local.link(slug("app"), "/code/app2".into()).unwrap();
        let again = open(dir.path());
        assert_eq!(again.github(&slug("app")), Some(shop.clone()));
        assert!(again.is_connected(&shop));
        again.disconnect_github().unwrap();
        assert_eq!(open(dir.path()).github(&slug("app")), None);
    }

    #[test]
    fn refuses_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        for text in [
            "surprise = 1\n",
            "[folders.app]\npath = \"/code/app\"\nsurprise = 1\n",
            "[folders.app]\npath = \"/code/app\"\ncopying = { surprise = 1 }\n",
        ] {
            std::fs::write(dir.path().join(FILE), text).unwrap();
            Local::open(dir.path()).unwrap_err();
        }
    }

    /// Copies are made of a folder until you turn them off, and what they
    /// bring along stays when the folder moves.
    #[test]
    fn how_copies_are_made_of_a_folder_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        std::fs::write(&file, "[folders.app]\npath = \"/code/app\"\n").unwrap();
        let local = open(dir.path());
        let app = slug("app");
        assert_eq!(local.copying(&app), Copying::default());
        assert!(local.copying(&app).copies);
        local.rewrite().unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("copying"), "only what you changed: {text}");

        let brought = vec![".env".to_string()];
        let changed = local.change_copying(&app, |c| c.bring.clone_from(&brought));
        assert_eq!(changed.unwrap().bring, brought);
        let checks = vec!["cargo test".to_string()];
        let change = |c: &mut Copying| (c.copies, c.checks) = (false, checks.clone());
        local.change_copying(&app, change).unwrap();
        local.link(app.clone(), "/code/app2".into()).unwrap();
        let kept = Copying {
            copies: false,
            bring: brought,
            checks,
        };
        assert_eq!(open(dir.path()).copying(&app), kept);
        local.change_copying(&slug("web"), |_| ()).unwrap_err();
    }

    #[test]
    fn grants_are_kept_per_bot_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        let dev = slug("developer");
        let cargo = Grant::Command {
            rule: "cargo test …".into(),
            mode: forge_core::permissions::Mode::Always,
        };
        local.grant(&dev, cargo.clone()).unwrap();
        local.grant(&dev, cargo.clone()).unwrap();
        local
            .grant(
                &dev,
                Grant::Command {
                    rule: "a && b".into(),
                    mode: forge_core::permissions::Mode::Always,
                },
            )
            .unwrap_err();
        assert_eq!(local.grants(&dev), std::slice::from_ref(&cargo));
        assert!(local.grants(&slug("qa")).is_empty());

        let again = open(dir.path());
        assert_eq!(again.grants(&dev), [cargo]);
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(text.contains("[[grants.developer]]"), "{text}");

        let bad = text.replace("cargo test …", "cargo test && rm -rf x");
        std::fs::write(dir.path().join(FILE), bad).unwrap();
        let refused = Local::open(dir.path()).unwrap_err().to_string();
        assert!(
            refused.contains("a grant for developer is invalid"),
            "{refused}"
        );
    }

    #[test]
    fn renaming_moves_grants_exactly_and_never_combines_identities() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        let (old, new) = (slug("developer"), slug("backend-developer"));
        let grant = Grant::Command {
            rule: "cargo test …".into(),
            mode: forge_core::permissions::Mode::Always,
        };
        local.grant(&old, grant.clone()).unwrap();
        local.grant(&new, grant.clone()).unwrap();
        local
            .rename_bot(&old, &new, Some(std::slice::from_ref(&grant)))
            .unwrap_err();
        assert_eq!(local.grants(&old), std::slice::from_ref(&grant));
        local.forget_grants(&[new.to_string()]).unwrap();
        local
            .rename_bot(&old, &new, Some(std::slice::from_ref(&grant)))
            .unwrap();
        let again = open(dir.path());
        again
            .rename_bot(&old, &new, Some(std::slice::from_ref(&grant)))
            .unwrap();
        assert!(again.grants(&old).is_empty());
        assert_eq!(again.grants(&new), [grant]);
    }

    #[test]
    fn recovery_never_inherits_new_or_changed_grants() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        let (old, new) = (slug("old"), slug("new"));
        let grant = Grant::Command {
            rule: "cargo test …".into(),
            mode: forge_core::permissions::Mode::Always,
        };
        let absent = local.rename_grants(&old, &new).unwrap();
        local.grant(&new, grant.clone()).unwrap();
        assert!(local.rename_bot(&old, &new, absent.as_deref()).is_err());
        local.forget_grants(&[new.to_string()]).unwrap();
        local.grant(&old, grant.clone()).unwrap();
        let expected = local.rename_grants(&old, &new).unwrap();
        local
            .grant(
                &old,
                Grant::Command {
                    rule: "git push …".into(),
                    mode: forge_core::permissions::Mode::Always,
                },
            )
            .unwrap();
        assert!(local.rename_bot(&old, &new, expected.as_deref()).is_err());
        assert!(local.grants(&new).is_empty());
        local.forget_grants(&[old.to_string()]).unwrap();
        assert!(local.rename_bot(&old, &new, expected.as_deref()).is_err());
        local.grant(&new, grant).unwrap();
        local.rename_bot(&old, &new, expected.as_deref()).unwrap();
        // Disk changes after planning must not be overwritten by the cache.
        let (external, _) = Local::open(dir.path()).unwrap();
        external
            .grant(
                &new,
                Grant::Command {
                    rule: "rm …".into(),
                    mode: forge_core::permissions::Mode::Always,
                },
            )
            .unwrap();
        assert!(local.rename_bot(&old, &new, expected.as_deref()).is_err());
    }

    #[test]
    fn grants_given_together_are_all_kept_or_none() {
        use forge_core::approval::ReadCodeAsk;
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        let lead = slug("lead");
        let bad = Grant::Command {
            rule: "a && b".into(),
            mode: forge_core::permissions::Mode::Always,
        };
        let with_a_bad_one = ReadCodeAsk::grants().into_iter().chain([bad]);
        local.grant_all(&lead, with_a_bad_one).unwrap_err();
        assert!(local.grants(&lead).is_empty());

        for _twice in 0..2 {
            local.grant_all(&lead, ReadCodeAsk::grants()).unwrap();
        }
        assert_eq!(open(dir.path()).grants(&lead), ReadCodeAsk::grants());
    }

    #[test]
    fn a_grant_for_an_mcp_tool_is_kept_for_that_tool() {
        let dir = tempfile::tempdir().unwrap();
        let local = open(dir.path());
        let dev = slug("developer");
        let create = Grant::Mcp {
            server: "github".into(),
            tool: "create_issue".into(),
            mode: forge_core::permissions::Mode::Always,
        };
        local.grant(&dev, create.clone()).unwrap();
        let again = open(dir.path());
        assert_eq!(again.grants(&dev), [create]);
    }
}
