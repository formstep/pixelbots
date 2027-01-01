//! One card's work on its way in (spec §10.1): merged with the branch it
//! goes back to, checked, and that branch moved to the merge, by Forge's
//! git and by nobody else's hand. Until the branch moves nothing of yours
//! has changed; what goes wrong before that is a [`Cause`].
//!
//! Each step is written before it's done, and only if your yes still
//! stands and the card's branch is where it was then ([`Coming::at`]).

use super::checking::{self, Broken};
use crate::board::{self, Starter};
use crate::copies::{self, Works, left, outlook};
use crate::daemon::Daemon;
use crate::git::merging::{self, Merged, Move, NotIn, Unsolved, Unsure};
use crate::git::{copying, step};
use crate::host::FactoryHost;
use crate::local::Folder;
use crate::{redaction, worktrees};
use forge_core::arrival::{Arrived, Cause, Trouble, Unmarked, YourFiles};
use forge_store::card_arrivals::{self, Arrival, Step};
use forge_store::card_copies::{self, Copy};
use forge_store::{Connection, StoreError, cards};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Why a card's work doesn't come in now.
#[derive(Debug)]
enum Halt {
    /// Something works in its copy; it begins again after that.
    Later,
    /// Your yes was taken back, or forged stops.
    Over,
    /// Its branch isn't at the commit you said yes to.
    OtherWork,
    Because(Cause),
    Store(StoreError),
}

impl From<StoreError> for Halt {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

/// For an error that's Forge's sentence.
fn other(said: impl Into<String>) -> Halt {
    Halt::Because(Cause::Other(Trouble {
        said: said.into(),
        ..Trouble::default()
    }))
}

/// Git wouldn't do `step`, `merge it`, for the reason it's called with.
fn refused(step: &str) -> impl FnOnce(String) -> Halt {
    let said = format!("Git refused to {step}");
    move |printed| {
        Halt::Because(Cause::Other(Trouble {
            said,
            printed: Some(printed),
            ..Trouble::default()
        }))
    }
}

/// One card's work, in its turn.
struct Coming<'a> {
    daemon: &'a Daemon,
    host: &'a FactoryHost,
    arrival: Arrival,
    turn: i64,
    /// The folder it comes into.
    folder: Folder,
    /// The branch it comes into, by its short name.
    onto: String,
    /// Of Forge's git in the folder.
    env: Vec<(String, String)>,
    stop: &'a CancellationToken,
}

/// Bring the work of `arrival` in as far as it goes, and do with its card
/// what follows. False if it waits as it is.
pub(super) async fn come_in(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    arrival: Arrival,
    stop: &CancellationToken,
) -> Result<bool, StoreError> {
    let card = arrival.card;
    let read = move |c: &Connection| {
        let copy = card_copies::of_card(c, card)?;
        Ok((card_arrivals::coming_of(c, card)?, copy))
    };
    // Read again: it was listed before the last job there ended.
    let (Some(arrival), Some(copy)) = host.store.read(read).await? else {
        return Ok(true);
    };
    let Some(turn) = arrival.turn else {
        return Ok(true);
    };
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = match Starter::new(daemon, host, secrets) {
        Ok(starter) => starter,
        Err(why) => {
            tracing::warn!(card, %why, "its work waits until the factory can be used");
            return Ok(false);
        }
    };
    let onto = copy.onto;
    let linked = host.local.folders().into_iter();
    let folder = linked
        .into_iter()
        .find(|f| Path::new(&arrival.repository) == f.path);
    let came = match folder {
        None => Err(Halt::Because(Cause::Unlinked)),
        Some(folder) => {
            let coming = Coming {
                env: worktrees::git_env(daemon, &folder.path).await,
                arrival: arrival.clone(),
                onto: onto.clone(),
                daemon,
                host,
                turn,
                folder,
                stop,
            };
            coming.comes().await
        }
    };
    let now = daemon.now_ms();
    let begun = match came {
        Ok(came) => {
            tracing::info!(card, onto, "a card's work is in");
            host.write(now, move |tx| starter.came_in(tx, &arrival, came))
                .await?
        }
        Err(Halt::Because(cause)) => {
            tracing::info!(card, onto, ?cause, "a card's work didn't come in");
            host.write(now, move |tx| {
                starter.didnt_come_in(tx, &arrival, &onto, cause)
            })
            .await?
        }
        Err(Halt::OtherWork) => {
            host.write(now, move |tx| starter.has_other_work(tx, &arrival, &onto))
                .await?
        }
        Err(Halt::Later) => return Ok(false),
        // A forged that stops leaves it to the next.
        Err(Halt::Over) => return Ok(true),
        Err(Halt::Store(e)) => return Err(e),
    };
    board::drive(daemon, host, begun);
    Ok(true)
}

