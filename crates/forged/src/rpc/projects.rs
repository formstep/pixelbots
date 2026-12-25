//! `project.*`: what the factory works on (spec §4.4, ADR 46). Yours alone:
//! bots have no tool for it, and which one is the main one isn't a change
//! to make.

use super::folders::{self, linked, still_open};
use super::{Failure, host, loaded};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_core::Slug;
use forge_core::board::columns::Columns;
use forge_core::project::{MAX_ABOUT, name};
use forge_proto::{FactoryParams, ProjectChangeParams, ProjectInfo, ProjectNewParams, Set};
use forge_store::cards;
use forge_store::projects::{self, Change, NewProject, Project};

pub fn list(daemon: &Daemon, p: &FactoryParams) -> Result<Vec<ProjectInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let all = host.projects();
    Ok(all.iter().map(|project| info(&host, project)).collect())
}

pub async fn new(daemon: &Daemon, p: ProjectNewParams) -> Result<ProjectInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let _one_at_a_time = host.places.lock().await;
    // A factory that can't be used has no bots to be called like, and may
    // need a project to be used again.
    let now = host.loaded().ok();
    let named = name(&p.name, now.as_ref().map(|l| &l.factory)).map_err(Failure::invalid)?;
    let folder = p.folder.map(|f| linked(&host, &f)).transpose()?;
    let new = NewProject {
        about: about(&p.about)?,
        bots: bots(&host, p.bots)?,
        columns: columns(&host, &named, p.columns.as_deref())?,
        folder: folder.map(|f| f.name),
        name: named,
    };
    let begins = new
        .folder
        .as_ref()
        .and_then(|f| folders::begins(&host, f, None));
    let made = host.write_projects(daemon.now_ms(), move |tx| {
        if let Some(begins) = &begins {
            begins.forget(tx)?;
        }
        projects::make(tx, &new)
    });
    Ok(info(&host, &made.await?))
}

pub async fn change(daemon: &Daemon, p: ProjectChangeParams) -> Result<ProjectInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let _one_at_a_time = host.places.lock().await;
    let all = host.projects();
    let Some(was) = all.get(&p.name) else {
        return Err(missing(&p.name));
    };
    let named = was.name.clone();
    let folder = match p.folder {
        None => None,
        Some(Set::Clear) => Some(cards::Set::Clear),
        Some(Set::To(folder)) => Some(cards::Set::To(linked(&host, &folder)?.name)),
    };
    let to = cards::Set::applied(folder.as_ref(), was.folder.as_ref());
    if to != was.folder
        && let Some(open) = still_open(&host, vec![named.clone()]).await?
    {
        return Err(Failure::conflict(format!(
            "{open}; its folder changes once nothing works there"
        )));
    }
    let begins = to
        .as_ref()
        .and_then(|f| folders::begins(&host, f, Some(&named)));
    let change = Change {
        about: p.about.as_deref().map(about).transpose()?,
        bots: p.bots.map(|b| bots(&host, b)).transpose()?,
        columns: columns(&host, &named, p.columns.as_deref())?,
        folder,
    };
    let changed = host.write_projects(daemon.now_ms(), move |tx| {
        if let Some(begins) = &begins {
            begins.forget(tx)?;
        }
        projects::change(tx, &named, &change)
    });
    let changed = info(&host, &changed.await?);
    // Its columns may be what a routine lacked: what's wrong still is said
    // where the factory is.
    if host.loaded().is_err() {
        let _ = host.reload(daemon).await;
    }
    Ok(changed)
}

pub(super) fn missing(named: &str) -> Failure {
    let named = forge_core::launch::shown(named);
    Failure::not_found(format!(
        "there's no project `{named}`; `forge project list` shows which there are"
    ))
}

/// `text` as what a project is about.
fn about(text: &str) -> Result<String, Failure> {
    let text = text.trim();
    if text.chars().count() > MAX_ABOUT {
        return Err(Failure::invalid(format!(
            "what a project is about takes at most {MAX_ABOUT} characters"
        )));
    }
    Ok(text.to_string())
}

/// Bots of the factory, each once.
fn bots(host: &FactoryHost, ids: Vec<String>) -> Result<Vec<Slug>, Failure> {
    let mut bots = Vec::new();
    if ids.is_empty() {
        return Ok(bots);
    }
    let loaded = loaded(host)?;
    for id in ids {
        let id = id.trim_start_matches('@');
        let Some((bot, _)) = loaded.factory.bots.get_key_value(id) else {
            let id = forge_core::launch::shown(id);
            return Err(Failure::not_found(format!("there's no bot `{id}`")));
        };
        if !bots.contains(bot) {
            bots.push(bot.clone());
        }
    }
    Ok(bots)
}

/// The columns `line` gives `project`'s board, if it's given: every one that
/// a routine waits for a card in has to be among them.
fn columns(
    host: &FactoryHost,
    project: &Slug,
    line: Option<&str>,
) -> Result<Option<Columns>, Failure> {
    let Some(line) = line else {
        return Ok(None);
    };
    let columns: Columns = line.parse().map_err(Failure::invalid)?;
    if let Ok(loaded) = host.loaded() {
        let of = |of: &Slug| (of == project).then_some(&columns);
        if let Some(issue) = loaded.factory.waits_nowhere(of).first() {
            return Err(Failure::conflict(issue.to_string()));
        }
    }
    Ok(Some(columns))
}

fn info(host: &FactoryHost, project: &Project) -> ProjectInfo {
    let folder = project.folder.as_ref();
    let linked = folder.and_then(|f| host.local.folder(f));
    ProjectInfo {
        name: project.name.to_string(),
        about: project.about.clone(),
        bots: project.bots.iter().map(ToString::to_string).collect(),
        folder: folder.map(ToString::to_string),
        path: linked.map(|f| f.path.display().to_string()),
        columns: project.own_columns.as_ref().map(ToString::to_string),
        main: project.main,
    }
}
