//! What work leaves in a card's copy, committed on the card's branch (spec
//! §7.1), as a workflow step's work is (ADR 14): the commit is written
//! before the transaction that ends the run, which keeps it as the run's
//! move, and the branch takes it after. So nothing that's done is lost, and
//! a forged stopped in between has the branch take it when it's back.

use super::said;
use crate::board::in_words;
use crate::daemon::Daemon;
use crate::git::merging::{self, Unsolved, Unsure};
use crate::git::{copying, step};
use crate::host::{FactoryHost, post_news};
use crate::worktrees;
use forge_core::arrival::{Cause, Clash, News};
use forge_core::chat::Place;
use forge_core::diff::FilesChanged;
use forge_core::run::RunStatus;
use forge_core::text::in_a_line;
use forge_store::card_arrivals::{self, Arrival};
use forge_store::card_copies::{self, Copy, Left, Unlanded};
use forge_store::run_moves::{self, Move};
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError, Tx, cards};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::OwnedMutexGuard;

/// What work in a copy came to, to be written in the transaction that ends
/// it. Nothing else is done with the factory's copies meanwhile.
#[derive(Debug)]
pub struct Ended {
    copy: Copy,
    left: Left,
    changed: Option<FilesChanged>,
    /// The id of the notice that says on the card why the work isn't
    /// committed, if it isn't.
    notice: Option<String>,
    telling: Telling,
    /// `None` if whoever has it ended sees to that.
    _one_at_a_time: Option<OwnedMutexGuard<()>>,
}

/// What a card is told with why its work isn't committed.
#[derive(Debug, Default)]
struct Telling {
    /// The run whose work it is.
    run: Option<String>,
    /// The reason the card says already, which isn't said again.
    said: Option<String>,
}

impl Telling {
    fn tell(&self, tx: &mut Tx<'_>, id: &str, card: i64, why: &str) -> Result<(), StoreError> {
        if self.said.as_deref() == Some(why) {
            return Ok(());
        }
        let place = Place::Card(card).to_string();
        let news = News::NotCommitted { why: why.into() };
        post_news(tx, id, &place, &in_words(&news), news, self.run.as_deref())
    }
}

impl Ended {
    /// Write it down: the commit as the run's move, before the branch has it
    /// (ADR 13), and how the copy is.
    pub fn record(&self, tx: &mut Tx<'_>) -> Result<(), StoreError> {
        if let (Some(run), Left::Written(work)) = (&self.telling.run, &self.left) {
            let moved = Move {
                name: full(&self.copy.branch),
                sha: work.sha.clone(),
            };
            run_moves::put(tx, run, &[moved])?;
        }
        if let (Some(id), Left::Uncommitted(why)) = (&self.notice, &self.left) {
            self.telling.tell(tx, id, self.copy.card, why)?;
        }
        card_copies::worked(tx, self.copy.card, &self.left, self.changed).map(drop)
    }

    /// Have the branch take what was written, once that's kept.
    pub async fn land(self, daemon: &Daemon, host: &FactoryHost) {
        let card = self.copy.card;
        let landed = async {
            let read = host.store.read(move |c| card_copies::of_card(c, card));
            let Some(copy) = read.await.map_err(said)? else {
                return Ok(());
            };
            land_telling(daemon, host, copy, self.telling)
                .await
                .map(drop)
        };
        if let Err(e) = landed.await {
            tracing::error!(card, error = %e, "a card's commit isn't on its branch yet");
        }
    }
}

/// `run` is about to be kept as completed: what it leaves in its card's
/// copy, if it works in one. What another run there still works on is left
/// to that one, but for a card's own run: once that's over you're asked
/// whether the card is done, and are to be shown everything there is.
pub async fn completing(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
) -> Result<Option<Ended>, StoreError> {
    if run.workflow_run.is_some() {
        return Ok(None);
    }
    let Some((copy, one_at_a_time)) = of_run(host, run).await? else {
        return Ok(None);
    };
    if run.card.is_none() && shared(host, &copy, run).await? {
        return Ok(None);
    }
    let ended = ended(daemon, host, copy, Some(run), Some(one_at_a_time)).await?;
    Ok(Some(ended))
}

