//! `local.toml`: a factory's settings that belong to this Mac, not to Git
//! (spec §4, §8.5, §14.4): project paths and their GitHub repositories,
//! because they differ per person, which project is the default here, and
//! personal grants, which are never shared. Later also local automation
//! switches and trust records.
//!
//! The daemon owns the file: it reads it when the factory opens and writes it
//! (atomically) whenever something here changes.

use anyhow::Context;
use forge_core::Slug;
use forge_core::github::Repo;
use forge_core::permissions::{Grant, RuleError, RuleSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE: &str = "local.toml";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalToml {
    /// The project interactive runs work in when nothing else is said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_project: Option<Slug>,
    /// Folders that were a project's and are no project's now. Bots may
    /// have committed there, so `trust` still counts them, and written of
    /// what's in them, so `redaction` still hides their `.env` values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub once_linked: Vec<PathBuf>,
    #[serde(default)]
    pub projects: BTreeMap<Slug, ProjectEntry>,
    /// Personal grants per bot: "always for this bot on this Mac".
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub grants: BTreeMap<Slug, Vec<Grant>>,
}

impl LocalToml {
    /// Remember each folder that was a project's `before`, and is none's now.
    fn remember_left(&mut self, before: &BTreeMap<Slug, ProjectEntry>) {
        for ProjectEntry { path, .. } in before.values() {
            if !self.once_linked.contains(path) {
                self.once_linked.push(path.clone());
            }
        }
        let linked = &self.projects;
        self.once_linked
            .retain(|at| linked.values().all(|p| p.path != *at));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectEntry {
    /// The checkout on this Mac.
    pub path: PathBuf,
    /// Its repository on GitHub, once you connected it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github: Option<Repo>,
}

/// A project and where it is on this Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: Slug,
    pub path: PathBuf,
}

/// Why a project's link can't be changed as asked.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("no project `{0}` is linked on this Mac; `forge project list` shows which are")]
    NotLinked(Slug),
    #[error(
        "`{0}` is the default project; make another one the default first, with `forge project \
         default`"
    )]
    IsDefault(Slug),
    #[error(transparent)]
    Write(#[from] anyhow::Error),
}

#[derive(Debug)]
pub struct Local {
    path: PathBuf,
    state: Mutex<LocalToml>,
}

impl Local {
    /// Read `local.toml` in `dir`; a missing file is an empty one.
    pub fn open(dir: &Path) -> anyhow::Result<Self> {
        let path = dir.join(FILE);
        let state: LocalToml = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| anyhow::anyhow!("{} is invalid: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => LocalToml::default(),
            Err(e) => return Err(e.into()),
        };
        // A grant that doesn't parse is refused here, not dropped later.
        for (bot, grants) in &state.grants {
            for g in grants {
                g.to_rules(RuleSource::PersonalGrant).map_err(|e| {
                    anyhow::anyhow!("{}: a grant for {bot} is invalid: {e}", path.display())
                })?;
            }
        }
        Ok(Self {
            path,
            state: Mutex::new(state),
        })
    }

    pub fn snapshot(&self) -> LocalToml {
        self.lock().clone()
    }

    pub fn projects(&self) -> Vec<Project> {
        self.lock()
            .projects
            .iter()
            .map(|(id, p)| Project {
                id: id.clone(),
                path: p.path.clone(),
            })
            .collect()
    }

    /// The project runs work in by default: the one named as default, else
    /// the only one linked.
    pub fn default_project(&self) -> Option<Project> {
        let state = self.lock();
        let id = match &state.default_project {
            Some(id) => id.clone(),
            None if state.projects.len() == 1 => state.projects.keys().next()?.clone(),
            None => return None,
        };
        let entry = state.projects.get(&id)?;
        Some(Project {
            id,
            path: entry.path.clone(),
        })
    }

    /// Link a project to a folder on this Mac. The first project linked
    /// becomes the default.
    pub fn link(&self, id: Slug, path: PathBuf) -> anyhow::Result<Project> {
        self.update(|state| {
            if state.projects.is_empty() && state.default_project.is_none() {
                state.default_project = Some(id.clone());
            }
            let entry = state.projects.entry(id.clone());
            let entry = entry.or_insert_with(|| ProjectEntry {
                path: path.clone(),
                github: None,
            });
            entry.path.clone_from(&path);
            Ok(Project { id, path })
        })
    }

    /// Forget where project `id` is on this Mac, and its GitHub repository.
    /// The default one goes only as the last: which project gets the work
    /// that names none is yours to choose.
    pub fn unlink(&self, id: &Slug) -> Result<Project, LinkError> {
        self.update(|state| {
            let Some(entry) = state.projects.remove(id) else {
                return Err(LinkError::NotLinked(id.clone()));
            };
            if state.default_project.as_ref() == Some(id) {
                if !state.projects.is_empty() {
                    return Err(LinkError::IsDefault(id.clone()));
                }
                state.default_project = None;
            }
            Ok(Project {
                id: id.clone(),
                path: entry.path,
            })
        })
    }

