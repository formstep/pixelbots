//! `folder.*`: the folders on this Mac that projects may work in, and where
//! each is (spec §4.4, §14.4). They live in `local.toml`, never in Git nor
//! in the store, which only knows their names.

use super::{Failure, host};
use crate::copies::bring;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::local::{Copying, Folder, LinkError};
use crate::workspace::Workspace;
use crate::worktrees;
use forge_core::Slug;
use forge_core::github::Repo;
use forge_core::workflow::WorkflowStatus;
use forge_proto::{
    FactoryParams, FolderChangeParams, FolderInfo, FolderLinkParams, FolderUnlinkParams, NewFolder,
};
use forge_store::{Connection, StoreError, Tx, pulls, routines, runs, workflow_runs};
use serde_json::json;
use std::path::{Path, PathBuf};

pub fn list(daemon: &Daemon, p: &FactoryParams) -> Result<Vec<FolderInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let folders = host.local.folders();
    Ok(folders.iter().map(|folder| info(&host, folder)).collect())
}

pub async fn link(daemon: &Daemon, p: FolderLinkParams) -> Result<FolderInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let Folder { name, path } = checked(daemon, &host.path, &p.folder)?;
    let _one_at_a_time = host.places.lock().await;
    let was = host.local.folder(&name);
    let moves = was.as_ref().is_some_and(|was| was.path != path);
    if moves && let Some(open) = still_open(&host, projects_in(&host, &name)).await? {
        return Err(Failure::conflict(format!(
            "{open}; the folder `{name}` can be elsewhere once nothing works in it"
        )));
    }
    let folder = host.local.link(name, path)?;
    let (named, new) = (folder.name.to_string(), was.as_ref() != Some(&folder));
    let data = json!({ "folder": folder.name, "path": folder.path.display().to_string() });
    host.write(daemon.now_ms(), move |tx| {
        if new {
            // Routines start for what's committed there from now on.
            routines::forget_refs(tx, &named)?;
        }
        tx.event("folder.linked", "factory", data)?;
        Ok(())
    })
    .await?;
    Ok(info(&host, &folder))
}

/// Forget where a folder is on this Mac. What's in it stays.
pub async fn unlink(daemon: &Daemon, p: FolderUnlinkParams) -> Result<FolderInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let name = slug(&p.name)?;
    let _one_at_a_time = host.places.lock().await;
    let projects = projects_in(&host, &name);
    if let Some(project) = projects.first() {
        let all: Vec<String> = projects.iter().map(|p| format!("`{p}`")).collect();
        let work = match all.as_slice() {
            [one] => format!("the project {one} works"),
            all => format!("the projects {} work", all.join(", ")),
        };
        return Err(Failure::conflict(format!(
            "{work} in the folder `{name}`; give each another first, as with `pixelbots project \
             change {project} --folder <name>`, or `--folder none`",
        )));
    }
    let as_it_was = host.local.folder(&name).map(|folder| info(&host, &folder));
    host.local.unlink(&name)?;
    let named = name.to_string();
    host.write(daemon.now_ms(), move |tx| {
        routines::forget_refs(tx, &named)?;
        tx.event("folder.unlinked", "factory", json!({ "folder": named }))?;
        Ok(())
    })
    .await?;
    as_it_was.ok_or_else(|| LinkError::NotLinked(name).into())
}

/// Change how copies are made of a folder, from the next one on, and what's
/// checked before their work comes in. All a copy is to bring along fits
/// and each check can run, or nothing changes.
pub async fn change(daemon: &Daemon, p: FolderChangeParams) -> Result<FolderInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let name = slug(&p.name)?;
    let _one_at_a_time = host.places.lock().await;
    let folder = host.local.folder(&name);
    let folder = folder.ok_or_else(|| LinkError::NotLinked(name.clone()))?;
    if let Some(bring) = &p.bring {
        let env = worktrees::git_env(daemon, &folder.path).await;
        let fits = bring::check(&folder.path, &env, bring).await;
        fits.map_err(Failure::invalid)?;
    }
    for command in p.checks.iter().flatten() {
        if let Some(why) = forge_core::command::unrunnable(command) {
            let command = forge_core::text::shown(command);
            return Err(Failure::invalid(format!(
                "`{command}` can't be a check: {why}"
            )));
        }
    }
    let was = host.local.copying(&name);
    let now = host.local.change_copying(&name, |copying| {
        copying.copies = p.copies.unwrap_or(copying.copies);
        if let Some(bring) = p.bring {
            copying.bring = bring;
        }
        if let Some(checks) = p.checks {
            copying.checks = checks;
        }
    })?;
    if now != was {
        let Copying {
            copies,
            bring,
            checks,
        } = now;
        let data = json!({ "folder": name, "copies": copies, "bring": bring, "checks": checks });
        host.write(daemon.now_ms(), move |tx| {
            tx.event("folder.changed", "factory", data).map(drop)
        })
        .await?;
    }
    Ok(info(&host, &folder))
}

