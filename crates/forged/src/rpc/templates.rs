//! `template.*` (spec §13.2, ADR 21): a template's commit is read and shown
//! in full, then installed as you saw it. Only you install one: a bot's
//! session calls its tools and nothing else (`server`).
//!
//! What a template would do to the factory is found by the loader forged
//! runs on: the factory's files are copied under Forge's data with the
//! template beside them, and loaded with the versions in force and the
//! template's guarded files as installing would trust them.

use super::factory_edit::{blocking, load, made, opened, rewrite, trust_yours};
use super::{Failure, host, trial};
use crate::daemon::Daemon;
use crate::git::template as git;
use crate::host::FactoryHost;
use crate::inside::ReadError;
use crate::new_bots;
use crate::platform::login_env;
use forge_core::Slug;
use forge_core::config::{Bot, BotToml, Factory, narrowing_taken};
use forge_core::routine::{Routine, Switch};
use forge_core::template::{
    self, ForgeLock, Locked, Source, TEMPLATE_TOML, TemplateToml, check_at, check_folder,
};
use forge_proto::{
    TemplateBot, TemplateFile, TemplateInfo, TemplateInstallParams, TemplateInstalled,
    TemplateListParams, TemplateMcp, TemplatePreview, TemplatePreviewParams,
};
use forge_store::{Connection, StoreError, memories, routines};
use std::collections::BTreeMap;
use std::path::Path;

mod update;
pub use update::update;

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

    /// Its files by path in the factory, with their text.
    fn in_factory(&self) -> Vec<(String, String)> {
        let top = template::top(Some(&self.about.template.name));
        self.files
            .iter()
            .map(|(path, text)| (format!("{top}{path}"), text.clone()))
            .collect()
    }
}

/// `template.preview`.
pub async fn preview(
    daemon: &Daemon,
    p: TemplatePreviewParams,
) -> Result<TemplatePreview, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    if let Some(at) = &p.at {
        check_at(at).map_err(Failure::invalid)?;
    }
    let mut read = read(daemon, &p.url, &p.folder, p.at.as_deref()).await?;
    narrow(&mut read, &p.narrowed)?;
    let (refused, loaded) = tried(daemon, &host, &read).await?;
    let ids = loaded.as_ref().map_or_else(Vec::new, |f| ids(f, &read));
    let left = left(&host, ids).await?;
    Ok(shown(&read, &refused, loaded.as_ref(), &left, &host))
}

