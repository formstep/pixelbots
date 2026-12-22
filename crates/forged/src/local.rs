//! `local.toml`: a factory's settings that belong to this Mac, not to Git
//! (spec §4, §8.5, §14.4): project paths and their GitHub repositories,
//! because they differ per person, which project is the default here, and
//! personal grants, which are never shared. Later also local automation
//! switches and trust records.
//!
//! The daemon owns the file: it reads it when the factory opens and writes it
//! (atomically) whenever something here changes.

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
    #[serde(default)]
    pub projects: BTreeMap<Slug, ProjectEntry>,
    /// Personal grants per bot: "always for this bot on this Mac".
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub grants: BTreeMap<Slug, Vec<Grant>>,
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

/// Why a project can't be made the default.
#[derive(Debug, thiserror::Error)]
pub enum DefaultError {
    #[error("no project `{0}` is linked on this Mac; link it with `forge project link`")]
    NotLinked(Slug),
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
        })?;
        Ok(Project { id, path })
    }

    /// Make project `id`, linked here, the one runs work in by default.
    pub fn make_default(&self, id: &Slug) -> Result<Project, DefaultError> {
        let Some(path) = self.lock().projects.get(id).map(|p| p.path.clone()) else {
            return Err(DefaultError::NotLinked(id.clone()));
        };
        self.update(|state| state.default_project = Some(id.clone()))?;
        Ok(Project {
            id: id.clone(),
            path,
        })
    }

    /// The GitHub repository of project `id`, if you connected one.
    pub fn github(&self, id: &Slug) -> Option<Repo> {
        self.lock().projects.get(id)?.github.clone()
    }

    /// Project `id`'s repository on GitHub is `repo`.
    pub fn connect_github(&self, id: &Slug, repo: Repo) -> anyhow::Result<()> {
        if !self.lock().projects.contains_key(id) {
            anyhow::bail!("no project `{id}` is linked on this Mac");
        }
        self.update(|state| {
            if let Some(entry) = state.projects.get_mut(id) {
                entry.github = Some(repo);
            }
        })
    }

    /// No project has a GitHub repository any more.
    pub fn disconnect_github(&self) -> anyhow::Result<()> {
        self.update(|state| {
            for entry in state.projects.values_mut() {
                entry.github = None;
            }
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
        })
    }

    /// Change the state and write the file; nothing changes if writing fails.
    fn update(&self, change: impl FnOnce(&mut LocalToml)) -> anyhow::Result<()> {
        let mut state = self.lock();
        let mut next = state.clone();
        change(&mut next);
        let text = toml::to_string(&next)?;
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(
            &tmp,
            format!("# Written by forged; settings for this Mac only.\n{text}"),
        )?;
        std::fs::rename(&tmp, &self.path)?;
        *state = next;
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
        assert!(matches!(refused, DefaultError::NotLinked(_)), "{refused}");
        assert_eq!(
            refused.to_string(),
            "no project `docs` is linked on this Mac; link it with `forge project link`"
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
