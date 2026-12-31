//! Bots that come to a factory (ADR 22, ADR 51): the factory as it would be
//! with them, and their folders, `bots/<id>/`, written all or not at all.
//!
//! A bot's files are on disk before the store says they're yours. If forged
//! is killed between the two, what it left isn't the bot you said yes to: the
//! yes isn't stored either. [`clear_left`] takes such folders away before
//! the factory loads, and you're still asked.

use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::inside::ReadError;
use crate::inside::folder::Folder;
use forge_core::approval::{ApprovalKind, ApprovalStatus, Ask};
use forge_core::chat::YOU;
use forge_core::config::MAX_GUARDED;
use forge_core::new_bot::{MAX_NEW_BOTS, NewBot};
use forge_core::template;
use forge_store::memories::gone;
use forge_store::{Connection, StoreError, Tx, approvals, factory_files};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

/// The two files of a bot to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotFiles {
    pub id: String,
    pub toml: String,
    pub system: String,
}

impl BotFiles {
    pub fn of(bot: &NewBot) -> Self {
        let [(_, toml), (_, system)] = bot.files();
        Self {
            id: bot.id.to_string(),
            toml,
            system,
        }
    }

    /// Each by its path in the factory, with all it holds.
    pub fn by_path(&self) -> [(String, String); 2] {
        let id = &self.id;
        [
            (format!("bots/{id}/bot.toml"), self.toml.clone()),
            (format!("bots/{id}/system.md"), self.system.clone()),
        ]
    }
}

/// The factory as `loaded`, with the bots `new` in it, or why it can't have
/// them, in a few words that both the bot that proposes them and you may be
/// told. Nothing is written.
pub fn joined(
    daemon: &Daemon,
    host: &FactoryHost,
    loaded: &Loaded,
    new: &[NewBot],
) -> Result<Arc<Loaded>, String> {
    if new.len() > MAX_NEW_BOTS {
        return Err(format!("a plan has at most {MAX_NEW_BOTS} new bots"));
    }
    let handle = daemon.me.handle();
    let is_you = |word: &str| word == YOU || handle.as_ref().is_some_and(|h| h.as_str() == word);
    let projects = host.projects();
    for (at, bot) in new.iter().enumerate() {
        let id = &bot.id;
        if !bot.is_as_made() {
            return Err(format!(
                "Forge would make the bot `{id}` otherwise now than it was asked"
            ));
        }
        bot.fits(&loaded.factory, is_you)?;
        let taken = |word: &String| projects.get(word).is_some();
        if let Some(name) = bot.called().iter().find(|word| taken(word)) {
            return Err(format!("there's a project called `{name}` already"));
        }
        if new[..at].iter().any(|other| other.is_called_as(bot)) {
            return Err(format!("two of the new bots would be called `{id}`"));
        }
        // One that isn't loaded: it waits for your trust, or isn't a bot.
        if let Some(folder) = folder_of(&host.path, id.as_str(), None)? {
            return Err(format!("the factory has a folder {folder} already"));
        }
        // Your answers "always on this Mac" are kept by a bot's id and
        // outlive it: they'd be this one's too, and no ask says so.
        if !host.local.grants(id).is_empty() {
            return Err(format!(
                "this Mac keeps rules for an earlier bot called `{id}`, which a new one would \
                 get; it needs another id"
            ));
        }
    }
    loaded.with_bots(new).map(Arc::new)
}

