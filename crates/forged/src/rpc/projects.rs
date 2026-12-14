//! `project.*`: which codebases the factory works on, and where they are on
//! this Mac (spec §3, §14.4). Paths live in `local.toml`, never in Git.

use super::{Failure, host};
use crate::daemon::Daemon;
use crate::local::Project;
use forge_core::Slug;
use forge_proto::{FactoryParams, ProjectInfo, ProjectLinkParams, code};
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

fn info(project: &Project, default: Option<&Slug>) -> ProjectInfo {
    ProjectInfo {
        id: project.id.to_string(),
        path: project.path.display().to_string(),
        default: default == Some(&project.id),
    }
}