/// `run` has ended: commit what it left in its card's copy if it didn't
/// complete, and nothing works there now.
pub async fn run_ended(daemon: &Daemon, host: &FactoryHost, run: &Run) -> Result<(), StoreError> {
    if run.workflow_run.is_some() || run.status == RunStatus::Completed {
        return Ok(());
    }
    let Some((copy, one_at_a_time)) = of_run(host, run).await? else {
        return Ok(());
    };
    if shared(host, &copy, run).await? {
        return Ok(());
    }
    let ended = ended(daemon, host, copy, Some(run), Some(one_at_a_time)).await?;
    keep(daemon, host, ended).await
}

/// Commit whatever is in `copy`, in which nothing works, as the last run on
/// its card left it. The caller holds [`FactoryHost::copies`].
pub(super) async fn settle(
    daemon: &Daemon,
    host: &FactoryHost,
    copy: Copy,
) -> Result<(), StoreError> {
    let card = copy.card;
    let last = host.store.read(move |c| runs::of_card(c, card)).await?;
    let said = copy.problem.clone();
    let mut ended = ended(daemon, host, copy, last.last(), None).await?;
    // The run's end said it, and this is tried again and again.
    ended.telling.said = ended.telling.said.or(said);
    keep(daemon, host, ended).await
}

/// You answer whether `card` is done: commit what's in its copy, if nothing
/// works in that, so that your answer is to all there is. A merge there is
/// Forge's to go on with. Keep the returned guard through acceptance so
/// nothing else changes copies between settlement and taking the answer.
pub async fn answering(
    daemon: &Daemon,
    host: &FactoryHost,
    card: i64,
) -> Result<OwnedMutexGuard<()>, StoreError> {
    let one_at_a_time = Arc::clone(&host.copies).lock_owned().await;
    let read = move |c: &Connection| {
        let taken = card_arrivals::of_card(c, card)?.is_some_and(|yes| yes.has_the_copy());
        let copy = card_copies::of_card(c, card)?.filter(|copy| copy.there && !taken);
        let idle = |copy: &Copy| works_in(c, copy).map(|busy| !busy);
        Ok(match copy {
            Some(copy) if idle(&copy)? => Some(copy),
            _ => None,
        })
    };
    let Some(copy) = host.store.read(read).await? else {
        return Ok(one_at_a_time);
    };
    let top = Path::new(&copy.path);
    if !top.is_dir() {
        return Ok(one_at_a_time);
    }
    let env = worktrees::wall(daemon, top).await;
    if merging::under_way(top, &env).await.is_some() {
        return Ok(one_at_a_time);
    }
    settle(daemon, host, copy).await?;
    Ok(one_at_a_time)
}

/// Record `ended`, which no run's end does, and have the branch take it.
async fn keep(daemon: &Daemon, host: &FactoryHost, ended: Ended) -> Result<(), StoreError> {
    let recorded = host.write(daemon.now_ms(), move |tx| {
        ended.record(tx)?;
        Ok(ended)
    });
    recorded.await?.land(daemon, host).await;
    Ok(())
}

/// The copy `run` works in, if it's a card's and there, kept from anything
/// else that's done with copies.
async fn of_run(
    host: &FactoryHost,
    run: &Run,
) -> Result<Option<(Copy, OwnedMutexGuard<()>)>, StoreError> {
    let Some(path) = run.workspace_path.clone() else {
        return Ok(None);
    };
    let read = {
        let path = path.clone();
        move |c: &Connection| card_copies::at(c, &path)
    };
    // Most runs work in none, and wait for no other's.
    if host.store.read(read).await?.is_none() {
        return Ok(None);
    }
    let one_at_a_time = Arc::clone(&host.copies).lock_owned().await;
    let copy = host.store.read(move |c| card_copies::at(c, &path)).await?;
    Ok(copy.filter(|copy| copy.there).map(|c| (c, one_at_a_time)))
}

