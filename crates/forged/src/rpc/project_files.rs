//! `file.*`: a project's files, as you read them (spec §10.2, ADR 55).
//! Yours alone: a bot's session calls its tools and nothing else
//! (`server`). Names and texts go out without the secrets known now.

use super::{Failure, host, stored, wire};
use crate::daemon::Daemon;
use crate::redaction;
use forge_core::redact::Redactor;
use forge_proto::{FileDetail, FileInfo, FileListParams, FileParams, FileVersion};
use forge_store::project_files::{self, Called, ProjectFile, Version, Which};

pub async fn list(daemon: &Daemon, p: FileListParams) -> Result<Vec<FileInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    known(host.projects().get(&p.project).is_some(), &p.project)?;
    let which = if p.removed {
        Which::Removed
    } else {
        Which::Current
    };
    let read = move |c: &forge_store::Connection| project_files::list(c, &p.project, which);
    let files = host.store.read(read).await?;
    let secrets = redaction::for_factory(daemon, &host).await;
    Ok(files.iter().map(|file| info(file, &secrets)).collect())
}

pub async fn get(daemon: &Daemon, p: FileParams) -> Result<FileDetail, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    known(host.projects().get(&p.project).is_some(), &p.project)?;
    let (project, name) = (p.project.clone(), p.name.clone());
    let version = p.version.map(stored);
    let found = host.store.read(move |c| {
        let Some(file) = project_files::find(c, &project, &Called::Name(name))? else {
            return Ok(None);
        };
        let version = version.unwrap_or(file.newest.number);
        let shown = project_files::version(c, file.number, version)?;
        let versions = project_files::versions(c, file.number)?;
        Ok(Some((file, shown, versions)))
    });
    let secrets = redaction::for_factory(daemon, &host).await;
    let named = |what: &str| {
        let name = secrets.redact(&p.name);
        Failure::not_found(format!("project `{}` has no {what}`{name}`", p.project))
    };
    let (file, shown, versions) = found.await?.ok_or_else(|| named("file "))?;
    let (shown, text) = shown.ok_or_else(|| {
        let version = p.version.unwrap_or_default();
        named(&format!("version {version} of "))
    })?;
    Ok(FileDetail {
        file: info(&file, &secrets),
        shown: version_info(&shown),
        text: secrets.redact(&text).into_owned(),
        versions: versions.iter().map(version_info).collect(),
    })
}

/// Refuse a project the factory doesn't have.
fn known(there: bool, project: &str) -> Result<(), Failure> {
    if there {
        return Ok(());
    }
    Err(Failure::not_found(format!(
        "there's no project `{project}`"
    )))
}

fn info(file: &ProjectFile, secrets: &Redactor) -> FileInfo {
    FileInfo {
        number: wire(file.number),
        project: file.project.clone(),
        name: secrets.redact(&file.name).into_owned(),
        yours: file.yours,
        removed_at_ms: file.removed_at_ms,
        newest: version_info(&file.newest),
    }
}

fn version_info(version: &Version) -> FileVersion {
    FileVersion {
        version: wire(version.number),
        bytes: wire(version.bytes),
        tainted: version.tainted,
        at_ms: version.at_ms,
        by: version.bot.clone(),
        run: version.run.map(wire),
        card: version.card.map(wire),
    }
}