    /// Where bots work or have worked: the folder of each linked project,
    /// and those that were one's.
    pub fn folders(&self) -> Vec<PathBuf> {
        let state = self.lock();
        let linked = state.projects.values().map(|p| &p.path);
        linked.chain(&state.once_linked).cloned().collect()
    }

    /// Make project `id`, linked here, the one runs work in by default.
    pub fn make_default(&self, id: &Slug) -> Result<Project, LinkError> {
        self.update(|state| {
            let Some(entry) = state.projects.get(id) else {
                return Err(LinkError::NotLinked(id.clone()));
            };
            state.default_project = Some(id.clone());
            Ok(Project {
                id: id.clone(),
                path: entry.path.clone(),
            })
        })
    }

    /// The GitHub repository of project `id`, if you connected one.
    pub fn github(&self, id: &Slug) -> Option<Repo> {
        self.lock().projects.get(id)?.github.clone()
    }

    /// Whether `repo` is a project's here.
    pub fn is_connected(&self, repo: &Repo) -> bool {
        let state = self.lock();
        let mut repos = state.projects.values().map(|p| p.github.as_ref());
        repos.any(|connected| connected == Some(repo))
    }

    /// Project `id`'s repository on GitHub is `repo`.
    pub fn connect_github(&self, id: &Slug, repo: Repo) -> anyhow::Result<()> {
        self.update(|state| {
            let Some(entry) = state.projects.get_mut(id) else {
                anyhow::bail!("no project `{id}` is linked on this Mac");
            };
            entry.github = Some(repo);
            Ok(())
        })
    }

    /// No project has a GitHub repository any more.
    pub fn disconnect_github(&self) -> anyhow::Result<()> {
        self.update(|state| {
            for entry in state.projects.values_mut() {
                entry.github = None;
            }
            Ok(())
        })
    }

    /// Your personal grants for a bot.
    pub fn grants(&self, bot: &Slug) -> Vec<Grant> {
        self.lock().grants.get(bot).cloned().unwrap_or_default()
    }

    /// Add a personal grant for a bot; giving the same one twice keeps one.
    pub fn grant(&self, bot: &Slug, grant: Grant) -> anyhow::Result<()> {
        grant
            .to_rules(RuleSource::PersonalGrant)
            .map_err(|e: RuleError| anyhow::anyhow!("{e}"))?;
        self.update(|state| {
            let list = state.grants.entry(bot.clone()).or_default();
            if !list.contains(&grant) {
                list.push(grant);
            }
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
        next.remember_left(&state.projects);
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

    #[test]
    fn links_projects_and_remembers_them() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::open(dir.path()).unwrap();
        assert_eq!(local.default_project(), None);

        local.link(slug("app"), "/code/app".into()).unwrap();
        local.link(slug("web"), "/code/web".into()).unwrap();
        assert_eq!(local.default_project().unwrap().id, slug("app"));

        let again = Local::open(dir.path()).unwrap();
        assert_eq!(again.projects().len(), 2);
        assert_eq!(
            again.default_project().unwrap().path,
            PathBuf::from("/code/app")
        );
    }

    #[test]
    fn the_default_is_any_linked_project_and_is_written_down() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::open(dir.path()).unwrap();
        local.link(slug("app"), "/code/app".into()).unwrap();
        local.link(slug("web"), "/code/web".into()).unwrap();

        let made = local.make_default(&slug("web")).unwrap();
        assert_eq!(made.path, PathBuf::from("/code/web"));
        let again = Local::open(dir.path()).unwrap();
        assert_eq!(again.default_project(), Some(made));

        let refused = again.make_default(&slug("docs")).unwrap_err();
        assert!(matches!(refused, LinkError::NotLinked(_)), "{refused}");
        assert_eq!(
            refused.to_string(),
            "no project `docs` is linked on this Mac; `forge project list` shows which are"
        );
        assert_eq!(
            Local::open(dir.path())
                .unwrap()
                .default_project()
                .unwrap()
                .id,
            slug("web"),
            "a refusal changes nothing"
        );
    }

    #[test]
    fn an_unlinked_project_is_forgotten_and_the_default_goes_last() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::open(dir.path()).unwrap();
        let shop = Repo::parse("acme/shop").unwrap();
        for id in ["app", "web"] {
            local.link(slug(id), format!("/code/{id}").into()).unwrap();
            local.connect_github(&slug(id), shop.clone()).unwrap();
        }
        let refused = local.unlink(&slug("docs")).unwrap_err();
        assert!(matches!(refused, LinkError::NotLinked(_)), "{refused}");
        let refused = local.unlink(&slug("app")).unwrap_err();
        assert!(matches!(refused, LinkError::IsDefault(_)), "{refused}");
        assert_eq!(
            refused.to_string(),
            "`app` is the default project; make another one the default first, with `forge \
             project default`"
        );
        assert_eq!(Local::open(dir.path()).unwrap().projects().len(), 2);

        let gone = local.unlink(&slug("web")).unwrap();
        assert_eq!(gone.path, PathBuf::from("/code/web"));
        let again = Local::open(dir.path()).unwrap();
        assert_eq!(again.default_project().unwrap().id, slug("app"));
        assert_eq!(again.projects().len(), 1);
        again.link(slug("web"), "/code/web".into()).unwrap();
        assert_eq!(again.github(&slug("web")), None, "forgotten with its link");

        again.unlink(&slug("web")).unwrap();
        again.unlink(&slug("app")).unwrap();
        let empty = Local::open(dir.path()).unwrap();
        assert_eq!(empty.snapshot().default_project, None);
        empty.link(slug("docs"), "/code/docs".into()).unwrap();
        assert_eq!(
            empty.default_project().unwrap().id,
            slug("docs"),
            "the first one linked is the default again"
        );
    }

