//! `github.*` (spec §9, §16.2): connect a project to its repository on GitHub
//! with your token, and forget it.
//!
//! The token comes in and never goes out: no reply says it, and forged sends it
//! only to the address it was given for.

use super::{Failure, host};
use crate::daemon::Daemon;
use crate::github::{Github, GithubError, token};
use crate::host::FactoryHost;
use crate::local::Project;
use forge_core::github::Repo;
use forge_core::redact::MIN_LITERAL;
use forge_proto::{GithubConnectParams, GithubConnected, GithubDisconnectParams};
use forge_store::pulls;

fn refused(e: impl std::fmt::Display) -> Failure {
    Failure::invalid(e.to_string())
}

/// Where GitHub is for this daemon.
fn api(daemon: &Daemon) -> Result<&str, Failure> {
    daemon
        .cfg
        .github
        .api
        .as_deref()
        .ok_or_else(|| refused(GithubError::NotSetUp))
}

/// The project named, else your default one.
fn project(host: &FactoryHost, named: Option<&str>) -> Result<Project, Failure> {
    let found = match named {
        Some(named) => host
            .local
            .projects()
            .into_iter()
            .find(|p| p.id.as_str() == named),
        None => host.local.default_project(),
    };
    found.ok_or_else(|| {
        let which = named.map_or("a project".into(), |n| format!("the project `{n}`"));
        Failure::not_found(format!(
            "{which} isn't linked on this Mac; link it with `forge project link`"
        ))
    })
}

pub async fn connect(daemon: &Daemon, p: GithubConnectParams) -> Result<GithubConnected, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let api = api(daemon)?;
    let project = project(&host, p.project.as_deref())?;
    let repo = if let Some(named) = &p.repo {
        Repo::parse(named).map_err(refused)?
    } else {
        let env = crate::worktrees::git_env(daemon, &project.path).await;
        let origin = crate::git::origin(&project.path, &env).await;
        origin.as_deref().and_then(Repo::of_remote).ok_or_else(|| {
            refused(format!(
                "the project `{}` has no `origin` on GitHub; name its repository: \
                 `forge github connect owner/name`",
                project.id
            ))
        })?
    };
    let token = p.token.trim();
    if token.chars().count() < MIN_LITERAL || token.chars().any(char::is_whitespace) {
        return Err(refused(
            "that isn't a GitHub token: paste one from github.com/settings/tokens",
        ));
    }
    let github = Github::new(api, token.into()).map_err(refused)?;
    let default_branch = github.check(&repo).await.map_err(refused)?;
    let store = &daemon.cfg.secrets;
    token::write(store, host.id.as_str(), api, token).map_err(refused)?;
    if !host.local.is_connected(&repo) {
        // It may have been once: the pull requests opened since are none an
        // automation starts for.
        let named = repo.to_string();
        host.write(daemon.now_ms(), move |tx| pulls::forget_repo(tx, &named))
            .await?;
    }
    host.local
        .connect_github(&project.id, repo.clone())
        .map_err(refused)?;
    tracing::info!(project = %project.id, %repo, "github connected");
    Ok(GithubConnected {
        project: project.id.to_string(),
        repo: repo.to_string(),
        default_branch,
    })
}

pub fn disconnect(daemon: &Daemon, p: &GithubDisconnectParams) -> Result<(), Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    token::delete(&daemon.cfg.secrets, host.id.as_str()).map_err(refused)?;
    host.local.disconnect_github().map_err(refused)?;
    tracing::info!("github disconnected");
    Ok(())
}
