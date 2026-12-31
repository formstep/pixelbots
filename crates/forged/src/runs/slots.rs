//! A run's place among those running at once (spec §14.1): one of forged's,
//! across every factory, and one of its factory's, of which [`at_once`]
//! says how many there are. A run that waits for you holds neither, and one
//! that waits for one of them doesn't hold the other ([`both`]). The
//! lead's answer to you takes neither: it has one place of its own in each
//! factory ([`Line::Lead`]), so other bots' runs never keep it waiting.
//!
//! A change of the factory's number holds for the runs that take a place
//! from then on, and those running keep theirs until they give it back.
//!
//! [`at_once`]: crate::at_once

use super::RunControl;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::tools::board;
use forge_core::run::RunMode;
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// The places a factory's runs take to run at once.
#[derive(Debug)]
pub struct FactorySlots {
    free: Arc<Semaphore>,
    limit: Mutex<Limit>,
    /// The lead's one place, which the limit has no say in.
    lead: Arc<Semaphore>,
}

#[derive(Debug)]
struct Limit {
    /// The runs that may run at once.
    runs: usize,
    /// Places running runs hold that the limit no longer has: each goes,
    /// instead of becoming free, as its run gives it back.
    owed: usize,
}

impl FactorySlots {
    pub fn new(runs: usize) -> Self {
        Self {
            free: Arc::new(Semaphore::new(runs)),
            limit: Mutex::new(Limit { runs, owed: 0 }),
            lead: Arc::new(Semaphore::new(1)),
        }
    }

    /// How many may run at once now.
    pub fn at_once(&self) -> usize {
        self.limit().runs
    }

    /// Let as many run at once from now on as `says` says. It's asked with
    /// the limit held, so of two changes at the same moment the one that
    /// comes last here has read what the other wrote.
    pub fn set_limit(&self, says: impl FnOnce() -> usize) {
        let mut limit = self.limit();
        let runs = says();
        if runs >= limit.runs {
            let more = runs - limit.runs;
            let kept = more.min(limit.owed);
            limit.owed -= kept;
            self.free.add_permits(more - kept);
        } else {
            let fewer = limit.runs - runs;
            limit.owed += fewer - self.free.forget_permits(fewer);
        }
        limit.runs = runs;
    }

    /// Wait for a place.
    async fn take(self: &Arc<Self>) -> Option<FactorySlot> {
        let permit = Arc::clone(&self.free).acquire_owned().await.ok()?;
        Some(self.held(permit))
    }

    /// A place, if one is free now.
    fn take_free(self: &Arc<Self>) -> Option<FactorySlot> {
        let permit = Arc::clone(&self.free).try_acquire_owned().ok()?;
        Some(self.held(permit))
    }

    fn held(self: &Arc<Self>, permit: OwnedSemaphorePermit) -> FactorySlot {
        FactorySlot {
            permit: Some(permit),
            of: Arc::clone(self),
        }
    }

    fn limit(&self) -> MutexGuard<'_, Limit> {
        self.limit.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A factory's place, held by a run.
#[derive(Debug)]
pub struct FactorySlot {
    permit: Option<OwnedSemaphorePermit>,
    of: Arc<FactorySlots>,
}

impl Drop for FactorySlot {
    /// Give the place back, or let it go if the limit no longer has it:
    /// decided and done under the limit's lock, so a limit lowered at the
    /// same moment counts this place as free or as held, never as neither.
    fn drop(&mut self) {
        let mut limit = self.of.limit();
        let Some(permit) = self.permit.take() else {
            return;
        };
        if limit.owed > 0 {
            limit.owed -= 1;
            permit.forget();
        } else {
            drop(permit);
        }
    }
}

/// Where a run waits for its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// For one of forged's and one of the factory's.
    Ordinary,
    /// For the place the lead's answers to you have, one at a time.
    Lead,
}

impl Line {
    /// Where `run` waits: the lead's answer to a message you typed has the
    /// lead's place, and so has a question's run that such an answer waits
    /// for, however many questions are between. A card's run of the lead, a
    /// roll call and what no message of yours started wait with the rest.
    pub async fn of(host: &FactoryHost, run: &Run) -> Result<Self, StoreError> {
        // A factory that can't be loaded has no lead to know, and its runs
        // fail as they start.
        let Ok(loaded) = host.loaded() else {
            return Ok(Self::Ordinary);
        };
        let lead = loaded.factory.team().lead.clone();
        let run = run.clone();
        host.store
            .read(move |c| {
                let first = first_asker(c, run)?;
                let leads = first.bot == lead.as_str();
                Ok(if leads && board::requester(c, &first)?.you_asked() {
                    Self::Lead
                } else {
                    Self::Ordinary
                })
            })
            .await
    }
}