    /// A project's folder counts as bots' after its link is gone or names
    /// another one; one that two projects share is listed once it's
    /// neither's.
    #[test]
    fn a_folder_bots_worked_in_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::open(dir.path()).unwrap();
        let folders = || {
            let mut at = Local::open(dir.path()).unwrap().folders();
            at.sort();
            at.into_iter()
                .map(|at| at.display().to_string())
                .collect::<Vec<_>>()
        };
        for id in ["app", "docs", "web"] {
            local.link(slug(id), "/code/desk".into()).unwrap();
        }
        local.unlink(&slug("web")).unwrap();
        assert_eq!(local.snapshot().once_linked, Vec::<PathBuf>::new());
        local.link(slug("docs"), "/code/docs".into()).unwrap();
        local.link(slug("docs"), "/code/docs2".into()).unwrap();
        assert_eq!(folders(), ["/code/desk", "/code/docs", "/code/docs2"]);
        local.unlink(&slug("docs")).unwrap();
        local.unlink(&slug("app")).unwrap();
        assert_eq!(folders(), ["/code/desk", "/code/docs", "/code/docs2"]);
        local.link(slug("app"), "/code/desk".into()).unwrap();
        assert_eq!(folders(), ["/code/desk", "/code/docs", "/code/docs2"]);
    }

    #[test]
    fn a_change_that_cant_be_written_changes_nothing_and_names_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::open(dir.path()).unwrap();
        for id in ["app", "web"] {
            local.link(slug(id), format!("/code/{id}").into()).unwrap();
        }
        let before = local.snapshot();
        let in_the_way = dir.path().join("local.toml.tmp");
        std::fs::create_dir(&in_the_way).unwrap();
        let refused = local.unlink(&slug("web")).unwrap_err();
        assert!(matches!(refused, LinkError::Write(_)), "{refused}");
        let named = format!("can't write {}", dir.path().join(FILE).display());
        assert!(refused.to_string().starts_with(&named), "{refused}");
        assert_eq!(local.snapshot(), before);
        assert_eq!(Local::open(dir.path()).unwrap().snapshot(), before);
    }

    #[test]
    fn a_projects_repository_stays_until_you_disconnect() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::open(dir.path()).unwrap();
        let shop = Repo::parse("acme/shop").unwrap();
        local
            .connect_github(&slug("app"), shop.clone())
            .unwrap_err();
        local.link(slug("app"), "/code/app".into()).unwrap();
        local.connect_github(&slug("app"), shop.clone()).unwrap();
        local.link(slug("app"), "/code/app2".into()).unwrap();
        let again = Local::open(dir.path()).unwrap();
        assert_eq!(again.github(&slug("app")), Some(shop));
        assert_eq!(
            again.default_project().unwrap().path,
            PathBuf::from("/code/app2")
        );
        again.disconnect_github().unwrap();
        assert_eq!(Local::open(dir.path()).unwrap().github(&slug("app")), None);
    }

    #[test]
    fn refuses_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), "surprise = 1\n").unwrap();
        Local::open(dir.path()).unwrap_err();
    }

    #[test]
    fn grants_are_kept_per_bot_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::open(dir.path()).unwrap();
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

        let again = Local::open(dir.path()).unwrap();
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
    fn a_grant_for_an_mcp_tool_is_kept_for_that_tool() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::open(dir.path()).unwrap();
        let dev = slug("developer");
        let create = Grant::Mcp {
            server: "github".into(),
            tool: "create_issue".into(),
            mode: forge_core::permissions::Mode::Always,
        };
        local.grant(&dev, create.clone()).unwrap();
        let again = Local::open(dir.path()).unwrap();
        assert_eq!(again.grants(&dev), [create]);
    }
}
