//! A card in Ready whose copy can't be made, as your checkout is on no
//! branch (spec §7.1, §10.1): it stays there and starts by itself once
//! there is one. That's still your start: you put it in Ready.

use super::{Starter, Why, Work};
use crate::daemon::Daemon;
use crate::git::copying;
use crate::host::{FactoryHost, post_notice};
use crate::redaction;
use forge_core::Slug;
use forge_core::chat::Place;
use forge_store::cards::{self, Card};
use forge_store::{Connection, StoreError, Tx, card_copies};
use std::collections::HashSet;
use std::sync::Arc;

/// The folders that copies are made of and that are on no branch now.
pub(super) fn on_no_branch(host: &FactoryHost) -> HashSet<Slug> {
    let folders = host.local.folders().into_iter();
    folders
        .filter(|f| host.local.copying(&f.name).copies && copying::is_on_none(&f.path))
        .map(|f| f.name)
        .collect()
}

/// Look in every factory, again and again, whether a card held can start.
pub async fn keep_looking(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !daemon.is_draining() {
        ticks.tick().await;
        for host in daemon.hosts() {
            if let Err(e) = look(&daemon, &host).await {
                tracing::error!(factory = %host.id, error = %e, "cards in Ready can't be looked at");
            }
        }
    }
}

async fn look(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>) -> Result<(), StoreError> {
    let held = host.store.read(cards::held).await?;
    if held.is_empty() {
        return Ok(());
    }
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = match Starter::new(daemon, host, secrets) {
        Ok(starter) => starter,
        Err(why) => {
            tracing::warn!(%why, "cards in Ready wait until the factory can be used");
            return Ok(());
        }
    };
    let begun = host.write(daemon.now_ms(), move |tx| {
        let mut begun = Vec::new();
        for number in held {
            begun.extend(starter.start_held(tx, number)?.and_then(Work::run));
        }
        Ok(begun)
    });
    super::drive(daemon, host, begun.await?);
    Ok(())
}

impl Starter {
    /// Where the first copy of a new card of `project` would begin, by its
    /// path, if that's on no branch.
    pub(crate) fn holds_new(&self, project: &str) -> Option<String> {
        let folder = self.places.find(project).ok()?.folder?;
        let held = self.on_no_branch.contains(&folder.name);
        held.then(|| folder.path.display().to_string())
    }

    /// Where `card` would begin its copy, by its path, if that's on no
    /// branch.
    pub(crate) fn held_by(
        &self,
        conn: &Connection,
        card: &Card,
    ) -> Result<Option<String>, StoreError> {
        let Some(at) = self.holds_new(&card.project) else {
            return Ok(None);
        };
        let has_begun = card_copies::of_card(conn, card.number)?.is_some()
            || card_copies::checkout(conn, card.number)?.is_some();
        Ok((!has_begun).then_some(at))
    }

    /// Keep `card` in Ready until the folder `at` is on a branch, and say
    /// so once.
    pub(super) fn hold(&self, tx: &mut Tx<'_>, card: &Card, at: &str) -> Result<(), StoreError> {
        if !cards::hold(tx, card.number)? {
            return Ok(());
        }
        let text = format!(
            "card #{} can't start: {at} is on no branch. It starts once it's on one.",
            card.number
        );
        let id = self.ids.new_uuid().to_string();
        let chat = Place::Project(&card.project).to_string();
        post_notice(tx, &id, &chat, &text, None)
    }

    /// Start card `number`, which was held, if it can start now.
    fn start_held(&self, tx: &mut Tx<'_>, number: i64) -> Result<Option<Work>, StoreError> {
        let Some(card) = cards::get(tx.conn(), number)? else {
            return Ok(None);
        };
        let Some(bot) = cards::starts(tx.conn(), &card)? else {
            // Whoever changed it so that it doesn't start may change it
            // again, and it's looked at then.
            cards::let_go(tx, number)?;
            return Ok(None);
        };
        if self.held_by(tx.conn(), &card)?.is_some() {
            return Ok(None);
        }
        cards::let_go(tx, number)?;
        match self.start(tx, &card, &bot, Why::Ready)? {
            Ok(work) => Ok(Some(work)),
            Err(why) => {
                self.cant_start(tx, &card, &why)?;
                Ok(None)
            }
        }
    }
}
