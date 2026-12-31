//! What's on this Mac of a bot you deleted (ADR 71), once its rows are gone:
//! its folder in the factory, and what you always allowed it, which is kept by
//! its id and a new bot of that id would have.
//!
//! The store says which bots these are until that's done, so a forged that was
//! killed in between does it as it opens the factory, before it reads its
//! files. It's tried once: whatever has that name later isn't Forge's to
//! remove.

use crate::host::FactoryHost;
use crate::inside::ReadError;
use crate::inside::folder::{Folder, parted};
use forge_core::Slug;
use forge_store::{StoreError, Tx, deleted_bots};
use std::path::Path;

/// Do what a forged that was killed left of a delete, before the factory
/// loads.
pub async fn finish(host: &FactoryHost, now_ms: i64) -> Result<(), StoreError> {
    for (bot, folder) in host.store.read(deleted_bots::leaving).await? {
        if let Err(why) = take_away(host, &bot, &folder).await {
            tracing::warn!(factory = %host.id, %bot, %why, "a deleted bot left something");
        }
        said_gone(host, now_ms, &bot).await?;
    }
    Ok(())
}

/// Remove `bot`'s `folder` and forget its rules, or say what stays and why.
/// No load may read the folder meanwhile.
pub async fn take_away(host: &FactoryHost, bot: &Slug, folder: &str) -> Result<(), String> {
    let forgot = host.local.forget_grants(&[bot.to_string()]);
    let (root, its) = (host.path.clone(), folder.to_string());
    let removed = tokio::task::spawn_blocking(move || remove(&root, &its)).await;
    let removed = removed.unwrap_or_else(|e| Err(e.to_string()));
    removed.map_err(|e| format!("{folder} stays in the factory's folder: {e}"))?;
    forgot.map_err(|e| format!("what you always allowed it is still kept: {e:#}"))
}

/// `bot`'s files aren't Forge's to remove any more.
pub async fn said_gone(host: &FactoryHost, now_ms: i64, bot: &Slug) -> Result<(), StoreError> {
    let bot = bot.clone();
    let gone = move |tx: &mut Tx<'_>| deleted_bots::left(tx, &bot);
    host.write(now_ms, gone).await
}

fn remove(root: &Path, folder: &str) -> Result<(), String> {
    let (above, name) = parted(folder);
    match Folder::open(root, above) {
        Ok(above) => above.remove_whole(name).map_err(|e| e.to_string()),
        Err(ReadError::NotFound) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::forged_with_factory;
    use forge_core::permissions::{Grant, Mode};

    fn developer() -> Slug {
        Slug::new("developer").expect("an id")
    }

    fn cargo() -> Grant {
        Grant::Command {
            rule: "cargo test …".into(),
            mode: Mode::Always,
        }
    }

    #[tokio::test]
    async fn a_killed_delete_is_finished_and_what_comes_there_later_stays() {
        let (_home, daemon, host) = forged_with_factory().await;
        let bot = developer();
        host.local.grant(&bot, cargo()).expect("kept");
        let folder = host.path.join("bots/developer");
        assert!(folder.is_dir());
        let gone = bot.clone();
        let deleted = host.write_projects(daemon.now_ms(), move |tx| {
            deleted_bots::delete(tx, &gone, "bots/developer")
        });
        deleted.await.expect("written").expect("nothing in the way");

        finish(&host, daemon.now_ms()).await.expect("finished");
        assert!(!folder.exists());
        assert!(host.path.join("bots/lead").is_dir());
        assert!(host.local.grants(&bot).is_empty());

        // A bot you make by hand under that name.
        forge_testkit::write(&host.path, "bots/developer/bot.toml", "yours");
        finish(&host, daemon.now_ms()).await.expect("nothing to do");
        assert!(folder.is_dir());
    }

    /// A link is removed, and never what it leads to.
    #[tokio::test]
    async fn only_whats_in_the_factory_is_removed() {
        let (home, _daemon, host) = forged_with_factory().await;
        let outside = home.path().join("outside");
        std::fs::rename(host.path.join("bots/developer"), &outside).expect("moved out");
        let link = host.path.join("bots/developer");
        std::os::unix::fs::symlink(&outside, &link).expect("linked");
        let gone = take_away(&host, &developer(), "bots/developer").await;
        gone.expect("removed");
        link.symlink_metadata().expect_err("it's gone");
        assert!(outside.join("bot.toml").exists());

        let bots = host.path.join("bots");
        let aside = home.path().join("aside");
        std::fs::rename(&bots, &aside).expect("moved out");
        std::os::unix::fs::symlink(&aside, &bots).expect("linked");
        let refused = take_away(&host, &Slug::new("lead").expect("an id"), "bots/lead").await;
        let why = refused.expect_err("it's outside");
        assert!(
            why.starts_with("bots/lead stays in the factory's folder: "),
            "{why}"
        );
        assert!(aside.join("lead/bot.toml").exists());
    }
}