/// The folder of a bot `id` that the factory at `root` has, among its own or
/// a template's other than `but`; the error is why it can't be known.
fn folder_of(root: &Path, id: &str, but: Option<&str>) -> Result<Option<String>, String> {
    let mut folders = vec![format!("bots/{id}")];
    match std::fs::read_dir(root.join(template::FOLDER)) {
        Ok(templates) => {
            for template in templates {
                let name = template
                    .map_err(|e| format!("can't read {}: {e}", template::FOLDER))?
                    .file_name();
                // A bot is loaded from no other: a template's name is a slug.
                let name = name.to_str().filter(|name| Some(*name) != but);
                folders.extend(name.map(|name| format!("{}/{name}/bots/{id}", template::FOLDER)));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(format!("can't read {}: {e}", template::FOLDER)),
    }
    let there = |folder: &String| root.join(folder).symlink_metadata().is_ok();
    Ok(folders.into_iter().find(there))
}

/// Why bots `ids` can't be new in the factory at `root`, which loads
/// without another of their ids: a folder of one, outside the template
/// `but`, may be of a bot that came back and waits for your trust. It has
/// its memories still.
pub fn not_new(root: &Path, ids: &[String], but: Option<&str>) -> Result<(), String> {
    for id in ids {
        if let Some(folder) = folder_of(root, id, but)? {
            return Err(format!(
                "{folder} is in the factory folder already, and Forge doesn't use it: answer \
                 the ask to trust it, or move it away, first"
            ));
        }
    }
    Ok(())
}

fn free(folder: &Folder, bots: &[BotFiles]) -> Result<(), String> {
    match bots.iter().find(|bot| folder.has(&bot.id)) {
        Some(there) => Err(format!(
            "bots/{} is in the factory folder already; nothing was written",
            there.id
        )),
        None => Ok(()),
    }
}

/// Drop the memories earlier bots left under `ids`, which bots about to be
/// added have. Memories are kept by a bot's id and outlive it.
///
/// This is done before the new bots' files are there. If forged is killed
/// once they are, the next load asks you to trust them, and a yes to that
/// drops nothing: it can't tell a new bot from one whose folder came back.
pub async fn forget_memories(
    daemon: &Daemon,
    host: &FactoryHost,
    ids: Vec<String>,
) -> Result<(), String> {
    let all = move |tx: &mut Tx<'_>| ids.iter().try_for_each(|id| gone::earlier_bots(tx, id));
    let dropped = host.write(daemon.now_ms(), all).await;
    dropped
        .map_err(|e| format!("can't drop the memories of an earlier bot: {e}; nothing was added"))
}

/// Write each of `bots` into the factory at `root` as `bots/<id>/`: all of
/// them, or nothing. Half of it would wait for your trust, and be in the way
/// of the next try. Nothing is written if a folder of one of their names is
/// there now.
pub fn write(root: &Path, bots: &[BotFiles]) -> Result<(), String> {
    let folder = in_bots(root)?;
    free(&folder, bots)?;
    for (at, bot) in bots.iter().enumerate() {
        let files = [("bot.toml", &*bot.toml), ("system.md", &*bot.system)];
        if let Err(e) = folder.put_whole(&bot.id, files) {
            removed(&folder, &bots[..at]);
            return Err(format!("bots/{} can't be written: {e}", bot.id));
        }
    }
    Ok(())
}

/// Take away the `bots` that [`write`] just wrote, as they didn't become
/// yours.
pub fn take_back(root: &Path, bots: &[BotFiles]) {
    match in_bots(root) {
        Ok(folder) => removed(&folder, bots),
        Err(why) => tracing::warn!(%why, "bots that weren't made stay"),
    }
}

fn removed(folder: &Folder, bots: &[BotFiles]) {
    for bot in bots {
        if let Err(e) = folder.remove_whole(&bot.id) {
            tracing::warn!(bot = bot.id, error = %e, "a bot that wasn't made stays");
        }
    }
}

/// The factory's folder of bots, made if it's missing.
fn in_bots(root: &Path) -> Result<Folder, String> {
    let factory = Folder::open(root, "").map_err(|e| format!("can't open the factory: {e}"))?;
    factory.make("bots").map_err(|e| format!("bots/: {e}"))
}

/// Take away what a killed forged left of bots you're still asked about.
/// Only a folder that holds exactly the two files as they were shown, and
/// that nobody trusts, is that: anything else there is yours, and stays.
pub async fn clear_left(host: &FactoryHost) -> Result<(), StoreError> {
    let left = host.store.read(untrusted).await?;
    if left.is_empty() {
        return Ok(());
    }
    let root = host.path.clone();
    let cleared = tokio::task::spawn_blocking(move || {
        let folder = match in_bots(&root) {
            Ok(folder) => folder,
            Err(why) => return tracing::warn!(%why, "what's left of new bots isn't looked at"),
        };
        for bot in left {
            if let Err(e) = folder.remove_unfinished(&bot.id) {
                tracing::warn!(bot = bot.id, error = %e, "a half-written bot stays");
            }
            if holds_only(&root, &bot) {
                tracing::warn!(bot = bot.id, "a bot whose making was cut off is removed");
                removed(&folder, &[bot]);
            }
        }
    });
    let failed = |e| StoreError::Conflict(format!("clearing bots/ failed: {e}"));
    cleared.await.map_err(failed)
}

/// The bots of every ask that waits whose `bot.toml` isn't in force.
fn untrusted(conn: &Connection) -> Result<Vec<BotFiles>, StoreError> {
    let mut bots = Vec::new();
    for bot in waiting(conn)? {
        let bot = BotFiles::of(&bot);
        let [(toml, _), _] = bot.by_path();
        let known = factory_files::get(conn, &toml)?;
        if known.is_none_or(|file| file.trusted.is_none()) {
            bots.push(bot);
        }
    }
    Ok(bots)
}

/// Every new bot that waits for your yes, by itself or in a plan.
pub fn waiting(conn: &Connection) -> Result<Vec<NewBot>, StoreError> {
    let mut bots = Vec::new();
    for kind in [ApprovalKind::Plan, ApprovalKind::NewBot] {
        for asked in approvals::of_kind(conn, kind, ApprovalStatus::Pending)? {
            match asked.ask {
                Ask::Plan(plan) => bots.extend(plan.new_bots),
                Ask::NewBot(ask) => bots.push(ask.bot),
                _ => {}
            }
        }
    }
    Ok(bots)
}

/// Whether the factory's `bots/<id>` is a folder with `bot`'s two files as
/// they are, and nothing else.
fn holds_only(root: &Path, bot: &BotFiles) -> bool {
    let folder = root.join("bots").join(&bot.id);
    let real = folder.symlink_metadata().is_ok_and(|at| at.is_dir());
    let count = std::fs::read_dir(&folder).map(Iterator::count);
    let as_asked = |(rel, text): &(String, String)| {
        let there: Result<String, ReadError> = crate::inside::read(root, rel, MAX_GUARDED);
        there.is_ok_and(|there| there == *text)
    };
    real && count.is_ok_and(|n| n == 2) && bot.by_path().iter().all(as_asked)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(id: &str) -> BotFiles {
        BotFiles {
            id: id.into(),
            toml: "[bot]\n".into(),
            system: "Work.".into(),
        }
    }

    fn in_folder(root: &Path) -> Vec<String> {
        let there = std::fs::read_dir(root.join("bots")).unwrap();
        let mut names: Vec<_> = there
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Bots are added all or not at all: half of them would wait for your
    /// trust, and be refused as there already when you try again.
    #[test]
    fn bots_that_cant_all_be_written_leave_none() {
        let factory = tempfile::tempdir().unwrap();
        let root = factory.path();
        forge_testkit::write(root, "bots/lead/bot.toml", "yours");
        // The last one's folder is there by the time it's written.
        write(root, &[files("qa"), files("ops"), files("qa")]).expect_err("bots/qa is in the way");
        assert_eq!(in_folder(root), ["lead"]);

        let two = [files("qa"), files("ops")];
        write(root, &two).expect("they're added now");
        assert_eq!(in_folder(root), ["lead", "ops", "qa"]);
        let again = write(root, &two).expect_err("there already");
        assert!(again.contains("nothing was written"), "{again}");
        assert_eq!(in_folder(root), ["lead", "ops", "qa"], "those there stay");
        take_back(root, &two[..1]);
        assert_eq!(in_folder(root), ["lead", "ops"]);
    }

    /// What you changed in such a folder, put beside it or linked there
    /// isn't what forged left.
    #[test]
    fn only_a_folder_with_exactly_what_was_asked_is_one_forged_left() {
        let factory = tempfile::tempdir().unwrap();
        let root = factory.path();
        let bot = files("docs");
        assert!(!holds_only(root, &bot), "nothing is there");
        write(root, std::slice::from_ref(&bot)).unwrap();
        assert!(holds_only(root, &bot));
        forge_testkit::write(root, "bots/docs/notes.md", "yours");
        assert!(!holds_only(root, &bot), "more in it");
        std::fs::remove_file(root.join("bots/docs/notes.md")).unwrap();
        forge_testkit::write(root, "bots/docs/system.md", "yours");
        assert!(!holds_only(root, &bot), "another text");
        std::fs::remove_dir_all(root.join("bots/docs")).unwrap();
        write(root, &[files("other")]).unwrap();
        std::os::unix::fs::symlink(root.join("bots/other"), root.join("bots/docs")).unwrap();
        assert!(!holds_only(root, &bot), "a link");
    }
}
