//! `project.*`: which codebases the factory works on, and where they are on
//! this Mac (spec §3, §14.4), and which one is the default here. Both live
//! in `local.toml`, never in Git.

use super::{Failure, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::local::{LinkError, Project};
use crate::workspace::Workspace;
use forge_core::Slug;
use forge_core::workflow::WorkflowStatus;
use forge_proto::{
    FactoryParams, ProjectDefaultParams, ProjectInfo, ProjectLinkParams, ProjectUnlinkParams,
};
use forge_store::{Connection, StoreError, automations, runs, workflow_runs};
use serde_json::json;
use std::path::Path;

pub fn list(daemon: &Daemon, p: &FactoryParams) -> Result<Vec<ProjectInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let default = host.local.default_project().map(|d| d.id);
    Ok(host
        .local
        .projects()
        .into_iter()
        .map(|project| info(&project, default.as_ref()))
        .collect())
}

pub async fn link(daemon: &Daemon, p: ProjectLinkParams) -> Result<ProjectInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let id = Slug::new(p.project).map_err(|e| Failure::invalid(e.to_string()))?;
    let path = Path::new(&p.path)
        .canonicalize()
        .map_err(|e| Failure::not_found(format!("{}: {e}", p.path)))?;
    if !path.is_dir() {
        return Err(Failure::invalid(format!(
            "{} isn't a folder",
            path.display()
        )));
    }
    // Bots would be refused every file there, so they couldn't do anything.
    let workspace = Workspace::new(&path, &host.path, &daemon.cfg.data_dir)
        .map_err(|e| Failure::not_found(format!("{}: {e}", p.path)))?;
    if let Some(what) = workspace.off_limits() {
        return Err(Failure::invalid(format!(
            "{} is in {what}, where bots never change files; link the folder with your \
                 code, or a new empty folder for a new project",
            path.display()
        )));
    }
    let project = host.local.link(id, path)?;
    let data =
        json!({ "project": project.id.as_str(), "path": project.path.display().to_string() });
    let named = project.id.to_string();
    host.write(daemon.now_ms(), move |tx| {
        // Its automations start for what's committed from now on: this may be
        // another folder than before.
        automations::forget_refs(tx, &named)?;
        tx.event("project.linked", "factory", data)?;
        Ok(())
    })
    .await?;
    let default = host.local.default_project().map(|d| d.id);
    Ok(info(&project, default.as_ref()))
}

/// Make a linked project the one work that names none goes to. Runs keep
/// the project they started in: it's kept with each run.
pub async fn make_default(
    daemon: &Daemon,
    p: ProjectDefaultParams,
) -> Result<ProjectInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let id = Slug::new(p.project).map_err(|e| Failure::invalid(e.to_string()))?;
    let project = host.local.make_default(&id)?;
    let data = json!({ "project": project.id.as_str() });
    host.write(daemon.now_ms(), move |tx| {
        tx.event("project.default_set", "factory", data)?;
        Ok(())
    })
    .await?;
    Ok(info(&project, Some(&project.id)))
}

/// Forget where a project is on this Mac. Its folder, cards and runs stay,
/// and linking it again brings its board back.
pub async fn unlink(daemon: &Daemon, p: ProjectUnlinkParams) -> Result<ProjectInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let id = Slug::new(p.project).map_err(|e| Failure::invalid(e.to_string()))?;
    if let Some((work, end)) = still_open(&host, &id).await? {
        return Err(Failure::conflict(format!(
            "{work} still works in `{id}`; let it end first, or end it with `{end}`"
        )));
    }
    let default = host.local.default_project().map(|d| d.id);
    let project = host.local.unlink(&id)?;
    let data = json!({ "project": project.id.as_str() });
    let named = project.id.to_string();
    host.write(daemon.now_ms(), move |tx| {
        // Nor, once it's linked again, those made until then.
        automations::forget_refs(tx, &named)?;
        tx.event("project.unlinked", "factory", data)?;
        Ok(())
    })
    .await?;
    Ok(info(&project, default.as_ref()))
}

/// The work in `project` that hasn't ended, and the command that ends it:
/// a workflow run before its steps' runs, which end with it. Work queued
/// after this was asked fails as it starts, and says why.
async fn still_open(
    host: &FactoryHost,
    project: &Slug,
) -> Result<Option<(String, String)>, StoreError> {
    let project = project.to_string();
    let here = move |of: &Option<String>| of.as_deref() == Some(project.as_str());
    let open = move |c: &Connection| {
        for status in WorkflowStatus::ALL.iter().filter(|s| !s.is_over()) {
            let found = workflow_runs::with_status(c, *status)?;
            if let Some(w) = found.iter().find(|w| here(&w.project)) {
                let (n, status) = (w.number, w.status);
                return Ok(Some((
                    format!("workflow run #{n} ({status})"),
                    format!("forge workflow cancel {n}"),
                )));
            }
        }
        let going = runs::unfinished(c)?;
        Ok(going.iter().find(|r| here(&r.project)).map(|r| {
            let (n, status) = (r.number, r.status);
            (
                format!("run #{n} ({status})"),
                format!("forge run cancel {n}"),
            )
        }))
    };
    host.store.read(open).await
}

impl From<LinkError> for Failure {
    fn from(e: LinkError) -> Self {
        match e {
            LinkError::NotLinked(_) => Self::not_found(e.to_string()),
            LinkError::IsDefault(_) => Self::conflict(e.to_string()),
            LinkError::Write(e) => e.into(),
        }
    }
}

fn info(project: &Project, default: Option<&Slug>) -> ProjectInfo {
    ProjectInfo {
        id: project.id.to_string(),
        path: project.path.display().to_string(),
        default: default == Some(&project.id),
    }
}
