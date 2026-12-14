//! `local.toml`: a factory's settings that belong to this Mac, not to Git
//! (spec §4, §14.4). Project paths live here, because they differ per person;
//! later also personal grants, local automation switches and trust records.
//!
//! The daemon owns the file: it reads it when the factory opens and writes it
//! (atomically) whenever something here changes.

use forge_core::Slug;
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectEntry {
    /// The checkout on this Mac.
    pub path: PathBuf,
}

/// A project and where it is on this Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: Slug,
    pub path: PathBuf,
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
        let state = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| anyhow::anyhow!("{} is invalid: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => LocalToml::default(),
            Err(e) => return Err(e.into()),
        };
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
            state
                .projects
                .insert(id.clone(), ProjectEntry { path: path.clone() });
        })?;
        Ok(Project { id, path })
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
    fn refuses_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), "surprise = 1\n").unwrap();
        Local::open(dir.path()).unwrap_err();
    }
}
