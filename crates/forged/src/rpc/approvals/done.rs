//! Answering whether a card is done (spec §8.4, §10.1): `once` puts it in
//! Done, and `deny` with your words has its bot work on with them. What it
//! asks must be so still; if not, nothing is done and you're asked anew,
//! which the refusal says.

mod signed;

use super::super::{Failure, arrivals, chat};
use super::cards::{sets_off, start};
use super::{as_shown, info, name_shown, redactor_for};
use crate::board::{self, Starter, done, own_bot};
use crate::copies::outlook::{self, Place};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::wire;
use crate::{copies, redaction};
use forge_core::Slug;
use forge_core::approval::{DoneAsk, DoneChanged, EditedFile, LastSaid, Via};
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::{
    ApprovalInfo, ApprovalResolveParams, BranchFile, ComesIn, DidntComeIn, GrantScope, NotInWhy,
    Trouble, YourFiles,
};
use forge_store::approvals::{self, Approval};
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, cards};
use std::sync::Arc;

/// Your answer, before it's looked at whether the ask still fits.
enum Answer {
    Done,
    NotDone(chat::Said, Slug),
}

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    (approval, run): (&Approval, Option<&Run>),
    ask: &DoneAsk,
    p: &ApprovalResolveParams,
    via: Option<Via>,
) -> Result<ApprovalInfo, Failure> {
    // Places precedes copies, as for project deletion; loads is taken last.
    // Move all guards into acceptance so cancellation cannot unlock them
    // while the store transaction is queued.
    let places_stay = Arc::clone(&host.places).lock_owned().await;
    let copies_stay = copies::left::answering(daemon, host, ask.card).await?;
    let loads_stay = host.hold_loads().await;
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = Arc::new(Starter::new(daemon, host, secrets).map_err(Failure::conflict)?);
    let answer = read(daemon, host, &starter, ask, p)?;
    let snapshot =
        signed::Snapshot::after_settling(daemon, host, approval, run, via.as_ref()).await?;
    let (id, asked) = (approval.id, ask.clone());
    let (taken, begun, guards) = host
        .write(daemon.now_ms(), move |tx| {
            // The store owns its returned value until COMMIT finishes, even
            // when the caller is cancelled. Callback locals drop too soon.
            let guards = (places_stay, copies_stay, loads_stay);
            snapshot.holds(tx)?;
            // Work may have begun on the card since it was read, and closed it.
            let open = approvals::still_open(tx.conn(), id)?;
            // Kept even though your answer isn't taken, so it's no error yet.
            if let Some(stale) = starter.asked_anew(tx, &asked)? {
                return Ok((Err(stale), Vec::new(), guards));
            }
            let (taken, begun) = match &answer {
                Answer::Done => starter.yes(tx, &open, &asked, via.as_ref())?,
                Answer::NotDone(said, bot) => {
                    let taken = done::no(tx, &open)?;
                    (taken, works_on(tx, &starter, asked.card, bot, said)?)
                }
            };
            Ok((Ok(taken), begun, guards))
        })
        .await?;
    drop(guards);
    match taken {
        Ok(answered) => {
            board::drive(daemon, host, begun);
            daemon.arriving.wake();
            let secrets = redactor_for(daemon, run).await;
            Ok(info(&answered, run, &secrets))
        }
        Err(stale) => Err(changed(stale, ask.card)),
    }
}

/// Your answer in `p`, if it's one that `ask` takes.
fn read(
    daemon: &Daemon,
    host: &FactoryHost,
    starter: &Arc<Starter>,
    ask: &DoneAsk,
    p: &ApprovalResolveParams,
) -> Result<Answer, Failure> {
    if p.command.is_some() {
        return Err(Failure::invalid("this ask has no command to edit"));
    }
    let how = || {
        format!(
            "say what's missing, and its bot works on: pixelbots card not-done {} \"…\"",
            ask.card
        )
    };
    match (p.answer, p.words.as_deref()) {
        (GrantScope::Once, None) => Ok(Answer::Done),
        (GrantScope::Once, Some(_)) => Err(Failure::invalid(format!(
            "a yes takes no words; if it isn't done, {}",
            how()
        ))),
        (GrantScope::Deny, Some(words)) if !words.trim().is_empty() => {
            let Some(bot) = &ask.after.works_on else {
                return Err(Failure::conflict(format!(
                    "no bot would work on: card #{} has none",
                    ask.card
                )));
            };
            let words = (ask.card, bot.as_str(), words);
            let said = chat::to_work_on(daemon, host, Arc::clone(starter), words)?;
            Ok(Answer::NotDone(said, bot.clone()))
        }
        (GrantScope::Deny, _) => Err(Failure::invalid(how())),
        (GrantScope::Run | GrantScope::Mac | GrantScope::Team, _) => {
            Err(Failure::conflict(format!(
                "whether a card is done is answered `once` (it is); if it isn't, {}",
                how()
            )))
        }
    }
}

