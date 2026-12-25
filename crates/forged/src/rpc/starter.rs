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

use super::factory_edit::{blocking, in_force, load, made, rewrite_from, text_of, trust_yours};
use super::{Failure, host, trial};
use crate::daemon::Daemon;
use crate::inside::folder::Folder;
use crate::setups;
use forge_core::config::{BotToml, Factory, narrowing_taken};
use forge_core::launch;
use forge_core::starter;
use forge_proto::{
    StarterAddParams, StarterAdded, StarterBot, StarterSuggestParams, StarterSuggestions,
};
use std::collections::BTreeSet;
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
    // The folder the main project works in, if it has one; else yours.
    let main = host.workplaces().find(host.projects().main().name.as_str());
    let folder = main
        .ok()
        .and_then(|place| place.folder)
        .map(|folder| folder.path.display().to_string())
        .or_else(|| p.folder.clone());
    let (found, unread) = match folder.clone() {
        None if p.read => (
            None,
            Some("the main project has no folder and none was given".into()),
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
    // A project may hold its factory (Forge's own holds `forge/`); a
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
    let channels = text_of(&host, CHANNELS).await?;
    let loaded = load(daemon, &host, |why| {
        format!("the factory can't be used: {why}; fix it first")
    })
    .await?;

    let adding = chosen(&p, &loaded.factory)?;
    let mut files: Vec<(String, String)> = adding.iter().flat_map(Adding::files).collect();
    // retro-bot posts in #retro, made with it unless the factory has one.
    let retro = p.bots.iter().any(|id| id == starter::RETRO_BOT)
        && loaded.factory.channel("retro").is_none();
    let mut with_retro = None;
    if retro {
        in_force(&host, CHANNELS, channels.as_deref()).await?;
        let theirs = starter::file(CHANNELS).unwrap_or_default();
        let mut text = channels.clone().unwrap_or_default();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
        text.push_str(theirs);
        files.push((CHANNELS.to_string(), text.clone()));
        with_retro = Some(Channels {
            was: channels,
            text,
        });
    }

    let (refused, tried) = trial::tried(daemon, &host, files.clone()).await?;
    if !refused.is_empty() {
        return Err(Failure::conflict(format!(
            "the factory wouldn't load with them; nothing was written:\n{}",
            refused.join("\n")
        )));
    }
    let root = host.path.clone();
    blocking("bots", move || write(&root, &adding, with_retro.as_ref())).await?;
    // Written first: a crash before this leaves files nobody trusted, which
    // the next load asks you about, never trust in files that aren't there.
    let waiting = tried
        .map(|after| setups::added(&loaded.factory, &after))
        .unwrap_or_default();
    let (wrote, wait) = (files.clone(), waiting.clone());
    host.write(daemon.now_ms(), move |tx| {
        trust_yours(tx, &wrote, &[])?;
        for bot in &wait {
            crate::setups::added_waits(tx, bot)?;
        }
        Ok(())
    })
    .await?;
    load(daemon, &host, |why| {
        format!("the bots are written, but the factory doesn't load now: {why}")
    })
    .await?;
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
        Err(Failure::invalid(problems.join("\n")))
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

/// The new `text` of `channels.toml`, made from what it `was`.
struct Channels {
    was: Option<String>,
    text: String,
}

/// Write each of `adding` into the factory at `root` as `bots/<id>/`, then
/// its `channels.toml` if given: all of it, or nothing. Half of it would
/// wait for your trust, and be in the way of the next try. Nothing is
/// written if a folder of one of their names is there now, or if
/// `channels.toml` isn't what it was.
fn write(root: &Path, adding: &[Adding], channels: Option<&Channels>) -> Result<(), Failure> {
    let bots = made(root, "bots", "bots")?;
    if let Some(there) = adding.iter().find(|a| bots.has(&a.id)) {
        return Err(Failure::conflict(format!(
            "bots/{} is in the factory folder already; nothing was written",
            there.id
        )));
    }
    let mut put = Vec::new();
    let written = put_in(root, &bots, adding, channels, &mut put);
    if written.is_err() {
        for id in put {
            if let Err(e) = bots.remove_whole(id) {
                tracing::warn!(bot = id, error = %e, "a bot that wasn't added stays");
            }
        }
    }
    written
}

/// [`write`], saying in `put` which bots are in `bots` so far.
fn put_in<'a>(
    root: &Path,
    bots: &Folder,
    adding: &'a [Adding],
    channels: Option<&Channels>,
    put: &mut Vec<&'a str>,
) -> Result<(), Failure> {
    for a in adding {
        let files = [("bot.toml", &*a.toml), ("system.md", &*a.system)];
        bots.put_whole(&a.id, files)
            .map_err(|e| Failure::conflict(format!("bots/{} can't be written: {e}", a.id)))?;
        put.push(&a.id);
    }
    // After the bots: #retro never names one that isn't there.
    match channels {
        Some(c) => rewrite_from(root, CHANNELS, c.was.as_deref(), &c.text),
        None => Ok(()),
    }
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

    /// Bots are added all or not at all: half of them would wait for your
    /// trust, and be refused as there already when you try again.
    #[test]
    fn bots_that_cant_all_be_written_leave_none() {
        let adding: Vec<Adding> = ["qa", "ops"]
            .map(|id| Adding {
                id: id.into(),
                toml: "[bot]\n".into(),
                system: "Work.".into(),
            })
            .into();
        let factory = tempfile::tempdir().unwrap();
        let root = factory.path();
        forge_testkit::write(root, "bots/lead/bot.toml", "yours");
        // Forge writes `channels.toml` beside it first: a folder is in the way.
        let in_the_way = root.join(".channels.toml.forge-new");
        std::fs::create_dir(&in_the_way).unwrap();
        let channels = |was: Option<&str>| Channels {
            was: was.map(String::from),
            text: "[[channel]]\n".into(),
        };
        write(root, &adding, Some(&channels(None))).expect_err("no channels.toml");
        let bots = || {
            let there = std::fs::read_dir(root.join("bots")).unwrap();
            let mut names: Vec<_> = there.map(|e| e.unwrap().file_name()).collect();
            names.sort();
            names
        };
        assert_eq!(bots(), ["lead"]);
        assert!(!root.join("channels.toml").exists());

        std::fs::remove_dir(&in_the_way).unwrap();
        // You saved the file since it was read: yours stays.
        forge_testkit::write(root, "channels.toml", "mine");
        for was in [None, Some("before")] {
            let why = write(root, &adding, Some(&channels(was))).expect_err("it's changed");
            let said = why.into_rpc().message;
            assert!(
                said.contains("was changed outside Forge just now"),
                "{said}"
            );
            assert_eq!(bots(), ["lead"]);
            let kept = std::fs::read_to_string(root.join("channels.toml")).unwrap();
            assert_eq!(kept, "mine");
        }

        write(root, &adding, Some(&channels(Some("mine")))).expect("they're added now");
        assert_eq!(bots(), ["lead", "ops", "qa"]);
        let again = write(root, &adding, None).expect_err("there already");
        assert!(again.into_rpc().message.contains("nothing was written"));
        assert_eq!(bots(), ["lead", "ops", "qa"], "those there stay");
    }
}
