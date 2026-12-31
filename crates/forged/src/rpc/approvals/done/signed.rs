//! A phone's Done yes stays bound to the live arrival description until
//! acceptance, not just to the earlier signature verification.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::phone::answers;
use crate::rpc::Failure;
use crate::rpc::approvals::shown::as_sent;
use forge_core::approval::Via;
use forge_store::approvals::Approval;
use forge_store::runs::Run;
use forge_store::{StoreError, Tx};

const CHANGED: &str = "the ask changed since it was shown; look again";

/// The store revision underlying a freshly revalidated signed description.
/// Mac answers keep their existing transaction checks instead.
#[derive(Debug)]
pub(super) struct Snapshot(Option<u64>);

impl Snapshot {
    /// Called after settlement with places, copies and loads held through
    /// acceptance. The factory's check settings, settling and arrival can't
    /// change this description meanwhile. Git changes from outside forged
    /// are checked again by arrival before it merges anything.
    pub(super) async fn after_settling(
        daemon: &Daemon,
        host: &FactoryHost,
        approval: &Approval,
        run: Option<&Run>,
        via: Option<&Via>,
    ) -> Result<Self, Failure> {
        let Some(signed) = via.and_then(|via| via.signed.as_ref()) else {
            return Ok(Self(None));
        };
        // The actor has one connection. Unlike the last event, this also
        // counts writes without events (e.g. settling a branch's tip).
        let revision = host.store.read(|c| Ok(c.total_changes())).await?;
        let asked = as_sent((daemon, host), approval, run).await;
        let hash = answers::shown(&host.id, &asked).map(|hash| hash.to_string());
        if hash.as_deref() != Some(signed.shown.as_str()) {
            return Err(Failure::conflict(CHANGED));
        }
        Ok(Self(Some(revision)))
    }