/// `template.install`.
pub async fn install(
    daemon: &Daemon,
    p: TemplateInstallParams,
) -> Result<TemplateInstalled, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    if !in_full(&p.commit) {
        return Err(Failure::invalid(
            "install takes the commit the preview read, in full",
        ));
    }
    // Read before the factory's files are held: no change of yours waits
    // on the network.
    let mut read = read(daemon, &p.url, &p.folder, Some(&p.commit)).await?;
    if read.commit != p.commit || template::digest(&read.hashes) != p.digest {
        return Err(Failure::conflict(
            "the template's files aren't the ones previewed: preview it again",
        ));
    }
    narrow(&mut read, &p.narrowed)?;
    let _one_at_a_time = host.factory_file.lock().await;
    let (refused, loaded) = tried(daemon, &host, &read).await?;
    let Some(loaded) = loaded.filter(|_| refused.is_empty()) else {
        return Err(Failure::conflict(refused.join("\n")));
    };
    // The preview said so. Rules kept for their ids stay: it showed those.
    let dropped = new_bots::forget_memories(daemon, &host, ids(&loaded, &read)).await;
    dropped.map_err(Failure::internal)?;
    let written = write(&host, &read).await?;
    let switched_off: Vec<String> = ours(&loaded.routines, &read)
        .map(ToString::to_string)
        .collect();
    let (wrote, off) = (read.in_factory(), switched_off.clone());
    // Written first: a crash before this leaves files nobody trusted, which
    // the next load asks you about, never trust in files that aren't there.
    host.write(daemon.now_ms(), move |tx| {
        trust_yours(tx, &wrote, &[])?;
        // On this Mac even where it kept a switch for one of that name.
        for name in &off {
            routines::switch(tx, name, Switch::Off)?;
        }
        Ok(())
    })
    .await?;
    load(daemon, &host, |why| {
        format!(
            "template `{}` is written, but the factory doesn't load now: {why}",
            read.name()
        )
    })
    .await?;
    Ok(TemplateInstalled {
        name: read.name().to_string(),
        commit: read.commit,
        files: written,
        switched_off,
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
    let source = Source::parse(url).map_err(Failure::invalid)?;
    check_folder(folder).map_err(Failure::invalid)?;
    let login = daemon.login_env().await;
    let env = login_env::for_command(&login, &[]);
    let path = env.iter().find(|(k, _)| k == "PATH");
    let path = path.map_or("/usr/bin:/bin", |(_, v)| v.as_str());
    let data = &daemon.cfg.data_dir;
    let fetched = data.join(FETCHED);
    let (reading, commit) = git::open(&source, at, &fetched, data, path, MOST_FETCHED)
        .await
        .map_err(|e| Failure::conflict(format!("{source}: {e}")))?;
    let files = git::read(&reading, &commit, folder)
        .await
        .map_err(|problems| {
            let problems = problems.join("\n");
            Failure::conflict(format!(
                "{source} at {commit} isn't a template Forge installs:\n{problems}"
            ))
        })?;
    let Some(about) = files.get(TEMPLATE_TOML) else {
        return Err(Failure::conflict(format!(
            "{source} at {commit} has no {TEMPLATE_TOML} in `{folder}`: it isn't a template"
        )));
    };
    let about = TemplateToml::parse(about, env!("CARGO_PKG_VERSION"))
        .map_err(|e| Failure::conflict(format!("{TEMPLATE_TOML}: {e}")))?;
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
        return Err(Failure::invalid(problems.join("\n")));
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
    load(daemon, host, |why| {
        format!("the factory can't be used: {why}; fix it first")
    })
    .await?;
    let (root, name) = (host.path.clone(), read.name().to_string());
    if let Some(refused) = blocking(template::LOCK, move || installed(&root, &name)).await? {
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
    let (mut refused, loaded) = trial::tried(daemon, host, read.in_factory()).await?;
    refused.extend(secrets);
    if let Some(factory) = &loaded {
        let (root, ids) = (host.path.clone(), ids(factory, read));
        let looked = blocking("bots", move || Ok(new_bots::not_new(&root, &ids, None)));
        refused.extend(looked.await?.err());
    }
    Ok((refused, loaded))
}

/// Why the template `name` can't be installed as a new one, if it can't:
/// it's installed already, or something has its folder.
fn installed(root: &Path, name: &str) -> Result<Option<String>, Failure> {
    let folder = root.join(template::FOLDER);
    let there = if folder.symlink_metadata().is_ok() {
        opened(root, template::FOLDER, template::FOLDER)?.has(name)
    } else {
        false
    };
    Ok(if lock(root)?.get(name).is_some() {
        Some(format!(
            "template `{name}` is installed already: `pixelbots template update {name}` brings it \
             to a newer commit"
        ))
    } else if there {
        // An update would refuse it: it goes by what `forge.lock` says.
        let (folder, lock) = (template::FOLDER, template::LOCK);
        Some(format!(
            "template `{name}` is installed already, but {lock} has no entry for it, so it \
             can't be updated: remove {folder}/{name}, then install it again"
        ))
    } else {
        None
    })
}

/// `forge.lock` as it is; empty if there's none.
fn lock(root: &Path) -> Result<ForgeLock, Failure> {
    match crate::inside::read(root, template::LOCK, MAX_LOCK) {
        Ok(text) => ForgeLock::parse(&text)
            .map_err(|e| Failure::conflict(format!("{}: {e}", template::LOCK))),
        Err(ReadError::NotFound) => Ok(ForgeLock::default()),
        Err(e) => Err(Failure::conflict(format!(
            "can't read {}: {e}",
            template::LOCK
        ))),
    }
}

/// Write `read` into the factory as `templates/<name>/`, all at once, and
/// pin it in `forge.lock`: both, or nothing. The factory's files written,
/// by path.
async fn write(host: &FactoryHost, read: &Read) -> Result<Vec<String>, Failure> {
    let root = host.path.clone();
    let (name, files) = (read.name().to_string(), read.files.clone());
    let locked = Locked {
        name: read.about.template.name.clone(),
        url: read.source.to_string(),
        folder: read.folder.clone(),
        commit: read.commit.clone(),
        files: read.hashes.clone(),
    };
    blocking(template::LOCK, move || {
        let templates = made(&root, template::FOLDER, template::FOLDER)?;
        let mut lock = lock(&root)?;
        lock.templates.push(locked);
        // A folder of that name there now (one made since the check) stays.
        let texts = files.iter().map(|(path, text)| (&**path, &**text));
        templates
            .put_whole(&name, texts)
            .map_err(|e| Failure::conflict(format!("templates/{name} can't be written: {e}")))?;
        rewrite(&root, template::LOCK, &lock.to_toml()).inspect_err(|_| {
            // Without its entry it could be neither updated nor installed.
            if let Err(e) = templates.remove_whole(&name) {
                tracing::warn!(template = %name, error = %e, "a template that wasn't installed stays");
            }
        })
    })
    .await?;
    let mut written: Vec<String> = read.in_factory().into_iter().map(|(rel, _)| rel).collect();
    written.push(template::LOCK.to_string());
    Ok(written)
}

/// What installing `read` would write, as a preview shows it. `left`: how
/// many memories earlier bots with its bots' ids left.
fn shown(
    read: &Read,
    refused: &[String],
    loaded: Option<&Factory>,
    left: &BTreeMap<String, u32>,
    host: &FactoryHost,
) -> TemplatePreview {
    let about = &read.about;
    let in_force = host.loaded().ok();
    let bots = loaded.map_or_else(Vec::new, |f| {
        its_bots(f, read)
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
                grants: kept_rules(host, &b.config.bot.id),
                memories: left.get(b.config.bot.id.as_str()).copied().unwrap_or(0),
            })
            .collect()
    });
    let routines = loaded.map_or_else(Vec::new, |f| {
        ours(&f.routines, read).map(ToString::to_string).collect()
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
        skills,
        routines,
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

/// The rules this Mac keeps for a bot `id`, which a new one would have, each
/// on a line.
fn kept_rules(host: &FactoryHost, id: &Slug) -> Vec<String> {
    let rules = host.local.grants(id);
    let line = |rule| toml::to_string(rule).unwrap_or_default();
    let lines = rules.iter().map(line);
    lines.map(|l| l.trim().replace('\n', ", ")).collect()
}

/// How many memories earlier bots with each of `ids` left.
async fn left(host: &FactoryHost, ids: Vec<String>) -> Result<BTreeMap<String, u32>, StoreError> {
    let count = move |c: &Connection| {
        let left = ids.into_iter().map(|id| {
            let count = memories::count(c, &id)?;
            Ok((id, u32::try_from(count).unwrap_or(u32::MAX)))
        });
        left.collect::<Result<BTreeMap<_, _>, StoreError>>()
    };
    host.store.read(count).await
}

/// The bots of `factory` that are `read`'s.
fn its_bots<'a>(factory: &'a Factory, read: &'a Read) -> impl Iterator<Item = &'a Bot> {
    let its = |b: &&Bot| b.template.as_ref() == Some(&read.about.template.name);
    factory.bots.values().filter(its)
}

fn ids(factory: &Factory, read: &Read) -> Vec<String> {
    let its = its_bots(factory, read);
    its.map(|b| b.config.bot.id.to_string()).collect()
}

/// The routines in `all` that are `read`'s.
fn ours<'a>(all: &'a BTreeMap<Slug, Routine>, read: &'a Read) -> impl Iterator<Item = &'a Slug> {
    all.iter()
        .filter(|(_, a)| a.template.as_ref() == Some(&read.about.template.name))
        .map(|(name, _)| name)
}

/// Whether `commit` is a commit's whole hash, as a preview gives it.
fn in_full(commit: &str) -> bool {
    matches!(commit.len(), 40 | 64) && commit.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An update goes by a template's entry in `forge.lock`, and refuses one
    /// that has none: a folder without its entry isn't sent to one.
    #[test]
    fn a_template_there_without_its_entry_isnt_sent_to_an_update_that_refuses_it() {
        let factory = tempfile::tempdir().expect("a factory");
        let root = factory.path();
        let why = || installed(root, "retro").expect("it's read");
        assert_eq!(why(), None);

        forge_testkit::write(root, "templates/retro/template.toml", "");
        let left = why().expect("something has its folder");
        assert!(left.contains("forge.lock has no entry for it"), "{left}");
        assert!(left.contains("remove templates/retro"), "{left}");
        assert!(!left.contains("forge template update"), "{left}");
        assert!(!left.contains("pixelbots template update"), "{left}");

        let mut lock = ForgeLock::default();
        lock.templates.push(Locked {
            name: Slug::new("retro").expect("a name"),
            url: "https://example.com/retro".into(),
            folder: String::new(),
            commit: "a".repeat(40),
            files: BTreeMap::new(),
        });
        forge_testkit::write(root, template::LOCK, &lock.to_toml());
        let pinned = why().expect("it's installed");
        assert!(
            pinned.contains("`pixelbots template update retro`"),
            "{pinned}"
        );
    }
}