/// Whether anything works in `copy`, or is to.
pub(super) async fn busy(host: &FactoryHost, copy: &Copy) -> Result<bool, StoreError> {
    let copy = copy.clone();
    host.store.read(move |c| works_in(c, &copy)).await
}

/// Whether anything but `run` is in `copy` now, so that what's there is left
/// to that. A run that waits for its turn isn't: what `run` leaves there is
/// `run`'s work, not that one's.
async fn shared(host: &FactoryHost, copy: &Copy, run: &Run) -> Result<bool, StoreError> {
    let (copy, id) = (copy.clone(), run.id.clone());
    let read = move |c: &Connection| {
        let there = runs::unfinished(c)?;
        let mut others = there.iter().filter(|run| run.id != id);
        Ok(
            others.any(|run| run.workspace_path.as_ref() == Some(&copy.path))
                || workflow_goes_on(c, &copy)?,
        )
    };
    host.store.read(read).await
}

/// The runs that work in `copy`: one on the card that hasn't started counts,
/// as it'll work there.
pub fn working_in(conn: &Connection, copy: &Copy) -> Result<Vec<Run>, StoreError> {
    let mut there = runs::unfinished(conn)?;
    there.retain(|run| {
        run.workspace_path.as_ref() == Some(&copy.path) || run.card == Some(copy.card)
    });
    Ok(there)
}

/// [`busy`], in a transaction.
pub(super) fn works_in(conn: &Connection, copy: &Copy) -> Result<bool, StoreError> {
    Ok(!working_in(conn, copy)?.is_empty() || workflow_goes_on(conn, copy)?)
}

fn workflow_goes_on(conn: &Connection, copy: &Copy) -> Result<bool, StoreError> {
    let workflows = forge_store::workflow_runs::of_card(conn, copy.card)?;
    Ok(workflows.last().is_some_and(|run| !run.status.is_over()))
}

/// Commit what's in `copy`, by `run`, and count what its branch changed.
async fn ended(
    daemon: &Daemon,
    host: &FactoryHost,
    copy: Copy,
    run: Option<&Run>,
    one_at_a_time: Option<OwnedMutexGuard<()>>,
) -> Result<Ended, StoreError> {
    // One a stopped forged wrote goes first: this one follows it.
    let had_one = copy.unlanded.is_some();
    let (left, copy) = match land(daemon, host, copy.clone()).await {
        Ok(landed) => (commit(daemon, host, &landed, run).await?, landed),
        Err(why) => (Left::Uncommitted(why), copy),
    };
    let tip = match &left {
        Left::Nothing { tip } => Some(tip.as_str()),
        Left::Written(work) => Some(work.sha.as_str()),
        Left::Uncommitted(_) => None,
    };
    let changed = match tip {
        Some(tip) => count(daemon, &copy, tip).await,
        None => None,
    };
    let notice = match &left {
        Left::Uncommitted(_) => Some(daemon.ids.new_uuid().to_string()),
        Left::Nothing { .. } | Left::Written(_) => None,
    };
    let telling = Telling {
        run: run.map(|run| run.id.clone()),
        // Said just now, if the branch didn't take that one.
        said: copy.problem.clone().filter(|_| had_one),
    };
    Ok(Ended {
        notice,
        copy,
        telling,
        left,
        changed,
        _one_at_a_time: one_at_a_time,
    })
}