impl Coming<'_> {
    async fn comes(&self) -> Result<Arrived, Halt> {
        let dir = self.folder.path.as_path();
        match self.arrival.step.clone() {
            Step::Landing {
                from,
                merge,
                checks,
            } if copying::has(dir, &self.env, &self.onto, &merge).await => {
                return self.landed(&from, merge, checks).await;
            }
            Step::Solving { files, with } => {
                self.copy().await?;
                return Err(self.hand_over(files, with).await);
            }
            _ => {}
        }
        checking::put_back(self.daemon, self.host, self.arrival.card).await?;
        let mut again = false;
        loop {
            match self.once(again).await? {
                Some(arrived) => return Ok(arrived),
                None => again = true,
            }
        }
    }

    /// Merge, check and bring in, once; `None` if your branch moved on
    /// meanwhile.
    async fn once(&self, again: bool) -> Result<Option<Arrived>, Halt> {
        self.at(Step::Merging { again }).await?;
        let (dir, tip) = (self.folder.path.as_path(), self.arrival.tip.as_str());
        let copy = self.ready().await?;
        let branch = copying::branch(dir, &self.env, &self.onto).await;
        let branch = branch.map_err(refused("read the branch"))?;
        let branch = branch.ok_or(Halt::Because(Cause::Gone))?;
        if copying::is_in(dir, &self.env, tip, &branch.tip).await {
            return Ok(Some(self.arrived(None, Vec::new()).await));
        }
        let on_it = self.checkout(branch.checked_out)?;
        let from = branch.tip;
        let merged = merging::merged(dir, &self.env, &from, tip).await;
        let tree = match merged.map_err(refused("merge it"))? {
            Merged::Fits { tree } => tree,
            Merged::Conflicts(files) => return Err(self.hand_over(files, from).await),
        };
        let message = self.message().await?;
        let merge = merging::write(dir, &self.env, &tree, (&from, tip), &message).await;
        let merge = merge.map_err(refused("write the merge"))?;
        if let Some(files) = &on_it {
            // Before the checks, which take a while.
            let env = worktrees::git_env(self.daemon, files).await;
            let yours = merging::in_the_way(files, &env, &from, &merge).await;
            let files = yours.map_err(refused("say which files you changed"))?;
            if !files.is_empty() {
                return Err(Halt::Because(Cause::InTheWay { files }));
            }
        }
        let checks = self.host.local.copying(&self.folder.name).checks;
        self.pass(&copy, &merge, &checks).await?;
        // A check may take long enough for work to begin in the copy.
        self.ready().await?;
        let landing = Step::Landing {
            from: from.clone(),
            merge: merge.clone(),
            checks: checks.clone(),
        };
        self.at(landing).await?;
        let brought = self.bring_in(on_it.as_deref(), &from, &merge).await;
        let left = match came_of(brought)? {
            Brought::MovedOn => return Ok(None),
            Brought::Along => None,
            Brought::Behind { on_it, why } => Some((on_it, why)),
        };
        let arrived = self.arrived(Some(merge), checks).await;
        Ok(Some(behind(arrived, left)))
    }

    async fn bring_in(&self, on_it: Option<&Path>, from: &str, to: &str) -> Result<(), NotIn> {
        // A signed Done answer reads this checkout while holding copies,
        // and keeps it through acceptance. Do not move it under that read.
        let _one_at_a_time = self.host.copies.lock().await;
        let dir = self.folder.path.as_path();
        let env = worktrees::git_env(self.daemon, on_it.unwrap_or(dir)).await;
        let branch = &self.onto;
        merging::bring_in(dir, &env, on_it, Move { branch, from, to }).await
    }

    /// The branch has the `merge` already, by a forged that stopped then:
    /// your files may not.
    async fn landed(
        &self,
        from: &str,
        merge: String,
        checks: Vec<String>,
    ) -> Result<Arrived, Halt> {
        let dir = self.folder.path.as_path();
        let branch = copying::branch(dir, &self.env, &self.onto).await;
        let branch = branch.map_err(refused("read the branch"))?;
        let mut left = None;
        // Once you went on from it, your files are as you have them.
        if let Some(branch) = branch.filter(|branch| branch.tip == merge)
            && let Some(on_it) = self.checkout(branch.checked_out)?
            && let Err(e) = self.bring_in(Some(&on_it), from, &merge).await
        {
            let why = match e {
                NotIn::Refused(why) | NotIn::Stays { why, .. } | NotIn::Unread(why) => why,
                NotIn::InTheWay(files) => files.join(", "),
                NotIn::Moved | NotIn::Gone => "the branch moved on".into(),
            };
            left = Some((on_it, why));
        }
        let arrived = self.arrived(Some(merge), checks).await;
        Ok(behind(arrived, left))
    }

    async fn arrived(&self, merge: Option<String>, checks: Vec<String>) -> Arrived {
        Arrived {
            onto: self.onto.clone(),
            merge,
            checks,
            folder: self.arrival.repository.clone(),
            files: outlook::yours(self.daemon, &self.folder.path, &self.onto).await,
        }
    }

    /// The checkout of yours that's on the branch, whose files move along.
    fn checkout(&self, checked_out: Option<PathBuf>) -> Result<Option<PathBuf>, Halt> {
        let Some(at) = checked_out.filter(|at| at.is_dir()) else {
            return Ok(None);
        };
        if at.starts_with(&self.daemon.cfg.data_dir) {
            return Err(other(format!(
                "`{}` is checked out in {}, where a bot works; it can't move under it",
                self.onto,
                at.display()
            )));
        }
        Ok(Some(at))
    }

    /// The merge commit's message: the card's title.
    async fn message(&self) -> Result<String, StoreError> {
        let card = self.arrival.card;
        let there = self.host.store.read(move |c| cards::get(c, card)).await?;
        let title = there.map_or_else(String::new, |card| card.title);
        Ok(left::message(card, &title, None))
    }

    /// Have the `merge` pass each of `checks`, in the card's copy, which is
    /// as it was after.
    async fn pass(&self, copy: &Copy, merge: &str, checks: &[String]) -> Result<(), Halt> {
        let mut failed = Ok(());
        for (i, command) in checks.iter().enumerate() {
            let step = Step::Checking {
                merge: merge.into(),
                command: command.clone(),
            };
            failed = self.at(step).await;
            if failed.is_err() {
                break;
            }
            let on = (self.daemon, self.host);
            let pass = format!("{}-{i}", self.turn);
            let place = (copy, self.folder.name.as_str());
            let checked = checking::check(on, place, (merge, command), &pass, self.stop).await;
            failed = match checked {
                _ if self.stop.is_cancelled() => Err(Halt::Over),
                Ok(None) => Ok(()),
                Ok(Some(cause)) => Err(Halt::Because(cause)),
                Err(Broken(trouble)) => {
                    checking::give_up(self.daemon, self.host, copy).await?;
                    Err(Halt::Because(Cause::Other(trouble)))
                }
            };
            if failed.is_err() {
                break;
            }
        }
        checking::put_back(self.daemon, self.host, copy.card).await?;
        failed
    }

    /// Begin the merge the other way in the card's copy, your branch at
    /// `with` into the card's, for its bot to solve.
    async fn hand_over(&self, files: Vec<String>, with: String) -> Halt {
        let solving = Step::Solving {
            files: files.clone(),
            with: with.clone(),
        };
        if let Err(halt) = self.at(solving).await {
            return halt;
        }
        let begun = async {
            let _one_at_a_time = self.host.copies.lock().await;
            let copy = self.recorded().await?;
            let top = Path::new(&copy.path);
            let env = worktrees::wall(self.daemon, top).await;
            if merging::under_way(top, &env).await.as_ref() != Some(&with) {
                step::on(top, &env, &copy.branch).await.map_err(other)?;
                if let Err(why) = merging::begin(top, &env, &with).await {
                    let _ = step::restore(top, &env, &copy.tip).await;
                    return Err(refused("begin the merge in the card's copy")(why));
                }
            }
            match merging::unsolved(top, &env).await {
                Ok(unsolved) => Ok(unsolved.into_iter().filter_map(unmarked).collect()),
                Err(why) => {
                    // Nobody has worked on it: it's begun again next time.
                    let _ = step::restore(top, &env, &copy.tip).await;
                    Err(refused("say what conflicts in the card's copy")(why))
                }
            }
        };
        match begun.await {
            Ok(unmarked) => Halt::Because(Cause::Conflicts {
                files,
                with,
                unmarked,
            }),
            Err(halt) => halt,
        }
    }

    /// The card's copy, made again if it's gone.
    async fn copy(&self) -> Result<(), Halt> {
        let card = self.arrival.card;
        match copies::of_card(self.daemon, self.host, card, &self.folder).await {
            Ok(Works::InCopy(_)) => Ok(()),
            Ok(Works::InCheckout(why)) | Err(why) => Err(other(why)),
        }
    }

    /// The card's copy as it's written down.
    async fn recorded(&self) -> Result<Copy, Halt> {
        let card = self.arrival.card;
        let read = self.host.store.read(move |c| card_copies::of_card(c, card));
        let gone = || other("its copy is gone");
        read.await?.filter(|copy| copy.there).ok_or_else(gone)
    }

    /// The card's copy with nothing in it that isn't on its branch, which
    /// is at the commit you said yes to.
    async fn ready(&self) -> Result<Copy, Halt> {
        self.copy().await?;
        let _one_at_a_time = self.host.copies.lock().await;
        let copy = self.recorded().await?;
        if left::busy(self.host, &copy).await? {
            return Err(Halt::Later);
        }
        let dropped = self.drop_unsolved(&copy).await;
        dropped.map_err(refused(
            "take the merge begun before out of the card's copy",
        ))?;
        left::settle(self.daemon, self.host, copy).await?;
        let copy = self.recorded().await?;
        if let Some(why) = copy.problem {
            return Err(other(why));
        }
        if !is_agreed(&copy, &self.arrival) {
            return Err(Halt::OtherWork);
        }
        Ok(copy)
    }

    /// A merge that Forge began in `copy` and that nobody touched goes: you
    /// said to try again, so it's merged anew. Where Forge can't tell, it
    /// stays, and the card says why.
    async fn drop_unsolved(&self, copy: &Copy) -> Result<(), String> {
        let top = Path::new(&copy.path);
        let missed = self.arrival.missed.as_ref();
        let Some(Cause::Conflicts { files, with, .. }) = missed.map(|missed| &missed.cause) else {
            return Ok(());
        };
        let env = worktrees::wall(self.daemon, top).await;
        if merging::under_way(top, &env).await.as_ref() != Some(with) {
            return Ok(());
        }
        let unsolved = merging::unsolved(top, &env).await?;
        let mut files = files.clone();
        files.sort();
        if files.iter().ne(unsolved.iter().map(|file| &file.path))
            || !merging::untouched(top, &env, &unsolved).await?
        {
            return Ok(());
        }
        step::restore(top, &env, &copy.tip).await
    }

    /// Write that it's at `step`, if your yes still stands and nothing else
    /// was committed for the card; one that takes the copy only while
    /// nothing works in that.
    async fn at(&self, step: Step) -> Result<(), Halt> {
        if self.stop.is_cancelled() {
            return Err(Halt::Over);
        }
        let (arrival, turn) = (self.arrival.clone(), self.turn);
        let write = move |tx: &mut forge_store::Tx<'_>| {
            let copy = card_copies::of_card(tx.conn(), arrival.card)?;
            let Some(copy) = copy else {
                return Ok(Err(Halt::Over));
            };
            let takes_it = matches!(step, Step::Checking { .. } | Step::Solving { .. });
            if takes_it && left::works_in(tx.conn(), &copy)? {
                return Ok(Err(Halt::Later));
            }
            let begins = matches!(step, Step::Merging { .. });
            if !begins && !is_agreed(&copy, &arrival) {
                return Ok(Err(Halt::OtherWork));
            }
            let written = card_arrivals::at_step(tx, arrival.card, turn, &step)?;
            Ok(written.map(drop).ok_or(Halt::Over))
        };
        self.host.write(self.daemon.now_ms(), write).await?
    }
}

