//! A card's own copy of the repository (spec §7.1): a worktree in Forge's
//! data folder, on a branch of the card's, that all work on the card happens
//! in, so your checkout stays as you left it. This finds the one a card has
//! and makes the one it hasn't; [`left`] commits what work leaves in it,
//! [`outlook`] says how a yes would bring that into your branch,
//! [`arriving`] does on your yes, [`gone`] removes the copy, and [`turns`]
//! has one run at a time write in it.
//!
//! Each step is written in the store before or after it's done on disk
//! ([`forge_store::card_copies`]), so a forged stopped in between goes on
//! from there. One thing at a time is done with a factory's copies
//! ([`FactoryHost::copies`]).

pub mod arriving;
pub mod bring;
pub mod gone;
pub mod left;
pub mod outlook;
pub mod turns;

use crate::daemon::Daemon;
use crate::git::{self, copying, worktree::Checkout};
use crate::host::{FactoryHost, post_notice};
use crate::local::Folder;
use crate::{context, runs, worktrees};
use forge_core::chat::Place;
use forge_core::conversation::ChatMessage;
use forge_core::run::WorkspaceKind;
use forge_store::card_copies::{self, Copy, LeftOut, Making};
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, card_arrivals, cards, run_messages};
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// The most names of your changed files that are kept: enough to say which.
const NAMES_KEPT: usize = 20;

/// Where a card's work is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Works {
    InCopy(Box<Copy>),
    /// In your checkout, and why.
    InCheckout(String),
}

/// `run` with the folder it works in: its card's copy, made now if it isn't
/// there, for a run on a card that has one or gets one; else as it is. While
/// a merge is checked in the copy it waits, until `stop`, which leaves the
/// run as it is. `None` if another run took its turn there since `run`
/// waited for its own ([`turns::wait`]). The error says why it can't start.
pub async fn placed(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    stop: &CancellationToken,
) -> Result<Option<Run>, String> {
    let as_it_is = || Ok(Some(run.clone()));
    // Its workflow run found where its steps work.
    if run.workflow_run.is_some() {
        return as_it_is();
    }
    let Some(card) = card_of(host, run).await.map_err(said)? else {
        return as_it_is();
    };
    let place = host.workplaces().find(&run.project)?;
    let Some(folder) = place.folder else {
        return as_it_is();
    };
    loop {
        if !is_free(host, card, stop).await? {
            return as_it_is();
        }
        let works = of_card(daemon, host, card, &folder).await?;
        let copy = match works {
            Works::InCopy(copy) => copy,
            // A routine claiming its own card must never fall back to editing
            // a shared checkout if the folder changed after the scheduling
            // look.
            Works::InCheckout(why)
                if run.mode == forge_core::run::RunMode::Automated && run.card.is_some() =>
            {
                return Err(format!("card #{card} needs its own copy: {why}"));
            }
            Works::InCheckout(why) => {
                if run.card == Some(card) {
                    let begins = move |tx: &mut Tx<'_>| card_copies::in_checkout(tx, card, &why);
                    let written = host.write(daemon.now_ms(), begins).await;
                    written.map_err(said)?;
                }
                return as_it_is();
            }
        };
        let root = Path::new(&copy.path);
        let secrets = crate::redaction::for_factory_in(daemon, host, Some(root)).await;
        let placing = run.clone();
        let written = host.write(daemon.now_ms(), move |tx| {
            if is_taken(tx.conn(), card)? {
                return Ok(Placed::Taken);
            }
            if turns::held_by(tx.conn(), &copy, &placing)?.is_some() {
                return Ok(Placed::NotItsTurn);
            }
            catch_up(tx, &placing, &copy, &secrets)?;
            let placed = forge_store::runs::works_in_copy(tx, &placing.id, &copy.path)?;
            Ok(Placed::InCopy(Box::new(placed)))
        });
        match written.await.map_err(said)? {
            Placed::InCopy(placed) => return Ok(Some(*placed)),
            Placed::NotItsTurn => return Ok(None),
            Placed::Taken => {}
        }
    }
}