/// Write the commit of what's in `copy` and not on its branch, if it's on
/// that and can be committed.
async fn commit(
    daemon: &Daemon,
    host: &FactoryHost,
    copy: &Copy,
    run: Option<&Run>,
) -> Result<Left, StoreError> {
    let (top, branch) = (Path::new(&copy.path), &copy.branch);
    let env = worktrees::wall(daemon, top).await;
    if step::on(top, &env, branch).await.is_err() {
        let why = format!("its copy isn't on {branch} any more");
        return Ok(Left::Uncommitted(why));
    }
    let card = copy.card;
    let yes = host.store.read(move |c| card_arrivals::of_card(c, card));
    let merging = match solved(top, &env, &copy.onto, yes.await?.as_ref()).await {
        Ok(merging) => merging,
        Err(why) => return Ok(Left::Uncommitted(why)),
    };
    let title = host.store.read(move |c| cards::get(c, card)).await?;
    let title = title.map_or_else(String::new, |card| card.title);
    let message = message(card, &title, run);
    let said = step::Said {
        bot: run.map_or("forge", |run| run.bot.as_str()),
        message: &message,
    };
    let commit = step::commit(top, &env, branch, said, merging.as_deref());
    Ok(match commit.await {
        Ok(Some(work)) => Left::Written(Unlanded {
            sha: work.sha,
            parent: work.parent,
        }),
        Ok(None) => match step::tip(top, &env).await {
            Ok(tip) => Left::Nothing { tip },
            Err(why) => Left::Uncommitted(why),
        },
        Err(why) => Left::Uncommitted(why),
    })
}

/// The commit that what's in the worktree `top` merges, if Forge began that
/// for its bot to solve ([`super::arriving`]) and it's solved; or why it
/// can't be committed. Whatever else is being merged there isn't Forge's to
/// finish. `onto` is the branch the card goes back to.
async fn solved(
    top: &Path,
    env: &[(String, String)],
    onto: &str,
    yes: Option<&Arrival>,
) -> Result<Option<String>, String> {
    let Some(with) = merging::under_way(top, env).await else {
        return if copying::is_merging(top, env).await? {
            Err("a merge in its copy isn't finished".into())
        } else {
            Ok(None)
        };
    };
    let tip = step::tip(top, env).await?;
    if copying::is_in(top, env, &with, &tip).await {
        // Its commit is on the branch, by a forged that stopped then.
        return merging::quit(top, env).await.map(|()| None);
    }
    if yes.and_then(began) != Some(with.as_str()) {
        return Err("a merge in its copy isn't finished".into());
    }
    let unsolved = merging::unsolved(top, env).await?;
    if unsolved.is_empty() {
        return Ok(Some(with));
    }
    Err(not_solved(&unsolved, onto))
}

/// Why a merge of the branch `onto` with these files isn't committed: `both
/// sides are still marked in a.rs, b.rs`, and of each other file what's true
/// of it.
fn not_solved(unsolved: &[Unsolved], onto: &str) -> String {
    let mut marked = Vec::new();
    let mut others = Vec::new();
    let unknown = |path, why| format!("{path} {why}, so Forge can't tell whether it's solved");
    for Unsolved { path, why } in unsolved {
        let path = in_a_line(path);
        others.push(match why {
            Unsure::Marked => {
                marked.push(path);
                continue;
            }
            Unsure::TooLong => {
                let why = format!("is longer than {} MiB", merging::MOST_READ_MIB);
                unknown(path, why)
            }
            Unsure::Unreadable(why) => unknown(path, format!("can't be read ({why})")),
            Unsure::NoMarkSize => {
                let why = format!("has a {} that isn't a number", merging::MARK_SIZE);
                unknown(path, why)
            }
            Unsure::Undecided(clash) => {
                let what = clashes(&path, *clash, onto);
                format!("{what}, and nobody has decided what becomes of it")
            }
        });
    }
    let marked = (!marked.is_empty())
        .then(|| format!("both sides are still marked in {}", marked.join(", ")));
    let all: Vec<String> = marked.into_iter().chain(others).collect();
    all.join("; ")
}