/// `new` as a folder bots may work in: one that's there, and neither in the
/// factory at `factory`, if that's there yet, nor in Forge's data folder.
/// Bots would be refused every file there.
pub(super) fn checked(daemon: &Daemon, factory: &Path, new: &NewFolder) -> Result<Folder, Failure> {
    let name = slug(&new.name)?;
    if name.as_str() == NONE {
        return Err(Failure::invalid(format!(
            "a folder can't be called `{NONE}`: that's what takes a project's folder away"
        )));
    }
    let unfound = |e: std::io::Error| Failure::not_found(format!("{}: {e}", new.path));
    let path = Path::new(&new.path).canonicalize().map_err(unfound)?;
    if !path.is_dir() {
        return Err(Failure::invalid(format!(
            "{} isn't a folder",
            path.display()
        )));
    }
    let data: &PathBuf = &daemon.cfg.data_dir;
    let made = factory.is_dir();
    let guarded = if made { factory } else { data };
    let workspace = Workspace::new(&path, guarded, data).map_err(unfound)?;
    if let Some(what) = workspace.off_limits() {
        let what = if made { what } else { "Forge's data folder" };
        return Err(Failure::invalid(format!(
            "{} is in {what}, where bots never change files; link the folder with your code, or \
             a new empty folder for a new project",
            path.display()
        )));
    }
    Ok(Folder { name, path })
}

/// What `pixelbots project change --folder` takes a project's folder away with.
const NONE: &str = "none";

/// The folder `name`, which a project may name.
pub(super) fn linked(host: &FactoryHost, name: &str) -> Result<Folder, Failure> {
    let folder = Slug::new(name).ok().and_then(|n| host.local.folder(&n));
    folder.ok_or_else(|| {
        let name = forge_core::text::shown(name);
        Failure::not_found(format!(
            "no folder `{name}` is linked on this Mac; link it with `pixelbots folder link {name} \
             <path>`"
        ))
    })
}

/// A folder that has a project to work in it again, or for the first time.
pub(super) struct Begins {
    folder: String,
    github: Option<Repo>,
}

/// Whether work begins in `folder` once `project`, or a new one if none, is
/// there: no other is.
pub(super) fn begins(host: &FactoryHost, folder: &Slug, project: Option<&Slug>) -> Option<Begins> {
    let there = projects_in(host, folder);
    let has_some = there.iter().any(|p| Some(p) != project);
    let stays = project.is_some_and(|p| there.contains(p));
    (!has_some && !stays).then(|| Begins {
        folder: folder.to_string(),
        github: host.local.github(folder),
    })
}

impl Begins {
    /// Nobody watched the folder until now: routines start for what
    /// happens there from now on.
    pub fn forget(&self, tx: &mut Tx<'_>) -> Result<(), StoreError> {
        routines::forget_refs(tx, &self.folder)?;
        match &self.github {
            Some(repo) => pulls::forget_repo(tx, &repo.to_string()),
            None => Ok(()),
        }
    }
}

/// The projects that work in `folder`, the oldest first.
fn projects_in(host: &FactoryHost, folder: &Slug) -> Vec<Slug> {
    let projects = host.projects();
    let there = projects.in_folder(folder);
    there.map(|project| project.name.clone()).collect()
}

/// The work in `projects` that hasn't ended, with the command that ends it:
/// a workflow run before its steps' runs, which end with it. Work queued
/// after this was asked fails as it starts, and says why.
pub(super) async fn still_open(
    host: &FactoryHost,
    projects: Vec<Slug>,
) -> Result<Option<String>, StoreError> {
    let here = move |of: &str| projects.iter().any(|p| p.as_str() == of);
    let said = |work: String, project: &str, end: String| {
        format!("{work} still works in `{project}`: let it end first, or end it with `{end}`")
    };
    let open = move |c: &Connection| {
        for status in WorkflowStatus::ALL.iter().filter(|s| !s.is_over()) {
            let found = workflow_runs::with_status(c, *status)?;
            if let Some(w) = found.iter().find(|w| here(&w.project)) {
                let (n, status) = (w.number, w.status);
                let work = format!("workflow run #{n} ({status})");
                let end = format!("pixelbots workflow cancel {n}");
                return Ok(Some(said(work, &w.project, end)));
            }
        }
        let going = runs::unfinished(c)?;
        Ok(going.iter().find(|r| here(&r.project)).map(|r| {
            let (n, status) = (r.number, r.status);
            let work = format!("run #{n} ({status})");
            said(work, &r.project, format!("pixelbots run cancel {n}"))
        }))
    };
    host.store.read(open).await
}

fn slug(name: &str) -> Result<Slug, Failure> {
    Slug::new(name).map_err(|e| Failure::invalid(e.to_string()))
}

impl From<LinkError> for Failure {
    fn from(e: LinkError) -> Self {
        match e {
            LinkError::NotLinked(_) => Self::not_found(e.to_string()),
            LinkError::Linked { .. } => Self::conflict(e.to_string()),
            LinkError::Write(e) => e.into(),
        }
    }
}

fn info(host: &FactoryHost, folder: &Folder) -> FolderInfo {
    let projects = projects_in(host, &folder.name);
    let Copying {
        copies,
        bring,
        checks,
    } = host.local.copying(&folder.name);
    FolderInfo {
        copies,
        bring,
        checks,
        name: folder.name.to_string(),
        path: folder.path.display().to_string(),
        github: host.local.github(&folder.name).map(|r| r.to_string()),
        projects: projects.iter().map(ToString::to_string).collect(),
    }
}
