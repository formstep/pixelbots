//! `template.*` (spec §13.2, ADR 21): a template's commit is read and shown
//! in full, then installed as you saw it. Only you install one: a bot's
//! session calls its tools and nothing else (`server`).
//!
//! What a template would do to the factory is found by the loader forged
//! runs on: the factory's files are copied under Forge's data with the
//! template beside them, and loaded with the versions in force and the
//! template's guarded files as installing would trust them.

use super::factory_edit::{blocking, first, inside, replace};
use super::{Failure, host, trial};
use crate::daemon::Daemon;
use crate::git::template as git;
use crate::host::FactoryHost;
use crate::inside::ReadError;
use crate::platform::login_env;
use crate::setups;
use forge_core::Slug;
use forge_core::automation::Switch;
use forge_core::config::{BotToml, Factory, is_guarded, narrowing_taken};
use forge_core::template::{
    self, ForgeLock, Locked, Source, TEMPLATE_TOML, TemplateToml, check_at, check_folder,
};
use forge_core::trust::{TrustSource, Version};
use forge_proto::{
    TemplateBot, TemplateFile, TemplateInfo, TemplateInstallParams, TemplateInstalled,
    TemplateListParams, TemplateMcp, TemplatePreview, TemplatePreviewParams, code,
};
use forge_store::{automations, factory_files};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// Under Forge's data: templates fetched, each in a folder of its own
/// dropped once read.
pub const FETCHED: &str = "template-fetches";
/// The most a template's fetch may bring.
const MOST_FETCHED: u64 = 64 << 20;
/// The most `forge.lock` may hold.
const MAX_LOCK: u64 = 4 << 20;
/// A template's commit, read.
struct Read {
    source: Source,
    folder: String,
    commit: String,
    about: TemplateToml,
    files: BTreeMap<String, String>,
    /// Its files' hashes as fetched: the preview's digest is of them, and
    /// `forge.lock` keeps them, so a bot you narrowed is your first change
    /// to it.
    hashes: BTreeMap<String, String>,
    /// The `bot.toml`s you narrowed, by bot id, as the template has them.
    theirs: BTreeMap<String, String>,
}

impl Read {
    fn name(&self) -> &str {
        self.about.template.name.as_str()
    }

    /// Its folder in the factory.
    fn top(&self) -> String {
        template::top(Some(&self.about.template.name))
    }
}

/// `template.preview`.
pub async fn preview(
    daemon: &Daemon,
    p: TemplatePreviewParams,
) -> Result<TemplatePreview, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    if let Some(at) = &p.at {
        check_at(at).map_err(invalid)?;
    }
    let mut read = read(daemon, &p.url, &p.folder, p.at.as_deref()).await?;
    narrow(&mut read, &p.narrowed)?;
    let (refused, loaded) = tried(daemon, &host, &read).await?;
    Ok(shown(&read, &refused, loaded.as_ref(), &host))
}

/// `template.install`.
pub async fn install(
    daemon: &Daemon,
    p: TemplateInstallParams,
) -> Result<TemplateInstalled, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let full = matches!(p.commit.len(), 40 | 64) && p.commit.bytes().all(|b| b.is_ascii_hexdigit());
    if !full {
        return Err(invalid(
            "install takes the commit the preview read, in full".into(),
        ));
    }
    // Read before the factory's files are held: no change of yours waits
    // on the network.
    let mut read = read(daemon, &p.url, &p.folder, Some(&p.commit)).await?;
    if read.commit != p.commit || template::digest(&read.hashes) != p.digest {
        return Err(Failure::new(
            code::CONFLICT,
            "the template's files aren't the ones previewed: preview it again",
        ));
    }
    narrow(&mut read, &p.narrowed)?;
    let _one_at_a_time = host.factory_file.lock().await;
    let (refused, loaded) = tried(daemon, &host, &read).await?;
    let Some(loaded) = loaded.filter(|_| refused.is_empty()) else {
        return Err(Failure::new(code::CONFLICT, refused.join("\n")));
    };
    let waiting = setups::added(&super::loaded(&host)?.factory, &loaded);
    let written = write(&host, &read).await?;
    let switched_off: Vec<String> = ours(&loaded.automations, &read)
        .map(ToString::to_string)
        .collect();
    let guarded: Vec<(String, Vec<u8>)> = written
        .iter()
        .filter(|rel| is_guarded(rel))
        .filter_map(|rel| {
            let path = rel.strip_prefix(&read.top())?;
            Some((rel.clone(), read.files.get(path)?.clone().into_bytes()))
        })
        .collect();
    let (off, wait) = (switched_off.clone(), waiting.clone());
    // Written first: a crash before this leaves files nobody trusted, which
    // the next load asks you about, never trust in files that aren't there.
    host.write(daemon.now_ms(), move |tx| {
        for (rel, bytes) in guarded {
            factory_files::trust(tx, &rel, &Version::new(bytes), TrustSource::You)?;
        }
        // On this Mac even where it kept a switch for one of that name.
        for name in &off {
            automations::switch(tx, name, Switch::Off)?;
        }
        for bot in &wait {
            forge_store::setups::wait_for(tx, bot)?;
        }
        Ok(())
    })
    .await?;
    if let Err(issues) = host.reload(daemon).await {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "template `{}` is written, but the factory doesn't load now: {}",
                read.name(),
                first(&issues)
            ),
        ));
    }
    Ok(TemplateInstalled {
        name: read.name().to_string(),
        commit: read.commit,
        files: written,
        switched_off,
        setups: waiting,
    })
}