/// What came of moving the branch to the merge.
#[derive(Debug)]
enum Brought {
    /// It moved, and your files with it if they're on it.
    Along,
    /// It moved and couldn't be moved back, and why the files of your
    /// checkout `on_it` stayed.
    Behind { on_it: PathBuf, why: String },
    /// It was elsewhere by then, so the work is merged with it anew.
    MovedOn,
}

/// The work is in once the branch has it, whatever became of your files.
fn came_of(brought: Result<(), NotIn>) -> Result<Brought, Halt> {
    match brought {
        Ok(()) => Ok(Brought::Along),
        Err(NotIn::Stays { on_it, why }) => Ok(Brought::Behind { on_it, why }),
        Err(NotIn::Moved) => Ok(Brought::MovedOn),
        Err(NotIn::Gone) => Err(Halt::Because(Cause::Gone)),
        Err(NotIn::InTheWay(files)) => Err(Halt::Because(Cause::InTheWay { files })),
        Err(NotIn::Refused(why)) => Err(refused("move the branch and your files")(why)),
        Err(NotIn::Unread(why)) => Err(Halt::Because(Cause::Other(Trouble {
            said: "Forge couldn't read where the branch is now".into(),
            printed: Some(why),
            // It may have, so nobody says that nothing of yours changed.
            moved: true,
            ..Trouble::default()
        }))),
    }
}

