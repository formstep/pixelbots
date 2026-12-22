//! First launch (spec §13.1, ADR 22): `starter.suggest` reads your
//! project's folder, with your OK, and ticks the built-in `starter`
//! template's bots by what it holds and what you said; `starter.add` writes
//! the bots you pick into the factory as its own, each as the starter has it
//! or as you narrowed its permissions. Only you call them: a bot's session
//! calls its tools and nothing else (`server`).
//!
//! Adding is tried first, as installing a template is ([`trial`]): the
//! factory loads with the bots, or nothing is written. What's written is
//! trusted as yours and left uncommitted, for you to commit.

use super::factory_edit::{blocking, first, in_force, inside, read, replace};
use super::{Failure, host, trial};
use crate::daemon::Daemon;
use crate::setups;
use forge_core::config::{BotToml, Factory, is_guarded, narrowing_taken};
use forge_core::launch;
use forge_core::starter;
use forge_core::trust::{TrustSource, Version};
use forge_proto::{
    StarterAddParams, StarterAdded, StarterBot, StarterSuggestParams, StarterSuggestions, code,
};
use forge_store::factory_files;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

const CHANNELS: &str = "channels.toml";
/// The most of a folder's path said back.
const MOST_PATH: usize = 300;

/// `starter.suggest`.
pub async fn suggest(
    daemon: &Daemon,
    p: StarterSuggestParams,
) -> Result<StarterSuggestions, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    // The project the factory works on, if one is linked; else yours.
    let folder = host
        .local
        .default_project()
        .map(|project| project.path.display().to_string())
        .or_else(|| p.folder.clone());
    let (found, unread) = match folder.clone() {
        None if p.read => (
            None,
            Some("no project is linked and no folder was given".into()),
        ),
        None => (None, None),
        Some(folder) => {
            let factory = host.path.clone();
            let home = std::env::var_os("HOME").map(PathBuf::from);
            // Your yes was to the folder you were told of: one linked
            // since isn't read on it.
            let yes = p
                .read
                .then_some(p.folder.as_deref() == Some(folder.as_str()));
            blocking("your folder", move || {
                Ok(looked_at(&folder, &factory, home.as_deref(), yes))
            })
            .await?
        }
    };
    let bots = launch::suggest(found.as_ref(), &p.answer)
        .into_iter()
        .filter_map(|s| {
            let (toml, _) = starter::bot(s.bot)?;
            let theirs: BotToml = toml::from_str(toml).ok()?;
            let path = format!("bots/{}/bot.toml", s.bot);
            let (mut permissions, mut refused) = (launch::summary(&theirs.permissions), Vec::new());
            if let Some(mine) = p.narrowed.get(s.bot).filter(|m| *m != toml) {
                match narrowing_taken(&path, toml, mine) {
                    Ok(()) => {
                        if let Ok(mine) = toml::from_str::<BotToml>(mine) {
                            permissions = launch::summary(&mine.permissions);
                        }
                    }
                    Err(why) => refused = why,
                }
            }
            Some(StarterBot {
                id: s.bot.to_string(),
                name: theirs.bot.name,
                job: theirs.bot.description,
                permissions,
                bot_toml: toml.to_string(),
                ticked: s.why.is_none(),
                why: s.why.map(ToString::to_string),
                refused,
            })
        })
        .collect();
    Ok(StarterSuggestions {
        folder: folder.map(|f| launch::escaped(&f, MOST_PATH)),
        found: found.as_ref().map(launch::said),
        unread,
        bots,
    })
}

/// What `folder` holds, or why Forge won't read it: a project's folder, in
/// a repository, that's neither the factory's nor your home folder.
/// What Forge says of `folder`: why it won't read it, even before you're
/// asked (so it doesn't ask); with your `yes`, what it read there, if your
/// yes was to this folder.
fn looked_at(
    folder: &str,
    factory: &Path,
    home: Option<&Path>,
    yes: Option<bool>,
) -> (Option<launch::Repo>, Option<String>) {
    let dir = match project_folder(folder, factory, home) {
        Ok(dir) => dir,
        Err(why) => return (None, Some(why)),
    };
    let shown = launch::escaped(folder, MOST_PATH);
    match yes {
        None => (None, None),
        Some(false) => (
            None,
            Some(format!(
                "you said yes to another folder than {shown}, so I read nothing"
            )),
        ),
        Some(true) => match launch::read(&dir, launch::Bounds::default()) {
            Ok(repo) => (Some(repo), None),
            Err(e) => (
                None,
                Some(format!(
                    "I couldn't read {shown}: {}",
                    launch::shown(&e.to_string())
                )),
            ),
        },
    }
}