/// The run that waits for what `run` answers, through every question
/// between them; `run` itself, if it answers none.
fn first_asker(conn: &Connection, run: Run) -> Result<Run, StoreError> {
    let mut first = run;
    while first.mode == RunMode::Question
        && let Some(asker) = first.parent_id.as_deref()
    {
        first = runs::get(conn, asker)?
            .ok_or_else(|| StoreError::NotFound(format!("there's no run {asker}")))?;
    }
    Ok(first)
}

/// What a run holds while it runs.
#[derive(Debug)]
pub enum Slots {
    Ordinary {
        _forged: OwnedSemaphorePermit,
        _factory: FactorySlot,
    },
    Lead {
        _place: OwnedSemaphorePermit,
    },
}

/// Wait in `line` for a place, unless the run is stopped first.
pub async fn acquire(
    daemon: &Daemon,
    host: &FactoryHost,
    line: Line,
    control: &RunControl,
) -> Option<Slots> {
    let place = async {
        Some(match line {
            Line::Ordinary => both(&daemon.run_slots, &host.slots).await?,
            Line::Lead => Slots::Lead {
                _place: Arc::clone(&host.slots.lead).acquire_owned().await.ok()?,
            },
        })
    };
    tokio::select! {
        () = control.cancelled() => None,
        slots = place => slots,
    }
}