    /// Runs before any writes in the accepting transaction. A change while
    /// the repository was read, or while this transaction queued, refuses
    /// the yes: no approval, arrival or dependent work is written.
    pub(super) fn holds(self, tx: &Tx<'_>) -> Result<(), StoreError> {
        if self
            .0
            .is_some_and(|revision| revision != tx.conn().total_changes())
        {
            return Err(StoreError::Conflict(CHANGED.into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::phone::answers;
    use crate::rpc::approvals::shown::as_sent;
    use crate::testing::{FACTORY, card, done_in_a_bots_words, forged_with_factory, new_run};
    use forge_core::approval::{Ask, Signed};
    use forge_core::board::{Column, Priority, Who};
    use forge_core::run::RunStatus;
    use forge_store::card_arrivals;
    use forge_store::card_copies::{self, LeftOut, Making};
    use forge_store::runs::{self, StartedBy};
    use forge_testkit::git;

    async fn waiting(host: &FactoryHost, daemon: &Daemon, dir: &std::path::Path) -> Approval {
        let repo = dir.join("repository");
        std::fs::create_dir(&repo).unwrap();
        git::run(&repo, &["init", "-q", "-b", "main"]);
        git::run(&repo, &["commit", "-q", "--allow-empty", "-m", "base"]);
        let base = git::run(&repo, &["rev-parse", "HEAD"]);
        let copy = dir.join("copy");
        git::run(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "forge/card-1",
                copy.to_str().unwrap(),
            ],
        );
        std::fs::write(copy.join("work.txt"), "work").unwrap();
        git::run(&copy, &["add", "work.txt"]);
        git::run(&copy, &["commit", "-q", "-m", "work"]);
        let tip = git::run(&copy, &["rev-parse", "HEAD"]);
        host.local
            .link(Slug::new("code").unwrap(), repo.clone())
            .unwrap();
        let starter = Starter::new(daemon, host, Redactor::new(Vec::new())).unwrap();
        host.write(1, move |tx| {
            let own = card(tx)?;
            let bot = Who::Bot(Slug::new("developer").unwrap());
            cards::create(
                tx,
                &cards::NewCard {
                    project: FACTORY,
                    column: Column::Ready,
                    column_id: None,
                    title: "Next work",
                    description: "",
                    priority: Priority::Normal,
                    labels: &[],
                    assignee: Some(&bot),
                    due: None,
                    blocked_by: &[own.number],
                    run: None,
                },
                &Who::You,
            )?;
            let run = runs::insert(
                tx,
                forge_store::runs::NewRun {
                    started_by: StartedBy::Card {
                        number: own.number,
                        message: None,
                        by: None,
                    },
                    ..new_run("own", "developer", "#1")
                },
            )?;
            runs::set_status(tx, &run.id, RunStatus::Running, None, None)?;
            runs::set_status(tx, &run.id, RunStatus::Completed, None, None)?;
            card_copies::making(
                tx,
                Making {
                    card: own.number,
                    repository: repo.to_str().unwrap(),
                    path: copy.to_str().unwrap(),
                    branch: "forge/card-1",
                    base: &base,
                    onto: "main",
                },
            )?;
            card_copies::made(tx, own.number, &tip, &LeftOut::default())?;
            let mut initial = done_in_a_bots_words(own.number, "Work");
            initial.version = 0; // Ask anew with the actual dependent work and branch.
            approvals::ask_done(tx, initial.clone(), Some(&run))?;
            assert!(starter.asked_anew(tx, &initial)?.is_some());
            Ok(approvals::open_done(tx.conn(), own.number)?.unwrap())
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn an_unchanged_signed_yes_is_accepted_after_settlement() {
        let (home, daemon, host) = forged_with_factory().await;
        let approval = waiting(&host, &daemon, home.path()).await;
        let Ask::Done(ask) = &approval.ask else {
            panic!("a Done ask")
        };
        let shown = as_sent((&daemon, &host), &approval, None).await;
        let hash = answers::shown(FACTORY, &shown).unwrap().to_string();
        let via = Via {
            phone: 1,
            signed: Some(Signed {
                shown: hash.clone(),
                signature: "already verified".into(),
            }),
        };
        let p =
            serde_json::from_value(serde_json::json!({"id":approval.id,"answer":"once"})).unwrap();
        let yes = answer(&daemon, &host, (&approval, None), ask, &p, Some(via))
            .await
            .unwrap();
        assert_eq!(yes.status, forge_proto::ApprovalStatus::Approved);
        host.store
            .read(move |c| {
                let accepted = approvals::get(c, approval.id)?.unwrap();
                assert_eq!(accepted.via.unwrap().signed.unwrap().shown, hash);
                assert!(
                    card_arrivals::of_card(c, 1)?.is_some(),
                    "the signed work may arrive"
                );
                assert_eq!(
                    runs::of_card(c, 2)?.len(),
                    0,
                    "dependent work waits for arrival"
                );
                Ok(())
            })
            .await
            .unwrap();
        drop(host.copies.try_lock().expect("acceptance released copies"));
        drop(host.places.try_lock().expect("acceptance released places"));
    }

    /// SQLite's hook runs inside COMMIT, after the accepting callback has
    /// returned. Settlement commits are ignored: only the arrival's commit
    /// is held, so this exercises the real answer path and store actor.
    #[tokio::test]
    async fn acceptance_guards_survive_callback_return_and_caller_cancellation() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let (home, daemon, host) = forged_with_factory().await;
        let approval = waiting(&host, &daemon, home.path()).await;
        let id = approval.id;
        let shown = as_sent((&daemon, &host), &approval, None).await;
        let via = Via {
            phone: 1,
            signed: Some(Signed {
                shown: answers::shown(FACTORY, &shown).unwrap().to_string(),
                signature: "already verified".into(),
            }),
        };
        let (committing, reached) = tokio::sync::oneshot::channel();
        let (release, resume) = std::sync::mpsc::channel();
        host.store
            .configure_for_test(move |c| {
                let arriving = Arc::new(AtomicBool::new(false));
                let written = Arc::clone(&arriving);
                c.update_hook(Some(move |_, _: &str, table: &str, _| {
                    if table == "card_arrivals" {
                        written.store(true, Ordering::SeqCst);
                    }
                }))?;
                let mut committing = Some(committing);
                c.commit_hook(Some(move || {
                    if arriving.load(Ordering::SeqCst)
                        && let Some(committing) = committing.take()
                    {
                        // A failed assertion must also unblock the store thread.
                        let _ = committing.send(());
                        let _ = resume.recv();
                    }
                    false
                }))?;
                Ok(())
            })
            .await
            .unwrap();
        let answering = {
            let (daemon, host) = (Arc::clone(&daemon), Arc::clone(&host));
            tokio::spawn(async move {
                let Ask::Done(ask) = &approval.ask else {
                    panic!("a Done ask")
                };
                let p =
                    serde_json::from_value(serde_json::json!({"id":approval.id,"answer":"once"}))
                        .unwrap();
                answer(&daemon, &host, (&approval, None), ask, &p, Some(via)).await
            })
        };
        reached.await.expect("the accepting callback returned");
        assert_acceptance_held(&host);
        assert_loading_held(&host).await;
        answering.abort();
        assert!(answering.await.unwrap_err().is_cancelled());
        assert_acceptance_held(&host);
        assert_loading_held(&host).await;
        release.send(()).unwrap();
        // This read queues behind COMMIT. A cancelled caller must not drop
        // its returned guards until the approval and arrival are durable.
        host.store
            .read(move |c| {
                assert_eq!(
                    approvals::get(c, id)?.unwrap().status,
                    forge_core::approval::ApprovalStatus::Approved
                );
                assert!(card_arrivals::of_card(c, 1)?.is_some());
                assert!(runs::of_card(c, 2)?.is_empty());
                Ok(())
            })
            .await
            .unwrap();
        drop(
            host.places
                .try_lock()
                .expect("places released after commit"),
        );
        drop(
            host.copies
                .try_lock()
                .expect("copies released after commit"),
        );
        drop(host.hold_loads().await);
    }

    fn assert_acceptance_held(host: &FactoryHost) {
        host.places
            .try_lock()
            .expect_err("folder changes must await acceptance's commit");
        host.copies
            .try_lock()
            .expect_err("copy changes must await acceptance's commit");
    }

    async fn assert_loading_held(host: &FactoryHost) {
        tokio::select! {
            biased;
            _guard = host.hold_loads() => panic!("check settings must await acceptance's commit"),
            () = std::future::ready(()) => {}
        }
    }

    /// A write during the final read/transaction gap must fail atomically,
    /// even if it appends no event. The same gate precedes yes in answer.
    #[tokio::test]
    async fn a_store_change_after_revalidation_accepts_nothing() {
        let (home, daemon, host) = forged_with_factory().await;
        let approval = waiting(&host, &daemon, home.path()).await;
        let shown = as_sent((&daemon, &host), &approval, None).await;
        let via = Via {
            phone: 1,
            signed: Some(Signed {
                shown: answers::shown(FACTORY, &shown).unwrap().to_string(),
                signature: "already verified".into(),
            }),
        };
        let places = Arc::clone(&host.places).lock_owned().await;
        let copies = copies::left::answering(&daemon, &host, 1).await.unwrap();
        let loads = host.hold_loads().await;
        let snapshot = super::Snapshot::after_settling(&daemon, &host, &approval, None, Some(&via))
            .await
            .unwrap();
        let starter = Starter::new(&daemon, &host, Redactor::new(Vec::new())).unwrap();
        let Ask::Done(ask) = approval.ask.clone() else {
            panic!("a Done ask")
        };
        // Settlement itself writes this without an event; changing it after
        // the description was read must not slip past an event-seq check.
        host.write(2, |tx| {
            card_copies::worked(
                tx,
                1,
                &card_copies::Left::Nothing {
                    tip: "different".into(),
                },
                None,
            )
        })
        .await
        .unwrap();
        let id = approval.id;
        let taken = host
            .write(3, move |tx| {
                let (_places, _copies, _loads) = (places, copies, loads);
                snapshot.holds(tx)?;
                starter.yes(tx, &approval, &ask, Some(&via))
            })
            .await;
        assert!(matches!(taken, Err(StoreError::Conflict(_))));
        assert_untouched(&host, id).await;
    }

    async fn assert_untouched(host: &FactoryHost, approval: i64) {
        host.store
            .read(move |c| {
                assert_eq!(
                    approvals::get(c, approval)?.unwrap().status,
                    forge_core::approval::ApprovalStatus::Pending
                );
                assert!(
                    card_arrivals::of_card(c, 1)?.is_none(),
                    "no arrival was accepted"
                );
                assert_eq!(cards::get(c, 1)?.unwrap().column, Column::Backlog);
                assert_eq!(
                    runs::of_card(c, 2)?.len(),
                    0,
                    "no dependent work was started"
                );
                Ok(())
            })
            .await
            .unwrap();
    }

    /// This is downstream of signature verification: the retained Via is
    /// exactly the verified hash. Hold the same lock settlement awaits,
    /// change what arrives while it waits, then let acceptance continue.
    async fn refuses_changed_arrival(change: impl FnOnce(&FactoryHost, &std::path::Path)) {
        let (home, daemon, host) = forged_with_factory().await;
        let approval = waiting(&host, &daemon, home.path()).await;
        let Ask::Done(ask) = &approval.ask else {
            panic!("a Done ask")
        };
        assert_eq!(ask.after.starts.len(), 1, "a yes would free dependent work");
        let shown = as_sent((&daemon, &host), &approval, None).await;
        let hash = answers::shown(FACTORY, &shown).unwrap().to_string();
        let via = Via {
            phone: 1,
            signed: Some(Signed {
                shown: hash,
                signature: "already verified".into(),
            }),
        };
        let p =
            serde_json::from_value(serde_json::json!({"id":approval.id,"answer":"once"})).unwrap();
        let held = host.copies.lock().await;
        let yes = answer(&daemon, &host, (&approval, None), ask, &p, Some(via));
        tokio::pin!(yes);
        tokio::select! {
            biased;
            result = &mut yes => panic!("must await settlement: {result:?}"),
            () = std::future::ready(()) => {}
        }
        host.places
            .try_lock()
            .expect_err("the answer holds places while settlement waits for copies");
        change(&host, home.path());
        drop(held);
        let error = yes
            .await
            .expect_err("the signed arrival description no longer holds")
            .into_rpc();
        assert_eq!(error.code, forge_proto::code::CONFLICT);
        assert_untouched(&host, approval.id).await;
    }

    #[tokio::test]
    async fn changed_checks_while_settlement_waits_refuse_the_signed_yes() {
        refuses_changed_arrival(|host, _dir| {
            host.local
                .change_copying(&Slug::new("code").unwrap(), |copying| {
                    copying.checks.push("cargo test".into());
                })
                .unwrap();
        })
        .await;
    }

    #[tokio::test]
    async fn a_changed_checkout_while_settlement_waits_refuses_the_signed_yes() {
        refuses_changed_arrival(|_host, dir| {
            git::run(&dir.join("repository"), &["checkout", "-q", "--detach"]);
        })
        .await;
    }
}
