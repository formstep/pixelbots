//! `project.*`: which codebases the factory works on, and where they are on
//! this Mac (spec §3, §14.4), and which one is the default here. Both live
//! in `local.toml`, never in Git.

use super::{Failure, host};
use crate::daemon::Daemon;
use crate::local::{DefaultError, Project};
use crate::workspace::Workspace;
use forge_core::Slug;
use forge_proto::{FactoryParams, ProjectDefaultParams, ProjectInfo, ProjectLinkParams, code};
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
    let id = Slug::new(p.project).map_err(|e| Failure::new(code::INVALID_PARAMS, e.to_string()))?;
    let path = Path::new(&p.path)
        .canonicalize()
        .map_err(|e| Failure::new(code::NOT_FOUND, format!("{}: {e}", p.path)))?;
    if !path.is_dir() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            format!("{} isn't a folder", path.display()),
        ));
    }
    // Bots would be refused every file there, so they couldn't do anything.
    let workspace = Workspace::new(&path, &host.path, &daemon.cfg.data_dir)
        .map_err(|e| Failure::new(code::NOT_FOUND, format!("{}: {e}", p.path)))?;
    if let Some(what) = workspace.off_limits() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            format!(
                "{} is in {what}, where bots never change files; link the folder with your \
                 code, or a new empty folder for a new project",
                path.display()
            ),
        ));
    }
    let project = host.local.link(id, path)?;
    let data =
        json!({ "project": project.id.as_str(), "path": project.path.display().to_string() });
    host.write(daemon.now_ms(), move |tx| {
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
    let id = Slug::new(p.project).map_err(|e| Failure::new(code::INVALID_PARAMS, e.to_string()))?;
    let project = host.local.make_default(&id).map_err(|e| match e {
        DefaultError::NotLinked(_) => Failure::new(code::NOT_FOUND, e.to_string()),
        DefaultError::Write(e) => e.into(),
    })?;
    let data = json!({ "project": project.id.as_str() });
    host.write(daemon.now_ms(), move |tx| {
        tx.event("project.default_set", "factory", data)?;
        Ok(())
    })
    .await?;
    Ok(info(&project, Some(&project.id)))
}

fn info(project: &Project, default: Option<&Slug>) -> ProjectInfo {
    ProjectInfo {
        id: project.id.to_string(),
        path: project.path.display().to_string(),
        default: default == Some(&project.id),
    }
}
