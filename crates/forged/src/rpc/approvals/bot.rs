//! Answering a bot a bot proposes, or new instructions for one there is (spec
//! §8.4, ADR 51): `once` has Forge write the files, from exactly the text
//! you were shown, and `deny` writes nothing.
//!
//! A new bot's files are on disk before the store trusts them and has your
//! yes, in one transaction with all else the ask makes. Meanwhile the
//! factory isn't loaded, so nobody is asked about them; if the transaction
//! fails they're taken back, and if forged is killed they're taken away when
//! it starts ([`new_bots::clear_left`]).

use super::super::Failure;
use super::super::factory_edit::{blocking, load, rewrite_from, trust_yours};
use super::plan::{no, still_open};
use super::{as_shown, diff_lines, info, name_shown, redactor_for};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_approval_notice};
use crate::new_bots::{self, BotFiles};
use crate::plans;
use crate::retold::{self, Now};
use crate::tools::asking::CHANGES_NOTHING_YET;
use forge_core::approval::{Ask, BotChangeAsk, NewBotAsk, Notice, Resolution, YesNo};
use forge_core::approval::{Closed, Was};
use forge_core::diff::Change;
use forge_core::new_bot::{MayDo, NewBot};
use forge_core::redact::Redactor;
use forge_core::text::{Lines, listed};
use forge_proto::ApprovalInfo;
use forge_store::approvals::{self, Approval, NewApproval};
use forge_store::memories::gone;
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, faces};
use std::sync::Arc;
use tokio::sync::OwnedMutexGuard;

/// New bots whose files are written and not yet yours. No load of the
/// factory begins meanwhile.
pub(super) struct Written<'a> {
    host: &'a FactoryHost,
    bots: Vec<BotFiles>,
    _no_load: OwnedMutexGuard<()>,
}

/// Load the factory as its files are now, without what a killed forged left
/// of a new bot: what `y` is held against. The caller has the lock of its
/// files.
pub(super) async fn as_it_is(daemon: &Daemon, host: &FactoryHost) -> Result<(), Failure> {
    new_bots::clear_left(host).await?;
    let cant = |why: &str| format!("the factory can't be used: {why}; nothing was made");
    load(daemon, host, cant).await.map(drop)
}

impl<'a> Written<'a> {
    /// Write the files of the bots `new`: all, or none.
    pub(super) async fn new(host: &'a FactoryHost, new: &[NewBot]) -> Result<Self, Failure> {
        let no_load = host.hold_loads().await;
        let bots: Vec<BotFiles> = new.iter().map(BotFiles::of).collect();
        let ids: Vec<String> = bots.iter().map(|b| b.id.clone()).collect();
        host.store
            .read(move |conn| {
                for id in ids {
                    forge_store::renamed_bots::must_stay(conn, &id)?;
                }
                Ok(())
            })
            .await?;
        let (root, files) = (host.path.clone(), bots.clone());
        let write = move || new_bots::write(&root, &files).map_err(Failure::conflict);
        blocking("bots", write).await?;
        Ok(Self {
            host,
            bots,
            _no_load: no_load,
        })
    }

