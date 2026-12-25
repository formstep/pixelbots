//! `project.*`: what the factory works on (spec §4.4, ADR 46). Yours alone:
//! bots have no tool for it, and which one is the main one isn't a change
//! to make.

use super::folders::{self, linked, still_open};
use super::{Failure, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_core::Slug;
use forge_core::board::columns::Columns;
use forge_core::chat::Chat;
use forge_core::project::name;
use forge_proto::{FactoryParams, ProjectChangeParams, ProjectInfo, ProjectNewParams, Set};
use forge_store::projects::{self, Change, NewProject, Project, Standing};
use forge_store::{Connection, StoreError, Tx, cards};

pub async fn list(daemon: &Daemon, p: FactoryParams) -> Result<Vec<ProjectInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let read = |c: &Connection| Ok((projects::all(c)?, projects::standings(c)?));
    let (all, standings) = host.store.read(read).await?;
    let now_ms = daemon.now_ms();
    let each = all.iter().filter_map(|project| {
        let standing = standings.get(&project.name)?;
        Some(info(&host, project, standing, now_ms))
    });
    Ok(each.collect())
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
        let made = projects::make(tx, &new)?;
        standing(tx, made)
    });
    let (made, stands) = made.await?;
    look_again(daemon, &host).await;
    Ok(info(&host, &made, &stands, daemon.now_ms()))
}

/// Load a factory that can't be used once more: what its projects are now
/// may be what it lacked, and what's wrong still is said as they are.
async fn look_again(daemon: &Daemon, host: &FactoryHost) {
    if host.loaded().is_err() {
        let _ = host.reload(daemon).await;
    }
}

/// `project`, with how it stands.
fn standing(tx: &Tx<'_>, project: Project) -> forge_store::Result<(Project, Standing)> {
    let stands = projects::standings(tx.conn())?.remove(&project.name);
    let stands = stands.ok_or_else(|| {
        StoreError::NotFound(format!("there's no project `{}` any more", project.name))
    })?;
    Ok((project, stands))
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
        let changed = projects::change(tx, &named, &change)?;
        standing(tx, changed)
    });
    let (changed, stands) = changed.await?;
    look_again(daemon, &host).await;
    Ok(info(&host, &changed, &stands, daemon.now_ms()))
}

pub(super) fn missing(named: &str) -> Failure {
    let named = forge_core::launch::shown(named);
    Failure::not_found(format!(
        "there's no project `{named}`; `forge project list` shows which there are"
    ))
}

/// `text` as what a project is about.
fn about(text: &str) -> Result<String, Failure> {
    let about = forge_core::project::about(text).map_err(Failure::invalid)?;
    Ok(about.to_string())
}

/// Bots of the factory, each once. One that can't be used may need a project
/// with its bots to be used again, and doesn't say which it has: any id will
/// do there, and one that turns out to be no bot's is in no chat.
fn bots(host: &FactoryHost, ids: Vec<String>) -> Result<Vec<Slug>, Failure> {
    let loaded = host.loaded().ok();
    let mut bots = Vec::new();
    for id in ids {
        let id = id.trim_start_matches('@');
        let bot = Slug::new(id).ok().filter(|bot| {
            loaded
                .as_ref()
                .is_none_or(|l| l.factory.bots.contains_key(bot))
        });
        let Some(bot) = bot else {
            let id = forge_core::launch::shown(id);
            return Err(Failure::not_found(format!("there's no bot `{id}`")));
        };
        if !bots.contains(&bot) {
            bots.push(bot);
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

fn info(host: &FactoryHost, project: &Project, stands: &Standing, now_ms: i64) -> ProjectInfo {
    let loaded = host.loaded().ok();
    let answers = loaded.as_ref().and_then(|l| {
        let team = l.factory.team();
        team.answers_in(Chat::Project(&project.bots))
    });
    let folder = project.folder.as_ref();
    let linked = folder.and_then(|f| host.local.folder(f));
    ProjectInfo {
        name: project.name.to_string(),
        about: project.about.clone(),
        bots: project.bots.iter().map(ToString::to_string).collect(),
        answers: answers.map(ToString::to_string),
        open: stands.open,
        waits: stands.waits,
        last_at_ms: stands.last_at_ms,
        quiet: !project.main && stands.quiet(now_ms),
        folder: folder.map(ToString::to_string),
        path: linked.map(|f| f.path.display().to_string()),
        columns: project.own_columns.as_ref().map(ToString::to_string),
        main: project.main,
    }
}