/// `template.list`.
pub async fn list(daemon: &Daemon, p: TemplateListParams) -> Result<Vec<TemplateInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let root = host.path.clone();
    let lock = blocking(template::LOCK, move || lock(&root)).await?;
    Ok(lock
        .templates
        .into_iter()
        .map(|t| TemplateInfo {
            name: t.name.to_string(),
            url: t.url,
            folder: t.folder,
            commit: t.commit,
            files: u32::try_from(t.files.len()).unwrap_or(u32::MAX),
        })
        .collect())
}

/// The template at `url`'s `folder`, at `at`, read; refused if it isn't one
/// that fits.
async fn read(daemon: &Daemon, url: &str, folder: &str, at: Option<&str>) -> Result<Read, Failure> {
    let source = Source::parse(url).map_err(invalid)?;
    check_folder(folder).map_err(invalid)?;
    let login = daemon.login_env().await;
    let env = login_env::for_command(&login, &[]);
    let path = env.iter().find(|(k, _)| k == "PATH");
    let path = path.map_or("/usr/bin:/bin", |(_, v)| v.as_str());
    let data = &daemon.cfg.data_dir;
    let fetched = data.join(FETCHED);
    let (reading, commit) = git::open(&source, at, &fetched, data, path, MOST_FETCHED)
        .await
        .map_err(|e| conflict(format!("{source}: {e}")))?;
    let files = git::read(&reading, &commit, folder)
        .await
        .map_err(|problems| {
            let problems = problems.join("\n");
            conflict(format!(
                "{source} at {commit} isn't a template Forge installs:\n{problems}"
            ))
        })?;
    let Some(about) = files.get(TEMPLATE_TOML) else {
        return Err(conflict(format!(
            "{source} at {commit} has no {TEMPLATE_TOML} in `{folder}`: it isn't a template"
        )));
    };
    let about = TemplateToml::parse(about, env!("CARGO_PKG_VERSION"))
        .map_err(|e| conflict(format!("{TEMPLATE_TOML}: {e}")))?;
    Ok(Read {
        source,
        folder: folder.to_string(),
        commit,
        about,
        hashes: template::hashes(&files),
        files,
        theirs: BTreeMap::new(),
    })
}

/// `read` with the `bot.toml`s you narrowed (spec §13.2, `p`) in place of
/// its own: each of a bot it has, as text a template may hold, and only
/// narrowing what the bot may do. Any that isn't changes nothing.
fn narrow(read: &mut Read, narrowed: &BTreeMap<String, String>) -> Result<(), Failure> {
    let mut problems = Vec::new();
    let mut mine = Vec::new();
    for (id, text) in narrowed {
        let Ok(id) = Slug::new(id.as_str()) else {
            problems.push(format!("`{}` isn't a bot's id", id.escape_default()));
            continue;
        };
        let path = format!("bots/{id}/bot.toml");
        let Some(theirs) = read.files.get(&path) else {
            problems.push(format!("template `{}` has no bot `{id}`", read.name()));
            continue;
        };
        if text == theirs {
            continue;
        }
        if let Err(why) = narrowing_taken(&path, theirs, text) {
            problems.extend(why);
        } else {
            mine.push((id, path, text));
        }
    }
    if !problems.is_empty() {
        problems.insert(0, "only narrowing is taken; nothing was changed:".into());
        return Err(invalid(problems.join("\n")));
    }
    for (id, path, text) in mine {
        if let Some(theirs) = read.files.insert(path, text.clone()) {
            read.theirs.insert(id.to_string(), theirs);
        }
    }
    Ok(())
}