/// Write what you `said` on card `number` and have `bot` work on with it, or
/// neither.
fn works_on(
    tx: &mut Tx<'_>,
    starter: &Starter,
    number: i64,
    bot: &Slug,
    said: &chat::Said,
) -> Result<Vec<Run>, StoreError> {
    let card = cards::get(tx.conn(), number)?;
    if let Some(card) = card.filter(|card| own_bot(card, bot.as_str()).is_some())
        && let Err(held) = starter.would(tx.conn(), &card, bot)?
    {
        let (board::Held::Going(why) | board::Held::Cannot(why)) = held;
        return Err(StoreError::Conflict(format!(
            "{bot} can't work on card #{number}: {why}"
        )));
    }
    let (_, came) = said.write(tx)?;
    Ok(came.runs)
}

/// That your answer wasn't taken, and where or when you're asked again.
fn changed(stale: done::Stale, card: i64) -> Failure {
    let what = match stale.changed {
        DoneChanged::Starts => format!("what card #{card} starts once it's done"),
        DoneChanged::Commit => format!("the work on card #{card}"),
        DoneChanged::Card => format!("card #{card}"),
    };
    let again = match stale.anew {
        Some(id) => format!("as it is now: pixelbots approval show {id}"),
        None => "once nobody works on the card".into(),
    };
    Failure::conflict(format!(
        "{what} has changed since, so nothing was done; you're asked again {again}"
    ))
}

pub(in crate::rpc) fn files_changed(
    changed: forge_core::diff::FilesChanged,
) -> forge_proto::FilesChanged {
    forge_proto::FilesChanged {
        files: changed.files,
        added: changed.added,
        removed: changed.removed,
    }
}

/// The ask, as clients see it. The card's version isn't told: it's for the
/// check that what you answer is still so.
pub(super) fn shown(asked: &DoneAsk, secrets: &Redactor) -> forge_proto::DoneAsk {
    let one = |text: &str| as_shown(text, Lines::One, secrets);
    let named = |name: &str| name_shown(name, secrets);
    let said = |said: &LastSaid| forge_proto::LastSaid {
        bot: named(&said.bot),
        message: said.message.clone(),
        at_ms: said.at_ms,
        text: as_shown(&said.text, Lines::Many, secrets),
    };
    let edited = asked.edited.iter().map(|file| edited(file, secrets));
    let onto = asked.branch.as_ref().map(|branch| branch.onto.as_str());
    let after = &asked.after;
    let stays = after.stays.iter().map(|stays| forge_proto::StaysAsk {
        card: wire(stays.card),
        why: one(&stays.why),
    });
    forge_proto::DoneAsk {
        card: wire(asked.card),
        title: one(&asked.title),
        workflow: asked.workflow.as_deref().map(named),
        said: asked.said.as_ref().map(said),
        tainted: asked.tainted,
        edited: edited.collect(),
        branch: asked.branch.as_ref().map(|branch| forge_proto::DoneBranch {
            name: named(&branch.name),
            onto: named(&branch.onto),
            changed: branch.changed.map(files_changed),
            by_pull_request: branch.by_pull_request,
            // [`describe`]'s, which reads the repository as it is.
            files: None,
            new: Vec::new(),
            comes_in: None,
        }),
        starts: after.starts.iter().map(|s| start(s, secrets)).collect(),
        stays: stays.collect(),
        sets_off: after
            .sets_off
            .iter()
            .map(|s| sets_off(s, secrets))
            .collect(),
        works_on: after.works_on.as_ref().map(|bot| named(bot.as_str())),
        changed: asked.changed.map(|changed| match changed {
            DoneChanged::Card => forge_proto::DoneChanged::Card,
            DoneChanged::Commit => forge_proto::DoneChanged::Commit,
            DoneChanged::Starts => forge_proto::DoneChanged::Starts,
        }),
        agreed_at_ms: asked.agreed.as_ref().map(|agreed| agreed.at_ms),
        missed: asked.missed.as_ref().map(|missed| {
            let missed = arrivals::missed(missed, onto.unwrap_or_default());
            missed_shown(missed, secrets)
        }),
    }
}

