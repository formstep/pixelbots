//! `local.toml` as it's read: as it is now, or as it was before the store
//! kept projects (ADR 46), when each linked project had a folder and one
//! was the default.

use super::{FolderEntry, LocalToml};
use crate::at_once::Kept;
use forge_core::Slug;
use forge_core::permissions::Grant;
use forge_store::projects::Before;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct AsWritten {
    once_linked: Vec<PathBuf>,
    bots_at_once: Option<Kept>,
    folders: BTreeMap<Slug, FolderEntry>,
    grants: BTreeMap<Slug, Vec<Grant>>,
    /// Before: the project that work which named none was for.
    default_project: Option<Slug>,
    /// Before: each linked project's folder.
    projects: BTreeMap<Slug, FolderEntry>,
}

impl AsWritten {
    /// The settings as they're kept now, and what they said of projects
    /// if they're from before.
    pub(super) fn now(self) -> (LocalToml, Option<Before>) {
        let Self {
            once_linked,
            bots_at_once,
            mut folders,
            grants,
            default_project,
            projects,
        } = self;
        let before = (default_project.is_some() || !projects.is_empty()).then(|| {
            let default = match default_project {
                Some(id) => Some(id).filter(|id| projects.contains_key(id)),
                None if projects.len() == 1 => projects.keys().next().cloned(),
                None => None,
            };
            Before {
                folders: folders_of(&projects, default.as_ref(), &mut folders),
                default,
            }
        });
        let now = LocalToml {
            once_linked,
            bots_at_once,
            folders,
            grants,
        };
        (now, before)
    }
}

/// Make a folder of each path that `projects` had, and say which is whose.
/// Projects with one path share its folder, named after the `default` one
/// if that's among them, else after the first.
fn folders_of(
    projects: &BTreeMap<Slug, FolderEntry>,
    default: Option<&Slug>,
    folders: &mut BTreeMap<Slug, FolderEntry>,
) -> BTreeMap<Slug, Slug> {
    let default = default.and_then(|id| projects.get_key_value(id));
    let mut named = BTreeMap::new();
    for (id, entry) in default.into_iter().chain(projects) {
        let there = folders.iter_mut().find(|(_, f)| f.path == entry.path);
        let folder = if let Some((folder, kept)) = there {
            if kept.github.is_none() {
                kept.github.clone_from(&entry.github);
            }
            folder.clone()
        } else {
            folders.insert(id.clone(), entry.clone());
            id.clone()
        };
        named.insert(id.clone(), folder);
    }
    named
}

#[cfg(test)]
mod tests {
    use crate::local::{FILE, Local};
    use forge_core::Slug;
    use std::path::PathBuf;

    fn slug(s: &str) -> Slug {
        Slug::new(s).expect(s)
    }

    const OLD: &str = r#"default_project = "shop"
once_linked = ["/code/old"]

[projects.api]
path = "/code/shop"
github = "acme/shop"

[projects.docs]
path = "/code/docs"

[projects.shop]
path = "/code/shop"

[[grants.developer]]
kind = "command"
rule = "cargo test …"
mode = "always"
"#;

    /// `api` and `shop` had one folder: it's named after the default, and
    /// keeps the repository that one of them was connected to.
    #[test]
    fn the_projects_of_an_older_file_become_folders() {
        let dir = tempfile::tempdir().expect("a folder");
        std::fs::write(dir.path().join(FILE), OLD).expect("written");
        let (local, before) = Local::open(dir.path()).expect("it's read");
        let before = before.expect("it's an older one");
        assert_eq!(before.default, Some(slug("shop")));
        let folders = [("api", "shop"), ("docs", "docs"), ("shop", "shop")];
        let folders = folders.map(|(project, folder)| (slug(project), slug(folder)));
        assert_eq!(before.folders, folders.into());
        let found = |local: &Local| {
            let folders = local.folders().into_iter();
            folders
                .map(|f| (f.name.to_string(), f.path))
                .collect::<Vec<_>>()
        };
        let there = [("docs", "/code/docs"), ("shop", "/code/shop")];
        let there = there.map(|(name, at)| (name.to_string(), PathBuf::from(at)));
        assert_eq!(found(&local), there);

        local.rewrite().expect("written");
        let (again, before) = Local::open(dir.path()).expect("it's read");
        assert_eq!(before, None, "it's as it's kept now");
        assert_eq!(again.snapshot(), local.snapshot());
        assert_eq!(found(&again), there);
        let repo = again.github(&slug("shop")).expect("connected");
        assert_eq!(repo.to_string(), "acme/shop");
        assert_eq!(again.grants(&slug("developer")).len(), 1);
        assert!(again.once_worked_in().contains(&"/code/old".into()));
    }

    #[test]
    fn an_older_files_default_is_the_one_it_names_or_the_only_one() {
        let only = "[projects.app]\npath = \"/code/app\"\n";
        let two = format!("{only}[projects.web]\npath = \"/code/web\"\n");
        let gone = format!("default_project = \"web\"\n{only}");
        for (text, default) in [(only, Some("app")), (&two, None), (&gone, None)] {
            let dir = tempfile::tempdir().expect("a folder");
            std::fs::write(dir.path().join(FILE), text).expect("written");
            let (_, before) = Local::open(dir.path()).expect("it's read");
            assert_eq!(before.expect("an older one").default, default.map(slug));
        }
    }
}