/// Why `read` can't be installed in the factory (empty if it can), and the
/// factory as it would load with it.
async fn tried(
    daemon: &Daemon,
    host: &FactoryHost,
    read: &Read,
) -> Result<(Vec<String>, Option<Factory>), Failure> {
    // Loaded first, as forged loads it: a factory that doesn't load gets
    // no template.
    host.reload(daemon).await.map_err(|issues| {
        conflict(format!(
            "the factory can't be used: {}; fix it first",
            first(&issues)
        ))
    })?;
    let (root, name) = (host.path.clone(), read.name().to_string());
    let installed = blocking(template::LOCK, move || {
        let templates = root.join(template::FOLDER);
        if templates.symlink_metadata().is_ok() {
            inside(&root, &templates, template::FOLDER)?;
        }
        let lock = lock(&root)?;
        let there = templates.join(&name);
        Ok(lock.get(&name).is_some() || there.symlink_metadata().is_ok())
    })
    .await?;
    if installed {
        let name = read.name();
        let refused = format!(
            "template `{name}` is installed already; Forge doesn't update one yet: \
             remove templates/{name} and its entry in forge.lock to install it again"
        );
        return Ok((vec![refused], None));
    }
    // Templates never hold secrets (spec §13.2).
    let secrets: Vec<String> = read
        .files
        .iter()
        .filter(|(_, text)| daemon.cfg.secrets.redacted(text) != **text)
        .map(|(path, _)| {
            format!("`{path}` holds what looks like a secret: a template never holds one")
        })
        .collect();
    let top = read.top();
    let files = read
        .files
        .iter()
        .map(|(path, text)| (format!("{top}{path}"), text.clone()))
        .collect();
    let (mut refused, loaded) = trial::tried(daemon, host, files).await?;
    refused.extend(secrets);
    Ok((refused, loaded))
}

/// `forge.lock` as it is; empty if there's none.
fn lock(root: &Path) -> Result<ForgeLock, Failure> {
    match crate::inside::read(root, template::LOCK, MAX_LOCK) {
        Ok(text) => {
            ForgeLock::parse(&text).map_err(|e| conflict(format!("{}: {e}", template::LOCK)))
        }
        Err(ReadError::NotFound) => Ok(ForgeLock::default()),
        Err(e) => Err(conflict(format!("can't read {}: {e:?}", template::LOCK))),
    }
}

/// Write `read` into the factory as `templates/<name>/`, all at once, and
/// pin it in `forge.lock`; the factory's files written, by path.
async fn write(host: &FactoryHost, read: &Read) -> Result<Vec<String>, Failure> {
    let root = host.path.clone();
    let (name, top) = (read.about.template.name.clone(), read.top());
    let files: Vec<(String, String)> = read
        .files
        .iter()
        .map(|(p, t)| (p.clone(), t.clone()))
        .collect();
    let locked = Locked {
        name: name.clone(),
        url: read.source.to_string(),
        folder: read.folder.clone(),
        commit: read.commit.clone(),
        files: read.hashes.clone(),
    };
    blocking(template::LOCK, move || {
        let templates = root.join(template::FOLDER);
        std::fs::create_dir_all(&templates).map_err(|e| internal(&e))?;
        inside(&root, &templates, template::FOLDER)?;
        let mut lock = lock(&root)?;
        // Made beside its place, then moved there whole: a load sees all of
        // it or none (a folder starting with `.` isn't loaded).
        // A crash's leftover goes first; a link there is removed, not
        // followed.
        let staged = templates.join(format!(".{name}.forge-new"));
        match std::fs::remove_dir_all(&staged) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(internal(&e)),
            _ => {}
        }
        std::fs::create_dir(&staged).map_err(|e| internal(&e))?;
        let wrote = files
            .iter()
            .try_for_each(|(path, text)| trial::write_in(&staged, path, text));
        let place = templates.join(name.as_str());
        // A folder of that name there now (one made since the check) stays.
        let moved = wrote.and_then(|()| std::fs::rename(&staged, &place));
        if let Err(e) = moved {
            let _ = std::fs::remove_dir_all(&staged);
            return Err(conflict(format!("templates/{name} can't be written: {e}")));
        }
        lock.templates.push(locked);
        replace(&root, template::LOCK, lock.to_toml().as_bytes()).map_err(|e| internal(&e))?;
        let mut written: Vec<String> = files.iter().map(|(p, _)| format!("{top}{p}")).collect();
        written.push(template::LOCK.to_string());
        Ok(written)
    })
    .await
}