    /// What makes them yours, in the transaction that has your yes to
    /// `asked`: what earlier bots with their ids remembered goes, they're
    /// trusted, `loaded` is kept for a run that begins at once, and a notice
    /// says what's new on disk.
    pub(super) fn trusted(
        &self,
        daemon: &Daemon,
        asked: &Approval,
        loaded: Arc<Loaded>,
    ) -> impl FnOnce(&mut Tx<'_>) -> Result<(), StoreError> + Send + 'static {
        let wrote: Vec<(String, String)> = self.bots.iter().flat_map(BotFiles::by_path).collect();
        let ids: Vec<String> = self.bots.iter().map(|bot| bot.id.clone()).collect();
        let tells = tells(daemon, asked, new_on_disk(&self.bots));
        move |tx| {
            for id in &ids {
                forge_store::renamed_bots::must_stay(tx.conn(), id)?;
            }
            for id in &ids {
                gone::earlier_bots(tx, id)?;
            }
            trust_yours(tx, &wrote, &[])?;
            loaded.keep(tx)?;
            // These are actual replacements now: their files are written and
            // trusted in this transaction. A plan may start their first cards
            // before reload, so settle their faces (and deleted marks) here.
            let bots = loaded
                .factory
                .bots
                .keys()
                .map(ToString::to_string)
                .collect::<Vec<_>>();
            faces::settle(tx, &bots)?;
            tells(tx)
        }
    }

    /// The transaction failed: take the files away again.
    pub(super) async fn take_back(self) {
        let (root, bots) = (self.host.path.clone(), self.bots);
        let taken = tokio::task::spawn_blocking(move || new_bots::take_back(&root, &bots)).await;
        if let Err(e) = taken {
            tracing::error!(error = %e, "bots that weren't made may be left");
        }
    }

    /// They're yours: the factory loads with them, so they're in force once
    /// your yes is answered. Your yes stands if it doesn't load.
    pub(super) async fn in_force(self, daemon: &Daemon) {
        let host = self.host;
        drop(self);
        if let Err(issues) = host.reload(daemon).await {
            let first = issues.first().map(ToString::to_string).unwrap_or_default();
            tracing::error!(why = first, "the factory doesn't load with its new bots");
        }
    }
}

/// Posts `text`, what your yes to `asked` changed on disk, where the run that
/// proposed it wrote.
fn tells(
    daemon: &Daemon,
    asked: &Approval,
    text: String,
) -> impl FnOnce(&mut Tx<'_>) -> Result<(), StoreError> + Send + 'static {
    let notice_id = daemon.ids.new_uuid().to_string();
    let (run, channel) = (asked.run_id.clone(), asked.channel.clone());
    let about = Notice::Answers { id: asked.id };
    move |tx| match channel {
        Some(channel) => {
            let run = run.as_deref();
            post_approval_notice(tx, &notice_id, &channel, &text, run, "factory", &about)
        }
        None => Ok(()),
    }
}

/// That your team hasn't `bots` until you commit them.
fn new_on_disk(bots: &[BotFiles]) -> String {
    if let [bot] = bots {
        let id = &bot.id;
        return format!("{id} is new in bots/{id}: commit it to share it with your team.");
    }
    let ids: Vec<String> = bots.iter().map(|bot| bot.id.clone()).collect();
    format!(
        "{} are new in bots/: commit them to share them with your team.",
        listed(&ids)
    )
}

/// Your answer to a new bot by itself.
pub(super) async fn answer(
    daemon: &Daemon,
    host: &FactoryHost,
    (approval, run): (&Approval, Option<&Run>),
    ask: &NewBotAsk,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    if yes == YesNo::No {
        return no(daemon, host, approval, run).await;
    }
    // No project takes its name, and no factory file changes, meanwhile.
    let _one_at_a_time = host.places.lock().await;
    let _one_change = host.factory_file.lock().await;
    still_open(host, approval.id).await?;
    as_it_is(daemon, host).await?;
    let loaded = with(daemon, host, &ask.bot);
    let loaded = loaded.map_err(|why| Failure::conflict(format!("{why}; nothing was made")))?;
    let written = Written::new(host, std::slice::from_ref(&ask.bot)).await?;
    let (id, trusted) = (approval.id, written.trusted(daemon, approval, loaded));
    let made = host.write(daemon.now_ms(), move |tx| {
        let answered = approvals::answer(tx, id, &Resolution::yes_no(YesNo::Yes), "you")?;
        trusted(tx)?;
        Ok::<_, StoreError>(answered)
    });
    let answered = match made.await {
        Ok(answered) => answered,
        Err(e) => {
            written.take_back().await;
            return Err(e.into());
        }
    };
    written.in_force(daemon).await;
    let secrets = redactor_for(daemon, run).await;
    Ok(info(&answered, None, &secrets))
}

/// The factory with `bot` in it, or why it can't be.
fn with(daemon: &Daemon, host: &FactoryHost, bot: &NewBot) -> Result<Arc<Loaded>, String> {
    let loaded = plans::in_use(host)?;
    new_bots::joined(daemon, host, &loaded, std::slice::from_ref(bot))
}

/// Your answer to new instructions for a bot: only its file with them is
/// written. If that changed since you were asked, nothing is, and you're
/// asked anew.
pub(super) async fn answer_change(
    daemon: &Daemon,
    host: &FactoryHost,
    (approval, run): (&Approval, Option<&Run>),
    ask: &BotChangeAsk,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    if yes == YesNo::No {
        return no(daemon, host, approval, run).await;
    }
    let _one_change = host.factory_file.lock().await;
    still_open(host, approval.id).await?;
    let cant = |why: &str| format!("the factory can't be used: {why}; nothing was changed");
    load(daemon, host, cant).await?;
    let unchanged = |why: String| Failure::conflict(format!("{why}; nothing was changed"));
    match retold::now(host, ask).await {
        Now::Cant(why) => return Err(unchanged(why)),
        Now::Changed(text) => {
            let anew = retold::anew(daemon, host, ask, text).await;
            ask_anew(daemon, host, approval, anew.map_err(unchanged)?).await?;
            return Err(unchanged(format!(
                "what `{}` is told changed since, so you're asked again with what it's told now",
                ask.bot
            )));
        }
        // Written before forged stopped: only your answer is missing.
        Now::Written => {}
        Now::AsAsked => {
            let (root, file) = (host.path.clone(), ask.file.clone());
            let Was { was, now } = ask.instructions.clone();
            let write = move || rewrite_from(&root, &file, Some(&was), &now);
            blocking(&ask.file, write).await?;
        }
    }
    let bot = &ask.bot;
    let text = format!("{bot}'s instructions are changed: commit bots/{bot} to share them.");
    let (id, tells) = (approval.id, tells(daemon, approval, text));
    let answered = host.write(daemon.now_ms(), move |tx| {
        let answered = approvals::answer(tx, id, &Resolution::yes_no(YesNo::Yes), "you")?;
        tells(tx)?;
        Ok::<_, StoreError>(answered)
    });
    let answered = answered.await?;
    let cant = |why: &str| {
        format!(
            "{} is changed, but the factory doesn't load now: {why}",
            ask.file
        )
    };
    load(daemon, host, cant).await?;
    let secrets = redactor_for(daemon, run).await;
    Ok(info(&answered, None, &secrets))
}

/// Close `was` and ask `anew` in its place, with a notice where the run that
/// proposed it wrote.
async fn ask_anew(
    daemon: &Daemon,
    host: &FactoryHost,
    was: &Approval,
    anew: BotChangeAsk,
) -> Result<(), Failure> {
    let (was, notice_id) = (was.clone(), daemon.ids.new_uuid().to_string());
    let asked = host.write(daemon.now_ms(), move |tx| {
        approvals::close(tx, was.id, Closed::Superseded, "forge")?;
        let what = anew.what();
        let new = NewApproval {
            ask: &Ask::BotChange(Box::new(anew)),
            run_id: was.run_id.as_deref(),
            call_key: None,
            requested_by: &was.requested_by,
            channel: was.channel.as_deref(),
        };
        let id = approvals::ask(tx, new)?.id;
        let Some(channel) = &was.channel else {
            return Ok(());
        };
        let text = format!(
            "{what}, as its instructions changed since: it's in Waiting again (approval {id}). \
             {CHANGES_NOTHING_YET}"
        );
        let (run, about) = (was.run_id.as_deref(), Notice::Asks { id, what });
        post_approval_notice(tx, &notice_id, channel, &text, run, "bot", &about)
    });
    asked.await?;
    Ok(())
}

/// A new bot, as clients see it: what it may do is read from the `bot.toml`
/// a yes writes.
pub(super) fn new_bot(bot: &NewBot, secrets: &Redactor) -> forge_proto::NewBot {
    let line = |text: &str| as_shown(text, Lines::One, secrets);
    // One this Forge can't read is never made: it says so as `stale`.
    let may_do = bot.may_do().unwrap_or_else(|why| MayDo {
        may: why.clone(),
        asks: why,
        never: None,
    });
    forge_proto::NewBot {
        id: name_shown(bot.id.as_str(), secrets),
        name: name_shown(&bot.name, secrets),
        job: line(&bot.job),
        may: may_do.may,
        asks: may_do.asks,
        never: may_do.never,
        instructions: as_shown(&bot.instructions, Lines::Many, secrets),
    }
}

/// The ask, as clients see it: whether it can still be made is
/// [`describe`]'s.
pub(super) fn shown(ask: &NewBotAsk, secrets: &Redactor) -> forge_proto::NewBotAsk {
    forge_proto::NewBotAsk {
        by: name_shown(&ask.by, secrets),
        bot: new_bot(&ask.bot, secrets),
        stale: None,
    }
}

/// Say of a new bot that waits why it can't be made any more, if it can't.
pub(super) fn describe(
    daemon: &Daemon,
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &NewBotAsk,
    secrets: &Redactor,
) {
    if let forge_proto::Ask::NewBot(ask) = &mut shown.ask {
        let why = with(daemon, host, &asked.bot).err();
        ask.stale = why.map(|why| as_shown(&why, Lines::One, secrets));
    }
}

/// The change, as clients see it, as [`shown`] says a new bot.
pub(super) fn change_shown(ask: &BotChangeAsk, secrets: &Redactor) -> forge_proto::BotChangeAsk {
    let Was { was, now } = &ask.instructions;
    forge_proto::BotChangeAsk {
        by: name_shown(&ask.by, secrets),
        bot: name_shown(ask.bot.as_str(), secrets),
        file: name_shown(&ask.file, secrets),
        instructions: diff_lines(&Change::between(was, now, secrets)),
        again: ask.again,
        changed: false,
        stale: None,
    }
}

/// Say of new instructions that wait whether what they change is as it was.
pub(super) async fn describe_change(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &BotChangeAsk,
    secrets: &Redactor,
) {
    if let forge_proto::Ask::BotChange(ask) = &mut shown.ask {
        match retold::now(host, asked).await {
            Now::AsAsked | Now::Written => {}
            Now::Changed(_) => ask.changed = true,
            Now::Cant(why) => ask.stale = Some(as_shown(&why, Lines::One, secrets)),
        }
    }
}

/// An ask of both kinds, with `text` in every text it has.
#[cfg(test)]
pub(super) fn hiding(text: &str) -> [Ask; 2] {
    let slug = |name: &str| forge_core::Slug::new(name).expect("a name");
    let new = NewBotAsk {
        by: text.into(),
        bot: hiding_bot(text),
    };
    let change = BotChangeAsk {
        by: text.into(),
        bot: slug("qa"),
        file: text.into(),
        // A diff, whose lines `forge_core::diff` marks.
        instructions: Was {
            was: String::new(),
            now: String::new(),
        },
        again: false,
    };
    [Ask::NewBot(Box::new(new)), Ask::BotChange(Box::new(change))]
}

#[cfg(test)]
pub(super) fn hiding_bot(text: &str) -> NewBot {
    let slug = |name: &str| forge_core::Slug::new(name).expect("a name");
    NewBot {
        id: slug("docs"),
        name: text.into(),
        job: text.into(),
        instructions: text.into(),
        like: slug("qa"),
        bot_toml: String::new(),
    }
}