/// Tell `run`, about to be placed in `copy` for the first time, what its
/// conversation can't have if it has one already: it was made when the run
/// was queued, for your checkout and before what bots said since.
fn catch_up(
    tx: &mut Tx<'_>,
    run: &Run,
    copy: &Copy,
    secrets: &forge_core::redact::Redactor,
) -> Result<(), StoreError> {
    let queued = run.workspace == WorkspaceKind::Checkout;
    if !queued || run_messages::list(tx.conn(), &run.id)?.is_empty() {
        return Ok(());
    }
    let told = ChatMessage::user(context::in_a_copy(&copy.branch));
    runs::tell(tx, &run.id, &told)?;
    let since = context::said::by_bots_since(tx.conn(), copy.card, run, secrets)?;
    if !since.text.is_empty() {
        runs::tell(tx, &run.id, &ChatMessage::user(since.text))?;
        runs::trust::taint(tx, &run.id, &since.sources)?;
    }
    Ok(())
}

/// What came of placing a run.
enum Placed {
    InCopy(Box<Run>),
    /// A merge came into the copy's files meanwhile.
    Taken,
    /// Another run has its turn in the copy.
    NotItsTurn,
}

/// Wait until nothing of Forge's is in the copy of `card`; false if `stop`
/// came first.
async fn is_free(host: &FactoryHost, card: i64, stop: &CancellationToken) -> Result<bool, String> {
    let mut written = host.seq.subscribe();
    loop {
        written.borrow_and_update();
        let taken = host.store.read(move |c| is_taken(c, card)).await;
        if !taken.map_err(said)? {
            return Ok(true);
        }
        tokio::select! {
            () = stop.cancelled() => return Ok(false),
            more = written.changed() => more.map_err(|e| e.to_string())?,
        }
    }
}

/// Whether the files of the copy of `card` aren't its work now, as that
/// comes in.
fn is_taken(conn: &Connection, card: i64) -> Result<bool, StoreError> {
    let yes = card_arrivals::of_card(conn, card)?;
    Ok(yes.is_some_and(|yes| yes.has_the_copy()))
}

/// The card whose copy `run` works in, if it may: the card it is a run of,
/// or one that has a copy and that `run` was asked on, or whose run asked it.
async fn card_of(host: &FactoryHost, run: &Run) -> Result<Option<i64>, StoreError> {
    match run.workspace {
        WorkspaceKind::Checkout => {}
        WorkspaceKind::Branch => {
            let path = run.workspace_path.clone().unwrap_or_default();
            let copy = host.store.read(move |c| card_copies::at(c, &path)).await?;
            return Ok(copy.map(|copy| copy.card));
        }
        WorkspaceKind::Snapshot | WorkspaceKind::None => return Ok(None),
    }
    if run.card.is_some() {
        return Ok(run.card);
    }
    let Some(Place::Card(number)) = Place::read(&run.channel) else {
        return Ok(None);
    };
    let has_one = move |c: &forge_store::Connection| {
        let Some(copy) = card_copies::of_card(c, number)? else {
            return Ok(false);
        };
        let done = cards::get(c, number)?.is_some_and(|card| card.is_done());
        // A card that's done has its work in your checkout by now.
        Ok(copy.there || !done)
    };
    Ok(host.store.read(has_one).await?.then_some(number))
}

/// Where the work of `card` is done, whose project works in `folder`: in the
/// copy it has, or one made now, or in your checkout if there can be none.
/// The error says why it can't be done now.
pub async fn of_card(
    daemon: &Daemon,
    host: &FactoryHost,
    card: i64,
    folder: &Folder,
) -> Result<Works, String> {
    let _one_at_a_time = host.copies.lock().await;
    let read = move |c: &forge_store::Connection| {
        let began = card_copies::checkout(c, card)?;
        Ok((card_copies::of_card(c, card)?, began))
    };
    let (kept, began) = host.store.read(read).await.map_err(said)?;
    if let Some(why) = began {
        return Ok(Works::InCheckout(why));
    }
    let maker = Maker {
        env: worktrees::git_env(daemon, &folder.path).await,
        daemon,
        host,
        card,
        folder,
    };
    match kept {
        Some(copy) => maker.again(copy).await,
        None => maker.first().await,
    }
}