/// What installing `read` would write, as a preview shows it.
fn shown(
    read: &Read,
    refused: &[String],
    loaded: Option<&Factory>,
    host: &FactoryHost,
) -> TemplatePreview {
    let about = &read.about;
    let in_force = host.loaded().ok();
    let bots = loaded.map_or_else(Vec::new, |f| {
        f.bots
            .values()
            .filter(|b| b.template.as_ref() == Some(&about.template.name))
            .map(|b| TemplateBot {
                id: b.config.bot.id.to_string(),
                name: b.config.bot.name.clone(),
                description: b.config.bot.description.clone(),
                permissions: toml::to_string(&b.config.permissions).unwrap_or_default(),
                narrowed_from: read.theirs.get(b.config.bot.id.as_str()).map(|t| {
                    toml::from_str::<BotToml>(t)
                        .map(|t| toml::to_string(&t.permissions).unwrap_or_default())
                        .unwrap_or_default()
                }),
                grants: host
                    .local
                    .grants(&b.config.bot.id)
                    .iter()
                    .map(|g| {
                        toml::to_string(g)
                            .unwrap_or_default()
                            .trim()
                            .replace('\n', ", ")
                    })
                    .collect(),
            })
            .collect()
    });
    let channels = loaded.map_or_else(Vec::new, |f| {
        f.channels
            .iter()
            .filter(|c| c.template.as_ref() == Some(&about.template.name))
            .map(|c| c.name.to_string())
            .collect()
    });
    let automations = loaded.map_or_else(Vec::new, |f| {
        ours(&f.automations, read)
            .map(ToString::to_string)
            .collect()
    });
    let mut skills: Vec<String> = read
        .files
        .keys()
        .filter_map(|p| p.strip_prefix("skills/")?.split_once('/'))
        .map(|(id, _)| id.to_string())
        .collect();
    skills.dedup();
    let mcp = about
        .requires
        .mcp
        .iter()
        .map(|server| TemplateMcp {
            server: server.to_string(),
            in_factory: in_force
                .as_ref()
                .is_some_and(|l| l.factory.mcp.contains_key(server)),
        })
        .collect();
    TemplatePreview {
        name: about.template.name.to_string(),
        author: about.template.author.clone(),
        version: about.template.version.clone(),
        description: about.template.description.clone(),
        url: read.source.to_string(),
        folder: read.folder.clone(),
        commit: read.commit.clone(),
        digest: template::digest(&read.hashes),
        bots,
        channels,
        skills,
        automations,
        mcp,
        files: read
            .files
            .iter()
            .map(|(path, text)| TemplateFile {
                path: path.clone(),
                text: text.clone(),
            })
            .collect(),
        refused: refused.to_vec(),
    }
}

/// The automations in `all` that are `read`'s.
fn ours<'a>(
    all: &'a BTreeMap<forge_core::Slug, forge_core::automation::Automation>,
    read: &'a Read,
) -> impl Iterator<Item = &'a forge_core::Slug> {
    all.iter()
        .filter(|(_, a)| a.template.as_ref() == Some(&read.about.template.name))
        .map(|(name, _)| name)
}

fn invalid(why: String) -> Failure {
    Failure::new(code::INVALID_PARAMS, why)
}

fn conflict(why: String) -> Failure {
    Failure::new(code::CONFLICT, why)
}

fn internal(e: &io::Error) -> Failure {
    Failure::new(code::INTERNAL, format!("can't write the template: {e}"))
}