fn edited(file: &EditedFile, secrets: &Redactor) -> forge_proto::EditedFile {
    forge_proto::EditedFile {
        path: name_shown(&file.path, secrets),
        lines: file.lines.map(|lines| forge_proto::LineCount {
            added: lines.added,
            removed: lines.removed,
        }),
        deleted: file.deleted,
    }
}

/// `missed` with every text in it as an ask shows it: what mends it ends
/// with that you can try again.
fn missed_shown(missed: DidntComeIn, secrets: &Redactor) -> DidntComeIn {
    let one = |text: &str| as_shown(text, Lines::One, secrets);
    let many = |text: &str| as_shown(text, Lines::Many, secrets);
    let names = |files: Vec<String>| files.iter().map(|f| name_shown(f, secrets)).collect();
    DidntComeIn {
        onto: name_shown(&missed.onto, secrets),
        why: match missed.why {
            NotInWhy::Conflicts { files } => NotInWhy::Conflicts {
                files: names(files),
            },
            NotInWhy::Check {
                command,
                ran_out_ms,
                printed,
            } => NotInWhy::Check {
                command: one(&command),
                ran_out_ms,
                printed: many(&printed),
            },
            NotInWhy::InTheWay { files } => NotInWhy::InTheWay {
                files: names(files),
            },
            NotInWhy::Gone => NotInWhy::Gone,
            NotInWhy::Unlinked => NotInWhy::Unlinked,
            NotInWhy::Other(trouble) => NotInWhy::Other(Trouble {
                said: one(&trouble.said),
                to_do: (trouble.to_do)
                    .map(|mends| one(&format!("{mends}, or try again with `y`."))),
                printed: trouble.printed.as_deref().map(many),
                moved: trouble.moved,
            }),
        },
        ..missed
    }
}