/// The copy of `card` for a workflow run on it, with all that's in it on its
/// branch: a check puts the files back to that. `None` if the card has none
/// and can't have one.
pub async fn for_workflow(
    daemon: &Daemon,
    host: &FactoryHost,
    card: i64,
    folder: &Folder,
) -> Result<Option<Copy>, String> {
    if let Works::InCheckout(_) = of_card(daemon, host, card, folder).await? {
        return Ok(None);
    }
    // One you took a yes back from may still be put back.
    is_free(host, card, &CancellationToken::new()).await?;
    let _one_at_a_time = host.copies.lock().await;
    let read = move |c: &forge_store::Connection| card_copies::of_card(c, card);
    let copy = host.store.read(read).await.map_err(said)?;
    let Some(copy) = copy.filter(|copy| copy.there) else {
        return Err("its card's copy is gone".into());
    };
    left::settle(daemon, host, copy).await.map_err(said)?;
    let copy = host.store.read(read).await.map_err(said)?;
    match copy {
        Some(Copy {
            problem: Some(why),
            branch,
            ..
        }) => Err(format!(
            "what's in its card's copy isn't on `{branch}`: {why}"
        )),
        copy => Ok(copy),
    }
}

/// Why a card would work in your checkout `folder` and not in a copy, if it
/// would. `env` must come from [`worktrees::git_env`].
pub async fn why_not(
    host: &FactoryHost,
    folder: &Folder,
    env: &[(String, String)],
) -> Result<Option<String>, String> {
    let (name, at) = (&folder.name, folder.path.as_path());
    if !host.local.copying(name).copies {
        return Ok(Some(format!("copies are off for {name}")));
    }
    let top = git::top(at, env).await;
    if top.and_then(|top| top.canonicalize().ok()) != at.canonicalize().ok() {
        return Ok(Some("it isn't the top of a Git repository".into()));
    }
    if !git::has_commit(at, env, "HEAD").await {
        return Ok(Some("it has no commit yet".into()));
    }
    Ok(copying::left_short(at, env).await?.map(String::from))
}

/// What finding or making the copy of a card works from.
struct Maker<'a> {
    daemon: &'a Daemon,
    host: &'a FactoryHost,
    card: i64,
    folder: &'a Folder,
    /// Of Forge's git in the folder.
    env: Vec<(String, String)>,
}