/// What the branch `onto` and the card did to the file `path`.
fn clashes(path: &str, clash: Clash, onto: &str) -> String {
    match clash {
        Clash::BothChanged => format!("both sides changed {path}, which Git can't merge"),
        Clash::YoursDeleted => format!("{onto} deleted {path}, which the card changed"),
        Clash::CardDeleted => format!("the card deleted {path}, which {onto} changed"),
        Clash::Names => format!("the name of {path} doesn't go with what the other side did"),
    }
}

/// The commit whose merge Forge began in the copy of the card of `yes`.
pub(super) fn began(yes: &Arrival) -> Option<&str> {
    match &yes.missed.as_ref()?.cause {
        Cause::Conflicts { with, .. } => Some(with),
        _ => None,
    }
}

/// What a commit of a card's work says: the card's title, and which run and
/// bot did it, for people (never trusted: ADR 13).
pub(super) fn message(card: i64, title: &str, run: Option<&Run>) -> String {
    let title = in_a_line(title.trim());
    let title = if title.is_empty() {
        format!("Card #{card}")
    } else {
        title
    };
    let by = run.map_or_else(String::new, |run| {
        format!("\nForge-Run: {}\nForge-Bot: {}", run.number, run.bot)
    });
    format!("{title}\n\nForge-Card: #{card}{by}")
}

/// How much the branch of `copy`, at the commit `tip`, changed.
async fn count(daemon: &Daemon, copy: &Copy, tip: &str) -> Option<FilesChanged> {
    let top = Path::new(&copy.path);
    let env = worktrees::wall(daemon, top).await;
    let counted = copying::changed(top, &env, (&copy.onto, &copy.base), tip).await;
    let counted = counted.inspect_err(|e| {
        tracing::warn!(card = copy.card, error = %e, "what a card changed can't be counted");
    });
    counted.ok()
}

/// A workflow run on a card committed a step's work in the card's copy at
/// `path`: how the copy is now.
pub async fn step_landed(
    daemon: &Daemon,
    host: &FactoryHost,
    path: &str,
    tip: &str,
) -> Result<(), StoreError> {
    let path = path.to_string();
    let copy = host.store.read(move |c| card_copies::at(c, &path)).await?;
    // Looked at again and again while the run goes on.
    let Some(copy) = copy.filter(|copy| copy.tip != tip) else {
        return Ok(());
    };
    let changed = count(daemon, &copy, tip).await;
    let left = Left::Nothing { tip: tip.into() };
    host.write(daemon.now_ms(), move |tx| {
        card_copies::worked(tx, copy.card, &left, changed).map(drop)
    })
    .await
}

/// Have the branch of `copy` take the commit written for it, if there's one:
/// the copy after that. If the branch has moved since, what's in the commit
/// is still in the copy's files, and the card says that it's uncommitted. If
/// somebody removed those, the commit stays unlanded, as nothing else has it.
pub(super) async fn land(daemon: &Daemon, host: &FactoryHost, copy: Copy) -> Result<Copy, String> {
    let telling = Telling {
        run: None,
        // One that stays unlanded is tried again and again.
        said: copy.problem.clone(),
    };
    land_telling(daemon, host, copy, telling).await
}