/// `arrived`, with the files of the checkout that's on the branch `left`
/// behind, and why, if they are. That's the one it names then, also where
/// your folder is on another branch.
fn behind(arrived: Arrived, left: Option<(PathBuf, String)>) -> Arrived {
    let Some((on_it, why)) = left else {
        return arrived;
    };
    let folder = match arrived.files {
        YourFiles::Along => arrived.folder,
        _ => on_it.display().to_string(),
    };
    Arrived {
        folder,
        files: YourFiles::Behind(why),
        ..arrived
    }
}

/// `file` as its bot is told of it, if there's nothing marked in it.
fn unmarked(file: Unsolved) -> Option<Unmarked> {
    match file.why {
        Unsure::Undecided(clash) => Some(Unmarked {
            path: file.path,
            clash,
        }),
        Unsure::Marked | Unsure::TooLong | Unsure::Unreadable(_) | Unsure::NoMarkSize => None,
    }
}

/// Whether the branch of `copy` is at the commit you said yes to, with
/// nothing on its way there.
fn is_agreed(copy: &Copy, arrival: &Arrival) -> bool {
    copy.tip == arrival.tip && copy.unlanded.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The branch has the work then, so asking you whether it's done would
    /// ask for what's so already.
    #[test]
    fn a_branch_that_moved_without_your_files_has_the_work() {
        let stays = came_of(Err(NotIn::Stays {
            on_it: "/shop".into(),
            why: "error: no".into(),
        }));
        assert!(matches!(
            stays,
            Ok(Brought::Behind { on_it, why }) if on_it == Path::new("/shop") && why == "error: no"
        ));
        let refused = came_of(Err(NotIn::Refused("error: no".into())));
        assert!(matches!(
            refused,
            Err(Halt::Because(Cause::Other(Trouble { moved: false, .. })))
        ));
    }

    /// It's not in, not merged anew, and nobody says that nothing changed.
    #[test]
    fn a_branch_that_cant_be_read_doesnt_count_as_in() {
        let Err(Halt::Because(Cause::Other(trouble))) =
            came_of(Err(NotIn::Unread("fatal: no".into())))
        else {
            panic!("it didn't come in");
        };
        let expected = Trouble {
            said: "Forge couldn't read where the branch is now".into(),
            mends: None,
            printed: Some("fatal: no".into()),
            moved: true,
        };
        assert_eq!(trouble, expected);
    }

    #[test]
    fn files_left_behind_are_said_of_the_checkout_thats_on_the_branch() {
        let arrived = |files| Arrived {
            onto: "main".into(),
            merge: Some("aaa".into()),
            checks: Vec::new(),
            folder: "/shop".into(),
            files,
        };
        let elsewhere = || YourFiles::OnBranch("fix".into());
        for (files, folder) in [(YourFiles::Along, "/shop"), (elsewhere(), "/other")] {
            let left = behind(arrived(files), Some(("/other".into(), "no".into())));
            let expected = Arrived {
                folder: folder.into(),
                ..arrived(YourFiles::Behind("no".into()))
            };
            assert_eq!(left, expected);
        }
        assert_eq!(behind(arrived(elsewhere()), None), arrived(elsewhere()));
    }
}