/// Say what the card's branch changed and how a yes would bring it in, as
/// that's now.
pub(super) async fn describe(
    daemon: &Daemon,
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    ask: &DoneAsk,
    secrets: &Redactor,
) {
    let forge_proto::Ask::Done(done) = &mut shown.ask else {
        return;
    };
    let Some(branch) = &mut done.branch else {
        return;
    };
    let seen = outlook::of_ask(daemon, host, ask).await;
    let seen = match seen {
        Ok(Some(seen)) => seen,
        Ok(None) => return,
        Err(e) => {
            tracing::error!(card = ask.card, error = %e, "how its work would come in is unread");
            return;
        }
    };
    let named = |name: &str| name_shown(name, secrets);
    branch.new = seen.new.iter().map(|file| edited(file, secrets)).collect();
    branch.files = seen.files.map(|files| {
        let one = |changed: &outlook::Changed| BranchFile {
            file: edited(&changed.file, secrets),
            both: changed.both,
        };
        files.iter().map(one).collect()
    });
    branch.comes_in = seen.way.map(|way| ComesIn {
        checks: (way.checks.iter())
            .map(|check| as_shown(check, Lines::One, secrets))
            .collect(),
        after: way.after.map(wire),
        ahead: way.ahead,
        folder: named(&way.folder),
        yours: match arrivals::your_files(&way.yours) {
            YourFiles::OnBranch(branch) => YourFiles::OnBranch(named(&branch)),
            other => other,
        },
        in_the_way: way.blocked_by.iter().map(|file| named(file)).collect(),
        gone: way.place == Place::Gone,
        unlinked: way.place == Place::Unlinked,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{card, forged_with_factory, new_run};
    use forge_core::approval::{AfterDone, ApprovalKind, ApprovalStatus, Ask, RunStartAsk};
    use forge_core::board::Column;
    use forge_core::run::RunStatus;
    use forge_store::approvals::NewApproval;
    use forge_store::cards::finished;
    use forge_store::runs::{self, StartedBy};

    /// A card whose own run has ended, and its ask as it's read before you
    /// answer. `then` comes in between, and the card's title changes too:
    /// what's said to your yes, and whether you're asked about it now.
    async fn yes_after(
        then: impl FnOnce(&mut Tx<'_>, i64) -> Result<(), StoreError> + Send + 'static,
    ) -> (String, bool, Vec<i64>) {
        let (_home, daemon, host) = forged_with_factory().await;
        let asks = |tx: &mut Tx<'_>| {
            let number = card(tx)?.number;
            let place = forge_core::chat::Place::Card(number).to_string();
            let own = forge_store::runs::NewRun {
                started_by: StartedBy::Card {
                    number,
                    message: None,
                    by: None,
                },
                ..new_run("own", "developer", &place)
            };
            let run = runs::insert(tx, own)?;
            for status in [RunStatus::Running, RunStatus::Completed] {
                runs::set_status(tx, &run.id, status, None, None)?;
            }
            let asked = DoneAsk {
                card: number,
                version: 1,
                title: "Work".into(),
                workflow: None,
                said: None,
                tainted: false,
                edited: Vec::new(),
                branch: None,
                after: AfterDone::default(),
                changed: None,
                agreed: None,
                missed: None,
            };
            approvals::ask_done(tx, asked, Some(&run))
        };
        let read = host.write(1, asks).await.expect("asked");
        let Ask::Done(ask) = read.ask.clone() else {
            panic!("{read:?}");
        };
        let number = ask.card;
        let between = move |tx: &mut Tx<'_>| {
            then(tx, number)?;
            let version = cards::get(tx.conn(), number)?.expect("it").version;
            let edit = cards::Edit {
                title: Some("Other work".into()),
                ..cards::Edit::default()
            };
            cards::edit(tx, number, version, &edit, cards::By::You).map(drop)
        };
        host.write(2, between).await.expect("written");
        let yes = serde_json::json!({ "id": read.id, "answer": "once" });
        let yes = serde_json::from_value(yes).expect("an answer");
        let refused = answer(&daemon, &host, (&read, None), &ask, &yes, None).await;
        let Failure(refused) = refused.expect_err("it isn't as it was");
        let now = move |c: &forge_store::Connection| {
            Ok((
                approvals::open_done(c, number)?.is_some(),
                finished::due(c)?,
            ))
        };
        let (open, due) = host.store.read(now).await.expect("read");
        (refused.message, open, due)
    }

    /// Work that began, or your move, closed the ask since it was read: an
    /// answer to it opens no other beside that.
    #[tokio::test]
    async fn an_answer_to_an_ask_that_closed_meanwhile_asks_nothing_anew() {
        let begins = |tx: &mut Tx<'_>, number: i64| {
            let place = forge_core::chat::Place::Card(number).to_string();
            runs::insert(tx, new_run("review", "qa", &place)).map(drop)
        };
        let (said, open, due) = yes_after(begins).await;
        assert_eq!(said, "approval 1 is already expired");
        assert_eq!((open, due), (false, vec![1]), "it's asked after the work");

        let moves = |tx: &mut Tx<'_>, number: i64| {
            let version = cards::get(tx.conn(), number)?.expect("it").version;
            cards::move_to(tx, number, version, Column::Review, cards::By::You).map(drop)
        };
        let (said, open, due) = yes_after(moves).await;
        assert_eq!(said, "approval 1 is already expired");
        assert_eq!((open, due), (false, vec![]), "you moved it");
    }

    /// The ask is still open, and a request for work on the card has come:
    /// you're asked once that's answered.
    #[tokio::test]
    async fn an_ask_that_changed_on_a_card_that_isnt_quiet_comes_back_later() {
        let requests = |tx: &mut Tx<'_>, number: i64| {
            let place = forge_core::chat::Place::Card(number).to_string();
            let request = RunStartAsk::new("qa", "developer", &place, 1, "m", "look");
            let new = NewApproval {
                ask: &Ask::RunStart(request),
                run_id: None,
                call_key: None,
                requested_by: "developer",
                channel: Some(&place),
            };
            approvals::ask(tx, new)?;
            let asked = approvals::of_kind(tx.conn(), ApprovalKind::Done, ApprovalStatus::Pending)?;
            assert_eq!(asked.len(), 1, "it's still open");
            Ok(())
        };
        let (said, open, due) = yes_after(requests).await;
        assert_eq!(
            said,
            "card #1 has changed since, so nothing was done; you're asked again once nobody \
             works on the card"
        );
        assert_eq!((open, due), (false, vec![1]));
    }
}