/// Wait for one of forged's places and one of the factory's. Whichever isn't
/// free is waited for with the other given back: held, a place of forged's
/// would keep another factory's run from starting, and one of the factory's
/// would let a run start after its number was lowered.
async fn both(forged: &Arc<Semaphore>, factory: &Arc<FactorySlots>) -> Option<Slots> {
    let slots = |forged, factory| Slots::Ordinary {
        _forged: forged,
        _factory: factory,
    };
    loop {
        let its = factory.take().await?;
        if let Ok(ours) = Arc::clone(forged).try_acquire_owned() {
            return Some(slots(ours, its));
        }
        drop(its);
        let ours = Arc::clone(forged).acquire_owned().await.ok()?;
        if let Some(its) = factory.take_free() {
            return Some(slots(ours, its));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FACTORY, forged, forged_with_factory, new_run};
    use forge_core::authz::Authorization;
    use forge_store::messages::{self, NewMessage};
    use forge_store::runs::{NewRun, StartedBy};
    use forge_store::{Tx, channels, snapshots};
    use std::path::Path;
    use std::pin::{Pin, pin};
    use std::task::{Context, Poll, Waker};

    /// Whether a place is free now, and it if so.
    fn take_now(slots: &Arc<FactorySlots>) -> Option<FactorySlot> {
        let mut taking = pin!(slots.take());
        match taking
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(slot) => slot,
            Poll::Pending => None,
        }
    }

    /// How many more runs could take a place now.
    fn free(slots: &Arc<FactorySlots>) -> usize {
        let mut taken = Vec::new();
        while let Some(slot) = take_now(slots) {
            taken.push(slot);
        }
        taken.len()
    }

    #[test]
    fn as_many_runs_as_the_limit_says_run_at_once() {
        let slots = Arc::new(FactorySlots::new(2));
        let (first, second) = (take_now(&slots), take_now(&slots));
        assert!(first.is_some() && second.is_some());
        assert!(take_now(&slots).is_none(), "a third waits");
        drop(first);
        assert!(take_now(&slots).is_some(), "until one ends");
    }

    #[test]
    fn a_raised_limit_lets_more_runs_in_at_once() {
        let slots = Arc::new(FactorySlots::new(1));
        let _running = take_now(&slots).expect("a place");
        slots.set_limit(|| 3);
        assert_eq!(free(&slots), 2);
    }

    /// The runs that are running go on: the limit is met as they end.
    #[test]
    fn a_lowered_limit_holds_once_the_runs_above_it_end() {
        let slots = Arc::new(FactorySlots::new(4));
        let mut running: Vec<_> = (0..3).map(|_| take_now(&slots).expect("a place")).collect();
        slots.set_limit(|| 1);
        assert_eq!(free(&slots), 0, "the free place is gone at once");
        running.pop();
        assert_eq!(free(&slots), 0, "two still run, one more than may");
        running.pop();
        assert_eq!(free(&slots), 0, "one runs, as many as may");
        running.pop();
        assert_eq!(free(&slots), 1, "and its place is free again");
    }

    /// Lowered and raised again while the runs above it still run: no
    /// place is lost, and none is counted twice.
    #[test]
    fn a_limit_changed_back_before_runs_end_is_the_limit_again() {
        let slots = Arc::new(FactorySlots::new(3));
        let running: Vec<_> = (0..3).map(|_| take_now(&slots).expect("a place")).collect();
        slots.set_limit(|| 1);
        slots.set_limit(|| 3);
        assert_eq!(free(&slots), 0, "three run, as many as may");
        drop(running);
        assert_eq!(free(&slots), 3);
        slots.set_limit(|| 2);
        slots.set_limit(|| 5);
        assert_eq!(free(&slots), 5);
    }

    /// A reload may come while you set the number: neither reads what holds
    /// before the other is done, so neither puts back an older one.
    #[test]
    fn what_a_limit_is_to_be_is_asked_with_the_limit_held() {
        let slots = FactorySlots::new(1);
        slots.set_limit(|| {
            assert!(slots.limit.try_lock().is_err(), "another could change it");
            2
        });
        assert_eq!(slots.at_once(), 2);
    }

    /// Runs, each by its id, and what the chat needs for them: `typed` is a
    /// message of yours, `shell` what a command of yours printed.
    fn made(tx: &mut Tx<'_>) -> Result<Vec<Run>, StoreError> {
        snapshots::put(tx, "snap", "{}")?;
        channels::ensure(tx, "all", "factory")?;
        for (id, kind, trust) in [("typed", "you", "you"), ("shell", "shell", "external")] {
            let message = NewMessage {
                id,
                channel: "all",
                author: "you",
                author_kind: kind,
                trust,
                text: "how's it going?",
                run_id: None,
                reply: None,
                visibility: forge_core::chat::Visibility::All,
                approval: None,
            };
            messages::insert(tx, message)?;
        }
        let answer = |id, bot| NewRun {
            authorization: Authorization::YouConfirmed,
            started_by: StartedBy::Message("typed"),
            ..new_run(id, bot, "all")
        };
        let lead = |id| answer(id, "lead");
        let mut all = Vec::new();
        for new in [
            lead("answer"),
            answer("another bot", "developer"),
            NewRun {
                started_by: StartedBy::Message("shell"),
                ..lead("shell output")
            },
            NewRun {
                started_by: StartedBy::Message("gone"),
                ..lead("no message")
            },
            NewRun {
                authorization: Authorization::YouApproved,
                ..lead("approved")
            },
            NewRun {
                mode: RunMode::RollCall,
                ..lead("roll call")
            },
            NewRun {
                started_by: StartedBy::Card {
                    number: 3,
                    message: Some("typed"),
                    by: None,
                },
                ..lead("card")
            },
            NewRun {
                started_by: StartedBy::Routine {
                    name: "nightly",
                    commit: None,
                    by: None,
                },
                ..lead("routine")
            },
        ] {
            all.push(runs::insert(tx, new)?);
        }
        // Each asked a question, and the bot it asked asked another.
        for asker in all.clone() {
            let mut asker = asker;
            for deep in ["asked", "deeper"] {
                let id = format!("{} {deep}", asker.id);
                let question = NewRun {
                    authorization: Authorization::Question,
                    mode: RunMode::Question,
                    started_by: StartedBy::Question(&asker),
                    ..new_run(&id, "lead", "all")
                };
                asker = runs::insert(tx, question)?;
                all.push(asker.clone());
            }
        }
        // A card its answer to you started: it led to it, and waits for
        // nothing from it.
        let started = NewRun {
            started_by: StartedBy::Question(&all[0]),
            ..lead("started by the answer")
        };
        all.push(runs::insert(tx, started)?);
        // What started these outweighs a message of yours: they have one too.
        tx.conn().execute_batch(
            "UPDATE runs SET trigger_message = 'typed'
             WHERE id IN ('routine', 'started by the answer')",
        )?;
        let stored = all.iter().map(|run| runs::get(tx.conn(), &run.id));
        stored.map(|run| Ok(run?.expect("made"))).collect()
    }

    /// The ids of the runs [`made`] in the testkit's factory, changed by
    /// `setup` first, that wait for the lead's place.
    async fn in_the_leads(setup: impl FnOnce(&Path)) -> Vec<String> {
        let (home, daemon) = forged().await;
        let factory = home.path().join(FACTORY);
        forge_testkit::write_factory(&factory);
        setup(&factory);
        let host = daemon.register(FACTORY, &factory).await.expect("a factory");
        host.loaded().expect("it loads");
        let runs = host.write(1, made).await.expect("the runs are made");
        let mut ids = Vec::new();
        for run in runs {
            if Line::of(&host, &run).await.expect("read") == Line::Lead {
                ids.push(run.id);
            }
        }
        ids.sort();
        ids
    }

    /// The factory's lead is whom `forge.toml` names, not who has its id.
    #[tokio::test]
    async fn only_the_leads_answer_to_you_and_its_questions_have_the_leads_place() {
        let leads_are = |of: &str| ["", " asked", " asked deeper"].map(|q| format!("{of}{q}"));
        assert_eq!(in_the_leads(|_| {}).await, leads_are("answer"));
        let developer_leads = |factory: &Path| {
            let toml = forge_testkit::FORGE_TOML.replace("\"lead\"", "\"developer\"");
            forge_testkit::write(factory, "forge.toml", &toml);
        };
        assert_eq!(
            in_the_leads(developer_leads).await,
            leads_are("another bot")
        );
    }

    /// Runs that wait for a place, each polled as its task would be.
    struct Waiting(Vec<Pin<Box<dyn Future<Output = Option<Slots>>>>>);

    impl Waiting {
        fn new(forged: &Arc<Semaphore>, factory: &Arc<FactorySlots>, runs: usize) -> Self {
            let run = |_| {
                let (forged, factory) = (Arc::clone(forged), Arc::clone(factory));
                Box::pin(async move { both(&forged, &factory).await }) as Pin<Box<_>>
            };
            Self((0..runs).map(run).collect())
        }

        /// What those hold that have their places now, once each had its
        /// turn, and those it woke theirs.
        fn started(&mut self) -> Vec<Slots> {
            let mut started = Vec::new();
            let mut cx = Context::from_waker(Waker::noop());
            for _ in 0..3 {
                self.0.retain_mut(|run| match run.as_mut().poll(&mut cx) {
                    Poll::Ready(slots) => {
                        started.extend(slots);
                        false
                    }
                    Poll::Pending => true,
                });
            }
            started
        }
    }

    #[test]
    fn runs_that_wait_for_their_factorys_place_hold_none_of_forgeds() {
        let forged = Arc::new(Semaphore::new(6));
        let (one, other) = (
            Arc::new(FactorySlots::new(1)),
            Arc::new(FactorySlots::new(4)),
        );
        let mut waiting = Waiting::new(&forged, &one, 7);
        let running = waiting.started();
        assert_eq!((running.len(), waiting.0.len()), (1, 6));
        assert_eq!(Waiting::new(&forged, &other, 9).started().len(), 4);
        drop(running);
        assert_eq!(waiting.started().len(), 1, "the next one's turn");
    }

    #[test]
    fn a_number_lowered_while_runs_wait_for_forgeds_places_holds_for_them() {
        let forged = Arc::new(Semaphore::new(1));
        let elsewhere = Arc::clone(&forged).try_acquire_owned().expect("free");
        let factory = Arc::new(FactorySlots::new(3));
        let mut waiting = Waiting::new(&forged, &factory, 3);
        assert_eq!(waiting.started().len(), 0);
        factory.set_limit(|| 1);
        forged.add_permits(5);
        drop(elsewhere);
        let running = waiting.started();
        assert_eq!(running.len(), 1, "as many as may now");
        assert_eq!(waiting.started().len(), 0);
        drop(running);
        assert_eq!(waiting.started().len(), 1);
    }

    /// Stopped while it waits for either place, it keeps none.
    #[test]
    fn a_stopped_run_that_waits_leaves_both_places_free() {
        let forged = Arc::new(Semaphore::new(1));
        let factory = Arc::new(FactorySlots::new(1));
        let its = take_now(&factory).expect("free");
        let mut waiting = Waiting::new(&forged, &factory, 2);
        assert_eq!(waiting.started().len(), 0);
        drop(waiting);
        drop(its);
        let ours = Arc::clone(&forged).try_acquire_owned().expect("free");
        let mut waiting = Waiting::new(&forged, &factory, 2);
        assert_eq!(waiting.started().len(), 0);
        // It has forged's place, and hasn't seen it yet.
        drop(ours);
        drop(waiting);
        assert_eq!((forged.available_permits(), free(&factory)), (1, 1));
    }

    /// `max_concurrent_runs` has no say in it.
    #[tokio::test]
    async fn the_leads_place_is_one_whatever_the_limit() {
        let (_home, daemon, host) = forged_with_factory().await;
        let control = RunControl::default();
        for limit in [1, 9, 2] {
            host.slots.set_limit(|| limit);
            let mut places = Vec::new();
            for _ in 0..2 {
                places.push(tokio::select! {
                    biased;
                    slots = acquire(&daemon, &host, Line::Lead, &control) => slots,
                    () = std::future::ready(()) => None,
                });
            }
            let taken = places.iter().flatten().count();
            assert_eq!(taken, 1, "with a limit of {limit}");
        }
    }
}