/// `folder`, if it's a project's that Forge may read: a full path to a
/// folder in a repository that isn't your home, `/` or in the factory.
/// Only names are looked at here, no file read.
fn project_folder(folder: &str, factory: &Path, home: Option<&Path>) -> Result<PathBuf, String> {
    let given = Path::new(folder);
    let shown = launch::escaped(folder, MOST_PATH);
    if !given.is_absolute() {
        return Err(format!("{shown} isn't a full path, so I read nothing"));
    }
    let Ok(dir) = given.canonicalize() else {
        return Err(format!("I can't find {shown}, so I read nothing"));
    };
    if home.is_some_and(|h| h.canonicalize().is_ok_and(|h| h == dir)) || dir.parent().is_none() {
        return Err(format!(
            "{shown} isn't a project's folder, so I read nothing; run `forge` in your project's \
             folder to have it read"
        ));
    }
    // A project may hold its factory (Forge's own holds `forge-dev/`); a
    // folder in the factory is no project's.
    let factory = factory
        .canonicalize()
        .unwrap_or_else(|_| factory.to_path_buf());
    if dir.starts_with(&factory) {
        return Err(format!(
            "{shown} is the factory's folder, where bots never work, so I read nothing; run \
             `forge` in your project's folder to have it read"
        ));
    }
    if !dir.ancestors().any(|a| a.join(".git").exists()) {
        return Err(format!("{shown} isn't in a repository, so I read nothing"));
    }
    Ok(dir)
}

/// `starter.add`.
pub async fn add(daemon: &Daemon, p: StarterAddParams) -> Result<StarterAdded, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let _one_at_a_time = host.factory_file.lock().await;
    let (root, path) = (host.path.clone(), host.path.join(CHANNELS));
    let channels = blocking(CHANNELS, move || read(&root, &path, CHANNELS)).await?;
    let loaded = host.reload(daemon).await.map_err(|issues| {
        conflict(format!(
            "the factory can't be used: {}; fix it first",
            first(&issues)
        ))
    })?;

    let adding = chosen(&p, &loaded.factory)?;
    let mut files: Vec<(String, String)> = adding.iter().flat_map(Adding::files).collect();
    // retro-bot posts in #retro, made with it unless the factory has one.
    let retro = p.bots.iter().any(|id| id == starter::RETRO_BOT)
        && loaded.factory.channel("retro").is_none();
    let mut channels_now = None;
    if retro {
        in_force(&host, CHANNELS, channels.as_deref()).await?;
        let theirs = starter::file(CHANNELS).unwrap_or_default();
        let mut text = channels.unwrap_or_default();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
        text.push_str(theirs);
        files.push((CHANNELS.to_string(), text.clone()));
        channels_now = Some(text);
    }

    let (refused, tried) = trial::tried(daemon, &host, files.clone()).await?;
    if !refused.is_empty() {
        return Err(conflict(format!(
            "the factory wouldn't load with them; nothing was written:\n{}",
            refused.join("\n")
        )));
    }
    let root = host.path.clone();
    blocking("bots", move || {
        write(&root, &adding, channels_now.as_deref())
    })
    .await?;
    let guarded: Vec<(String, Vec<u8>)> = files
        .iter()
        .filter(|(rel, _)| is_guarded(rel))
        .map(|(rel, text)| (rel.clone(), text.clone().into_bytes()))
        .collect();
    // Written first: a crash before this leaves files nobody trusted, which
    // the next load asks you about, never trust in files that aren't there.
    let waiting = tried
        .map(|after| setups::added(&loaded.factory, &after))
        .unwrap_or_default();
    let wait = waiting.clone();
    host.write(daemon.now_ms(), move |tx| {
        for (rel, bytes) in guarded {
            factory_files::trust(tx, &rel, &Version::new(bytes), TrustSource::You)?;
        }
        for bot in &wait {
            forge_store::setups::wait_for(tx, bot)?;
        }
        Ok(())
    })
    .await?;
    if let Err(issues) = host.reload(daemon).await {
        return Err(conflict(format!(
            "the bots are written, but the factory doesn't load now: {}",
            first(&issues)
        )));
    }
    Ok(StarterAdded {
        bots: p.bots,
        files: files.into_iter().map(|(rel, _)| rel).collect(),
        setups: waiting,
    })
}