impl Maker<'_> {
    /// The copy the card has, or had: made again if it isn't there.
    async fn again(&self, copy: Copy) -> Result<Works, String> {
        let (branch, repository) = (&copy.branch, &copy.repository);
        if Path::new(repository) != self.folder.path {
            return Err(format!(
                "its work is on the branch `{branch}` in {repository}, and its project works in {} \
                 now",
                self.folder.path.display()
            ));
        }
        let copy = left::land(self.daemon, self.host, copy).await?;
        if let (Some(_), Some(why)) = (&copy.unlanded, &copy.problem) {
            return Err(format!("its last work isn't on `{}`: {why}", copy.branch));
        }
        let is_there = |copy: &Copy| {
            let found = Path::new(&copy.path).symlink_metadata();
            found.is_ok_and(|at| at.is_dir())
        };
        if copy.there {
            if is_there(&copy) {
                return Ok(Works::InCopy(Box::new(copy)));
            }
            // Somebody else removed it.
            let card = self.card;
            let gone = self.write(move |tx| card_copies::removing(tx, card));
            gone.await?;
        }
        let (at, branch) = (&self.folder.path, &copy.branch);
        let found = copying::branch(at, &self.env, branch).await?;
        let Some(found) = found else {
            let nothing = copy.tip == copy.base;
            if nothing || copying::has(at, &self.env, &copy.onto, &copy.tip).await {
                return self.first().await;
            }
            return Err(format!(
                "its branch `{branch}` is gone from {repository}; bring it back there with `git \
                 branch {branch} {tip}`",
                repository = copy.repository,
                tip = copy.tip
            ));
        };
        let elsewhere = found.checked_out.filter(|at| at != Path::new(&copy.path));
        if let Some(elsewhere) = elsewhere {
            return Err(format!(
                "its branch `{branch}` is checked out in {}; check another out there",
                elsewhere.display()
            ));
        }
        let checkout = Checkout::Branch(branch);
        self.make(&copy, checkout).await
    }

    /// The first copy the card gets, if it can have one: on a new branch,
    /// from the newest commit of the branch your checkout is on.
    async fn first(&self) -> Result<Works, String> {
        let (at, env) = (self.folder.path.as_path(), &*self.env);
        if let Some(why) = why_not(self.host, self.folder, env).await? {
            return Ok(Works::InCheckout(why));
        }
        let Some(onto) = copying::on_branch(at, env).await else {
            return Err(format!(
                "{} is on no branch, and a card's work begins at the branch you're on: check one \
                 out there, and start it again",
                at.display()
            ));
        };
        let branch = format!("forge/card-{}", self.card);
        if copying::branch(at, env, &branch).await?.is_some() {
            return Err(format!(
                "{} has a branch `{branch}` that Forge didn't make for this card: rename it, as \
                 with `git branch -m {branch} <name>`, or delete it",
                at.display()
            ));
        }
        let base = git::worktree::commit_of(at, env, &format!("refs/heads/{onto}")).await?;
        let path = worktrees::folder(self.daemon, self.host).join(format!("card-{}", self.card));
        let shown = |at: &Path| {
            let text = at.to_str().map(String::from);
            text.ok_or_else(|| format!("{} isn't a name Forge can keep", at.display()))
        };
        let (card, repository, path) = (self.card, shown(at)?, shown(&path)?);
        let making = self.write(move |tx| {
            let new = Making {
                card,
                repository: &repository,
                path: &path,
                branch: &branch,
                base: &base,
                onto: &onto,
            };
            card_copies::making(tx, new)
        });
        let copy = making.await?;
        let checkout = Checkout::NewBranch {
            name: &copy.branch,
            from: &copy.base,
        };
        self.make(&copy, checkout).await
    }

    /// Make `copy`, which is written down and not there, with `checkout`.
    async fn make(&self, copy: &Copy, checkout: Checkout<'_>) -> Result<Works, String> {
        let (daemon, host, repository) = (self.daemon, self.host, self.folder.path.as_path());
        let at = Path::new(&copy.path);
        // What a stopped forged left of one, half made or half removed.
        if !worktrees::clear(daemon, host, at).await {
            return Err(format!(
                "what's left of its last copy at {} can't be removed yet; start it again in a while",
                at.display()
            ));
        }
        let tip = match worktrees::copy(daemon, repository, at, checkout).await {
            Ok(tip) => tip,
            Err(e) => {
                worktrees::remove(daemon, host, at).await;
                return Err(format!("its copy of the repository wasn't made: {e}"));
            }
        };
        let names = host.local.copying(&self.folder.name).bring;
        let without = bring::along(repository, at, &self.env, &names).await;
        // What came along was there before any bot's command.
        worktrees::made(daemon, at).await;
        let left_out = match copying::uncommitted(repository, &self.env).await {
            Ok(names) => LeftOut {
                files: u32::try_from(names.len()).unwrap_or(u32::MAX),
                names: names.into_iter().take(NAMES_KEPT).collect(),
            },
            Err(e) => {
                tracing::warn!(card = self.card, error = %e, "what isn't in a copy can't be listed");
                LeftOut::default()
            }
        };
        let told = not_in_it(&left_out, &without);
        let (card, id) = (self.card, daemon.ids.new_uuid().to_string());
        let made = self.write(move |tx| {
            if let Some(text) = told {
                post_notice(tx, &id, &Place::Card(card).to_string(), &text, None)?;
            }
            card_copies::made(tx, card, &tip, &left_out)
        });
        made.await.map(|copy| Works::InCopy(Box::new(copy)))
    }

    async fn write<R: Send + 'static>(
        &self,
        change: impl FnOnce(&mut forge_store::Tx<'_>) -> Result<R, StoreError> + Send + 'static,
    ) -> Result<R, String> {
        let written = self.host.write(self.daemon.now_ms(), change).await;
        written.map_err(said)
    }
}

/// What a copy hasn't that you may think it has, said once on its card:
/// how many files you changed, and what couldn't be brought along.
fn not_in_it(left_out: &LeftOut, without: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    match left_out.files {
        0 => {}
        1 => parts.push("1 file you changed and didn't commit isn't in it".into()),
        n => parts.push(format!(
            "{n} files you changed and didn't commit aren't in it"
        )),
    }
    parts.extend(without.iter().cloned());
    (!parts.is_empty()).then(|| {
        let parts = parts.join("; ");
        format!("this card's work is done in a copy of the repository of its own: {parts}.")
    })
}

/// A store's error where the reason is a sentence.
#[expect(clippy::needless_pass_by_value, reason = "for map_err")]
fn said(e: StoreError) -> String {
    e.to_string()
}