async fn land_telling(
    daemon: &Daemon,
    host: &FactoryHost,
    copy: Copy,
    telling: Telling,
) -> Result<Copy, String> {
    let Some(unlanded) = copy.unlanded.clone() else {
        return Ok(copy);
    };
    // From the repository if somebody removed the copy.
    let copied = Path::new(&copy.path);
    let is_gone = !copied.is_dir();
    let top = if is_gone {
        Path::new(&copy.repository)
    } else {
        copied
    };
    let env = worktrees::wall(daemon, top).await;
    let work = step::Work {
        sha: unlanded.sha.clone(),
        parent: unlanded.parent,
        branch: full(&copy.branch),
    };
    let mut landed = step::land(top, &env, &work).await;
    // You may have merged it into the branch yourself, as the card says to.
    if is_gone && landed.is_err() && copying::is_in(top, &env, &work.sha, &work.branch).await {
        landed = Ok(());
    }
    // In the repository a merge is yours.
    if !is_gone
        && landed.is_ok()
        && let Some(with) = merging::under_way(top, &env).await
        && copying::is_in(top, &env, &with, &unlanded.sha).await
        && let Err(e) = merging::quit(top, &env).await
    {
        // The next commit there finds it done.
        tracing::warn!(card = copy.card, error = %e, "a solved merge isn't forgotten yet");
    }
    let (card, id) = (copy.card, daemon.ids.new_uuid().to_string());
    let branch = copy.branch.clone();
    let kept = host.write(daemon.now_ms(), move |tx| {
        if let Err(why) = landed {
            let why = format!("the branch didn't take it: {why}");
            if is_gone {
                let sha = &unlanded.sha;
                let why = format!(
                    "{why}; its copy's folder is gone, so merge the commit {sha} into `{branch}`"
                );
                telling.tell(tx, &id, card, &why)?;
                return card_copies::not_landed(tx, card, &why).map(Some);
            }
            telling.tell(tx, &id, card, &why)?;
            return card_copies::worked(tx, card, &Left::Uncommitted(why), None).map(Some);
        }
        card_copies::landed(tx, card, &unlanded.sha)?;
        card_copies::of_card(tx.conn(), card)
    });
    kept.await.map_err(said).map(|kept| kept.unwrap_or(copy))
}

fn full(branch: &str) -> String {
    format!("refs/heads/{branch}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_merge_that_isnt_solved_says_what_is_true_of_each_file() {
        let of = |path: &str, why| Unsolved {
            path: path.into(),
            why,
        };
        let denied = Unsure::Unreadable(std::io::ErrorKind::PermissionDenied);
        let unsolved = [
            of("a.rs", Unsure::Marked),
            of("big.sql", Unsure::TooLong),
            of("c.rs", Unsure::Marked),
            of("d.rs", denied),
            of("e.png", Unsure::Undecided(Clash::BothChanged)),
            of("f.rs", Unsure::Undecided(Clash::YoursDeleted)),
            of("g.rs", Unsure::Undecided(Clash::CardDeleted)),
            of("h.rs", Unsure::Undecided(Clash::Names)),
            of("i.rs", Unsure::NoMarkSize),
        ];
        assert_eq!(
            not_solved(&unsolved, "main"),
            "both sides are still marked in a.rs, c.rs; \
             big.sql is longer than 16 MiB, so Forge can't tell whether it's solved; \
             d.rs can't be read (permission denied), so Forge can't tell whether it's solved; \
             both sides changed e.png, which Git can't merge, \
             and nobody has decided what becomes of it; \
             main deleted f.rs, which the card changed, \
             and nobody has decided what becomes of it; \
             the card deleted g.rs, which main changed, \
             and nobody has decided what becomes of it; \
             the name of h.rs doesn't go with what the other side did, \
             and nobody has decided what becomes of it; \
             i.rs has a conflict-marker-size that isn't a number, \
             so Forge can't tell whether it's solved"
        );
    }

    /// A title is one line of the commit, whatever a bot put in it: no
    /// trailer of its own.
    #[test]
    fn a_commit_says_the_card_and_who_did_it() {
        assert_eq!(message(80, "Export", None), "Export\n\nForge-Card: #80");
        let forged = message(80, " Export\n\nForge-Run: 9 ", None);
        let (title, rest) = forged.split_once("\n\n").expect("a title");
        assert!(title.starts_with("Export"), "{title}");
        assert_eq!(rest, "Forge-Card: #80");
        assert_eq!(message(80, " ", None), "Card #80\n\nForge-Card: #80");
    }
}