/// The bots `p` adds to `factory`, each as the starter has it or as you
/// narrowed it; or every reason it can't add them.
fn chosen(p: &StarterAddParams, factory: &Factory) -> Result<Vec<Adding>, Failure> {
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    let mut adding: Vec<Adding> = Vec::new();
    for id in &p.bots {
        let Some((toml, system)) = starter::bot(id) else {
            problems.push(format!("the starter has no bot `{}`", id.escape_default()));
            continue;
        };
        if !seen.insert(id.as_str()) {
            problems.push(format!("`{id}` is named twice"));
            continue;
        }
        if factory.bots.keys().any(|b| b.as_str() == id) {
            problems.push(format!("a bot `{id}` is in the factory already"));
            continue;
        }
        let path = format!("bots/{id}/bot.toml");
        let toml = match p.narrowed.get(id) {
            Some(mine) if mine != toml => match narrowing_taken(&path, toml, mine) {
                Ok(()) => mine.as_str(),
                Err(why) => {
                    problems.extend(why);
                    continue;
                }
            },
            _ => toml,
        };
        adding.push(Adding {
            id: id.clone(),
            toml: toml.to_string(),
            system: system.to_string(),
        });
    }
    for id in p.narrowed.keys().filter(|id| !p.bots.contains(id)) {
        let id = id.escape_default();
        problems.push(format!(
            "`{id}` was narrowed, but isn't one of the bots to add"
        ));
    }
    if p.bots.is_empty() {
        problems.push("no bots to add".into());
    }
    if problems.is_empty() {
        Ok(adding)
    } else {
        Err(invalid(problems.join("\n")))
    }
}

/// A starter bot to add, as it'll be written.
struct Adding {
    id: String,
    toml: String,
    system: String,
}

impl Adding {
    /// Its files, by path in the factory.
    fn files(&self) -> [(String, String); 2] {
        let id = &self.id;
        [
            (format!("bots/{id}/bot.toml"), self.toml.clone()),
            (format!("bots/{id}/system.md"), self.system.clone()),
        ]
    }
}

/// Write each of `adding` into the factory at `root` as `bots/<id>/`, then
/// `channels` as its `channels.toml` if given. Nothing is written if a
/// folder of one of their names is there now.
fn write(root: &Path, adding: &[Adding], channels: Option<&str>) -> Result<(), Failure> {
    let bots = root.join("bots");
    std::fs::create_dir_all(&bots).map_err(|e| internal(&e))?;
    inside(root, &bots, "bots")?;
    if let Some(there) = adding
        .iter()
        .find(|a| bots.join(&a.id).symlink_metadata().is_ok())
    {
        return Err(conflict(format!(
            "bots/{} is in the factory folder already; nothing was written",
            there.id
        )));
    }
    for a in adding {
        // Made beside its place, then moved there whole: a load sees all of
        // the bot or none (a folder starting with `.` isn't loaded). A
        // crash's leftover goes first.
        let staged = bots.join(format!(".{}.forge-new", a.id));
        match std::fs::remove_dir_all(&staged) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(internal(&e)),
            _ => {}
        }
        std::fs::create_dir(&staged).map_err(|e| internal(&e))?;
        let moved = trial::write_in(&staged, "bot.toml", &a.toml)
            .and_then(|()| trial::write_in(&staged, "system.md", &a.system))
            .and_then(|()| std::fs::rename(&staged, bots.join(&a.id)));
        if let Err(e) = moved {
            let _ = std::fs::remove_dir_all(&staged);
            return Err(conflict(format!("bots/{} can't be written: {e}", a.id)));
        }
    }
    // After the bots: #retro never names one that isn't there.
    if let Some(text) = channels {
        replace(root, CHANNELS, text.as_bytes()).map_err(|e| internal(&e))?;
    }
    Ok(())
}

fn invalid(why: String) -> Failure {
    Failure::new(code::INVALID_PARAMS, why)
}

fn conflict(why: String) -> Failure {
    Failure::new(code::CONFLICT, why)
}

fn internal(e: &io::Error) -> Failure {
    Failure::new(code::INTERNAL, e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Your home folder isn't a project's, though it may be in a
    /// repository (of your dotfiles).
    #[test]
    fn your_home_folder_isnt_read() {
        let (home, factory) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::create_dir(home.path().join(".git")).unwrap();
        std::fs::write(home.path().join("Cargo.toml"), "").unwrap();
        let folder = home.path().display().to_string();
        let why = project_folder(&folder, factory.path(), Some(home.path())).unwrap_err();
        assert!(why.contains("isn't a project's folder"), "{why}");
        let elsewhere = tempfile::tempdir().unwrap();
        let (read, why) = looked_at(&folder, factory.path(), Some(elsewhere.path()), Some(true));
        assert_eq!((read.expect("read").projects.len(), why), (1, None));
    }
}
