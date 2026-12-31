//! Cards whose work has ended by itself and that you haven't answered for
//! (spec §10.1, ADR 65): each is due to be asked about, once nobody works on
//! it any more.
//!
//! That a card is due is written with what ends its work, and stays until
//! you answer or its card is in Done. So whatever comes between the two (a
//! review, a failure, a restart) only puts the ask off. Asking is the
//! daemon's; the ask itself is in [`approvals`].

use super::{By, Card, get, going};
use crate::card_arrivals::Step;
use crate::messages::Message;
use crate::runs::Run;
use crate::{Result, Tx, approvals, card_arrivals, card_copies, messages, runs};
use forge_core::approval::{ApprovalKind, ApprovalStatus};
use forge_core::board::Column;
use forge_core::board::columns::Spot;
use forge_core::chat::Place;
use forge_core::run::RunStatus;
use rusqlite::{Connection, OptionalExtension, params};

/// What was done on a card since you last said that it isn't done.
#[derive(Debug)]
pub struct Work {
    /// The workflow that has gone through, if that's what ended last.
    pub workflow: Option<String>,
    /// Every run on the card, whichever bot's, oldest first.
    pub runs: Vec<Run>,
}

impl Work {
    /// The newest words of a run that completed. What one said that was
    /// stopped or failed is no report, and stands in only if none completed.
    pub fn report(&self, conn: &Connection) -> Result<Option<Message>> {
        let (completed, others): (Vec<&Run>, Vec<&Run>) =
            (self.runs.iter()).partition(|run| run.status == RunStatus::Completed);
        let from = if completed.is_empty() {
            others
        } else {
            completed
        };
        let ids: Vec<&str> = from.iter().map(|run| run.id.as_str()).collect();
        messages::newest_of(conn, &ids)
    }
}

/// Whether card `number` can be asked about: one in Done has nothing to be
/// asked.
fn is_open(conn: &Connection, number: i64) -> Result<bool> {
    Ok(get(conn, number)?.is_some_and(|card| !card.is_done()))
}

/// The work of card `number` ended by itself: a run of its own, or
/// `workflow`.
pub(crate) fn ended(tx: &mut Tx<'_>, number: i64, workflow: Option<&str>) -> Result<()> {
    if !is_open(tx.conn(), number)? {
        return Ok(());
    }
    tx.conn().execute(
        "INSERT INTO finished_cards (card, due, workflow) VALUES (?1, 1, ?2)
         ON CONFLICT (card) DO UPDATE SET due = 1, workflow = excluded.workflow",
        params![number, workflow],
    )?;
    Ok(())
}

/// `run` ended by itself. If it's its card's own, that card's work ended. If
/// a message on a card asked for it, it's work on that card once you said
/// that the card isn't done, whichever bot did it: before that, it may be an
/// answer about work that nobody began.
pub(crate) fn run_ended(tx: &mut Tx<'_>, run: &Run) -> Result<()> {
    if let Some(card) = run.card {
        return ended(tx, card, None);
    }
    match Place::read(&run.channel) {
        Some(Place::Card(card)) if goes_on(tx.conn(), card)? => ended(tx, card, None),
        _ => Ok(()),
    }
}

/// Whether what you said last of card `number` is that it isn't done, and
/// you haven't put it back in Backlog.
fn goes_on(conn: &Connection, number: i64) -> Result<bool> {
    let Some(card) = get(conn, number)? else {
        return Ok(false);
    };
    let is_put_off = card.spot().acts_as() == Column::Backlog;
    Ok(!is_put_off && approvals::last_said_not_done(conn, number)?)
}

/// Your yes to card `number` came to nothing: it's due again, unless you
/// put it in Done meanwhile.
pub(crate) fn again(tx: &mut Tx<'_>, number: i64) -> Result<()> {
    if !is_open(tx.conn(), number)? {
        return Ok(());
    }
    tx.conn().execute(
        "INSERT INTO finished_cards (card, due) VALUES (?1, 1)
         ON CONFLICT (card) DO UPDATE SET due = 1",
        [number],
    )?;
    Ok(())
}

/// Card `number` isn't due any more: you said yes to it, or moved it as it
/// asked you. What was done on it still counts, for you haven't said that it
/// isn't done: a yes may come to nothing, and work may go on.
pub(crate) fn not_due(tx: &mut Tx<'_>, number: i64) -> Result<()> {
    tx.conn().execute(
        "UPDATE finished_cards SET due = 0 WHERE card = ?1",
        [number],
    )?;
    Ok(())
}

/// All that was done on card `number` is answered for.
///
/// You said that it isn't done, it's in Done with nothing left to bring in
/// ([`in_done`]), or your yes was to work that Forge brings in nowhere.
/// What's done from now on is what you're asked about next, the runs on it
/// that haven't ended among it.
pub fn answered(tx: &mut Tx<'_>, number: i64) -> Result<()> {
    let open = unfinished_there(tx.conn(), number)?;
    let first_open = open.iter().map(|run| run.number).min();
    tx.conn().execute(
        "INSERT INTO finished_cards (card, answered_run)
             VALUES (?1, COALESCE(?2 - 1, (SELECT MAX(number) FROM runs), 0))
         ON CONFLICT (card) DO UPDATE SET due = 0, answered_run = excluded.answered_run",
        params![number, first_open],
    )?;
    Ok(())
}

/// Card `number` is in Done, or its work came in while it was: nothing is due
/// any more. What was done still counts while its branch has work that isn't
/// in: a later yes would bring that in too.
pub(crate) fn in_done(tx: &mut Tx<'_>, number: i64) -> Result<()> {
    if is_all_in(tx.conn(), number)? {
        answered(tx, number)
    } else {
        not_due(tx, number)
    }
}

/// Whether the branch of card `number` has nothing that isn't in, as far as
/// Forge brought it in: a merge of yours it doesn't know of. One that works
/// in your checkout has no branch.
fn is_all_in(conn: &Connection, number: i64) -> Result<bool> {
    let Some(copy) = card_copies::of_card(conn, number)? else {
        return Ok(true);
    };
    // What's written, or can't be committed yet, goes on the branch later.
    if copy.unlanded.is_some() || copy.problem.is_some() {
        return Ok(false);
    }
    let yes = card_arrivals::of_card(conn, number)?;
    let is_in = yes.is_some_and(|yes| yes.tip == copy.tip && matches!(yes.step, Step::In(_)));
    Ok(is_in || !copy.has_work())
}

/// `card` is moved to `to`: its ask goes, and so does a yes whose work isn't
/// in yet. In Done nothing is due any more ([`in_done`]). Elsewhere it's
/// still due, unless you moved it while it was yours to answer: no bot's
/// move holds the ask back.
pub(super) fn moved(tx: &mut Tx<'_>, card: &Card, to: &Spot, by: By<'_>) -> Result<()> {
    let number = card.number;
    let asked = approvals::open_done(tx.conn(), number)?.is_some();
    approvals::close_done(tx, number)?;
    let agreed = card_arrivals::take_back(tx, number)?.is_some();
    if to.acts_as() == Column::Done {
        return in_done(tx, number);
    }
    if matches!(by, By::You) && (asked || agreed) {
        not_due(tx, number)?;
    }
    Ok(())
}

/// The cards that are due and that you aren't asked about yet: each to be
/// asked about once [`to_ask_about`] says so.
pub fn due(conn: &Connection) -> Result<Vec<i64>> {
    let mut due = conn.prepare_cached(
        "SELECT card FROM finished_cards WHERE due = 1 AND card NOT IN
             (SELECT json_extract(payload, '$.card') FROM approvals
              WHERE kind = 'done' AND status = 'pending')
         ORDER BY card",
    )?;
    let due = due.query_map([], |r| r.get(0))?;
    Ok(due.collect::<rusqlite::Result<_>>()?)
}

/// Card `number`, if you're to be asked now whether it's done: it's due, you
/// aren't asked yet, what was done is on its branch, and it's quiet.
pub fn to_ask_about(conn: &Connection, number: i64) -> Result<Option<Card>> {
    let due = "SELECT due FROM finished_cards WHERE card = ?1";
    let due: Option<bool> = conn.query_row(due, [number], |r| r.get(0)).optional()?;
    if due != Some(true) || approvals::open_done(conn, number)?.is_some() {
        return Ok(None);
    }
    // What isn't on its branch the card says: you write to its bot, and it
    // works on.
    if card_copies::of_card(conn, number)?.is_some_and(|copy| copy.problem.is_some()) {
        return Ok(None);
    }
    let Some(card) = get(conn, number)? else {
        return Ok(None);
    };
    Ok(is_quiet(conn, &card)?.then_some(card))
}

/// Whether nobody works on `card`, whichever bot, and no request for work on
/// it waits for your answer.
pub fn is_quiet(conn: &Connection, card: &Card) -> Result<bool> {
    if going(conn, card)?.is_some() || !unfinished_there(conn, card.number)?.is_empty() {
        return Ok(false);
    }
    let place = Place::Card(card.number).to_string();
    let requests = approvals::of_kind(conn, ApprovalKind::RunStart, ApprovalStatus::Pending)?;
    Ok(!requests
        .iter()
        .any(|request| request.channel.as_deref() == Some(place.as_str())))
}

/// The runs on card `number` that haven't ended: they go on, wait, are
/// queued or were interrupted.
fn unfinished_there(conn: &Connection, number: i64) -> Result<Vec<Run>> {
    let place = Place::Card(number).to_string();
    let mut open = runs::unfinished(conn)?;
    open.retain(|run| run.card == Some(number) || run.channel == place);
    Ok(open)
}

/// What was done on card `number` since you last said that it isn't done.
pub fn work(conn: &Connection, number: i64) -> Result<Work> {
    let kept = "SELECT workflow, answered_run FROM finished_cards WHERE card = ?1";
    let kept = conn.query_row(kept, [number], |r| Ok((r.get(0)?, r.get(1)?)));
    let (workflow, answered) = kept.optional()?.unwrap_or_default();
    Ok(Work {
        workflow,
        runs: runs::on_card_after(conn, number, answered)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::{by_bot, make};
    use crate::cards::{self};
    use crate::runs::{NewRun, StartedBy};
    use crate::testing::{insert_run, store};
    use card_copies::{Left, LeftOut, Making, Unlanded};
    use forge_core::approval::{AfterDone, Ask, Closed, DoneAsk, Resolution, RunStartAsk, YesNo};
    use forge_core::arrival::{Arrived, Cause, YourFiles};
    use forge_core::board::columns::ColumnId;
    use forge_core::caller::Caller;
    use forge_core::chat::Visibility;

    /// The cards that are due and quiet.
    fn to_ask(conn: &Connection) -> Result<Vec<i64>> {
        let mut quiet = due(conn)?;
        for number in quiet.clone() {
            if to_ask_about(conn, number)?.is_none() {
                quiet.retain(|due| *due != number);
            }
        }
        Ok(quiet)
    }

    /// Run `id` says `text` on `card`, as its first reply.
    fn says(tx: &mut Tx<'_>, id: &str, card: i64, text: &str) -> Result<()> {
        let new = messages::NewMessage {
            id: &format!("said by {id}"),
            channel: &format!("#{card}"),
            author: "qa",
            author_kind: "bot",
            trust: "bot",
            text,
            run_id: Some(id),
            reply: Some(1),
            visibility: Visibility::All,
            approval: None,
        };
        messages::insert(tx, new).map(drop)
    }

    /// Run `id` on `card`: the card's own, or one that a message there asks.
    fn run_on(tx: &mut Tx<'_>, id: &str, card: i64, own: bool) -> Result<Run> {
        let like = insert_run(tx, &format!("like {id}"))?;
        runs::set_status(tx, &like.id, RunStatus::Cancelled, None, None)?;
        let started_by = if own {
            StartedBy::Card {
                number: card,
                message: None,
                by: None,
            }
        } else {
            StartedBy::Message("asked")
        };
        let new = NewRun {
            id,
            bot: if own { "developer" } else { "reviewer" },
            channel: &format!("#{card}"),
            authorization: like.authorization,
            mode: like.mode,
            workspace: like.workspace,
            started_by,
            config_snapshot: "snap",
            budget_tokens: 1000,
            project: "shop",
            workspace_path: None,
            budget: None,
        };
        runs::insert(tx, new)?;
        runs::set_status(tx, id, RunStatus::Running, None, None)
    }

    fn ends(tx: &mut Tx<'_>, id: &str, how: RunStatus) -> Result<()> {
        runs::set_status(tx, id, how, None, None).map(drop)
    }

    fn ask(tx: &mut Tx<'_>, card: i64) -> Result<i64> {
        let asked = DoneAsk {
            card,
            version: 1,
            title: "Export".into(),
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
        Ok(approvals::ask_done(tx, asked, None)?.id)
    }

    /// `card` has a branch that's at the commit `tip`, from `main` at `m`.
    fn branch_at(tx: &mut Tx<'_>, card: i64, tip: &str) -> Result<()> {
        let new = Making {
            card,
            repository: "/shop",
            path: "/data/card",
            branch: "forge/card",
            base: "m",
            onto: "main",
        };
        card_copies::making(tx, new)?;
        card_copies::made(tx, card, tip, &LeftOut::default()).map(drop)
    }

    /// Your yes to `card` at the commit `tip`, whose work is in.
    fn comes_in(tx: &mut Tx<'_>, card: i64, tip: &str) -> Result<()> {
        card_arrivals::agreed(tx, card, "/shop", tip, 1)?;
        let came = Arrived {
            onto: "main".into(),
            merge: Some("n".into()),
            checks: Vec::new(),
            folder: "/shop".into(),
            files: YourFiles::Along,
        };
        card_arrivals::arrived(tx, card, came)
    }

    fn moves(tx: &mut Tx<'_>, card: i64, to: impl Into<Spot>) -> Result<()> {
        let version = get(tx.conn(), card)?.expect("it").version;
        cards::move_to(tx, card, version, to, By::You).map(drop)
    }

    async fn with(test: impl FnOnce(&mut Tx<'_>, i64) -> Result<()> + Send + 'static) {
        let (_dir, store) = store().await;
        let done = store.write(5, |tx| {
            let card = make(tx, "Export", Column::InProgress)?;
            test(tx, card)
        });
        done.await.expect("written");
    }

    /// However the other bot's run ends, and also while it only waits.
    #[tokio::test]
    async fn a_card_is_asked_about_once_no_run_on_it_is_left() {
        for how in [
            RunStatus::Completed,
            RunStatus::Failed,
            RunStatus::Cancelled,
        ] {
            with(move |tx, card| {
                run_on(tx, "own", card, true)?;
                run_on(tx, "review", card, false)?;
                assert!(to_ask(tx.conn())?.is_empty(), "nothing has ended");
                ends(tx, "own", RunStatus::Completed)?;
                assert!(to_ask(tx.conn())?.is_empty(), "the review goes on");
                ends(tx, "review", RunStatus::Interrupted)?;
                assert!(to_ask(tx.conn())?.is_empty(), "it may be resumed");
                if how != RunStatus::Cancelled {
                    ends(tx, "review", RunStatus::Queued)?;
                    ends(tx, "review", RunStatus::Running)?;
                }
                ends(tx, "review", how)?;
                assert_eq!(to_ask(tx.conn())?, [card], "{how}");
                ask(tx, card)?;
                assert!(due(tx.conn())?.is_empty(), "it's asked");
                Ok(())
            })
            .await;
        }
    }

    #[tokio::test]
    async fn a_request_for_work_there_puts_it_off_until_its_closed() {
        with(|tx, card| {
            run_on(tx, "own", card, true)?;
            for place in ["all", "#1"] {
                let request = RunStartAsk::new("reviewer", "developer", place, 1, "m", "look");
                let channel = Some(place);
                let new = approvals::NewApproval {
                    ask: &Ask::RunStart(request),
                    run_id: None,
                    call_key: None,
                    requested_by: "developer",
                    channel,
                };
                approvals::ask(tx, new)?;
            }
            ends(tx, "own", RunStatus::Completed)?;
            assert!(to_ask(tx.conn())?.is_empty());
            approvals::close(tx, 2, Closed::Expired, "forge")?;
            assert_eq!(to_ask(tx.conn())?, [card], "the other is elsewhere");
            Ok(())
        })
        .await;
    }

    /// Work that starts there takes the ask away, and its end brings it back.
    #[tokio::test]
    async fn a_run_there_takes_the_ask_away_and_it_stays_due() {
        with(|tx, card| {
            run_on(tx, "own", card, true)?;
            ends(tx, "own", RunStatus::Completed)?;
            let first = ask(tx, card)?;
            run_on(tx, "review", card, false)?;
            let status = approvals::get(tx.conn(), first)?.map(|a| a.status);
            assert_eq!(status, Some(ApprovalStatus::Expired));
            ends(tx, "review", RunStatus::Failed)?;
            assert_eq!(to_ask(tx.conn())?, [card]);
            Ok(())
        })
        .await;
    }

    /// Your move answers for the card; a bot's doesn't, unless it's done.
    #[tokio::test]
    async fn only_your_move_or_done_ends_that_its_due() {
        with(|tx, card| {
            run_on(tx, "own", card, true)?;
            insert_run(tx, "r")?;
            ends(tx, "own", RunStatus::Completed)?;
            let version = |tx: &Tx<'_>| {
                Ok::<_, crate::StoreError>(get(tx.conn(), card)?.expect("it").version)
            };
            ask(tx, card)?;
            let v = version(tx)?;
            by_bot("lead", |by| cards::move_to(tx, card, v, Column::Review, by))?;
            assert!(approvals::open_done(tx.conn(), card)?.is_none());
            assert_eq!(to_ask(tx.conn())?, [card], "a bot moved it");

            ask(tx, card)?;
            let v = version(tx)?;
            cards::move_to(tx, card, v, Column::InProgress, By::You)?;
            assert!(to_ask(tx.conn())?.is_empty(), "you moved it");

            run_on(tx, "next", card, true)?;
            ends(tx, "next", RunStatus::Completed)?;
            let v = version(tx)?;
            cards::move_to(tx, card, v, Column::Review, By::You)?;
            assert_eq!(to_ask(tx.conn())?, [card], "you weren't asked yet");
            let v = version(tx)?;
            cards::move_to(tx, card, v, Column::Done, By::You)?;
            let v = version(tx)?;
            cards::move_to(tx, card, v, Column::Review, By::You)?;
            assert!(to_ask(tx.conn())?.is_empty(), "it was done");
            Ok(())
        })
        .await;
    }

    /// The lead works on a card without a bot, or another bot does what the
    /// card's own then fails at. Only a run that completed counts, and only
    /// after your no.
    #[tokio::test]
    async fn after_your_no_any_bots_work_makes_the_card_due() {
        with(|tx, card| {
            run_on(tx, "comment", card, false)?;
            ends(tx, "comment", RunStatus::Completed)?;
            assert!(to_ask(tx.conn())?.is_empty(), "nobody began its work");

            run_on(tx, "own", card, true)?;
            ends(tx, "own", RunStatus::Completed)?;
            ask(tx, card)?;
            approvals::not_done(tx, card, Caller::Mac)?;
            run_on(tx, "broke", card, false)?;
            ends(tx, "broke", RunStatus::Failed)?;
            assert!(to_ask(tx.conn())?.is_empty(), "it only failed");
            run_on(tx, "lead", card, false)?;
            run_on(tx, "again", card, true)?;
            ends(tx, "lead", RunStatus::Completed)?;
            assert!(to_ask(tx.conn())?.is_empty(), "its own run goes on");
            ends(tx, "again", RunStatus::Failed)?;
            assert_eq!(to_ask(tx.conn())?, [card]);
            Ok(())
        })
        .await;
    }

    /// What you said last counts, and a card that you put in Backlog or in
    /// Done has nobody to go on with it.
    #[tokio::test]
    async fn another_bots_work_asks_nothing_after_a_yes_or_in_backlog_or_done() {
        for to in [Column::InProgress, Column::Backlog, Column::Done] {
            with(move |tx, card| {
                run_on(tx, "own", card, true)?;
                ends(tx, "own", RunStatus::Completed)?;
                ask(tx, card)?;
                approvals::not_done(tx, card, Caller::Mac)?;
                if to == Column::InProgress {
                    let asked = ask(tx, card)?;
                    let yes = Resolution::yes_no(YesNo::Yes);
                    approvals::answer_from(tx, asked, &yes, Caller::Mac)?;
                } else {
                    moves(tx, card, to)?;
                }
                run_on(tx, "comment", card, false)?;
                ends(tx, "comment", RunStatus::Completed)?;
                assert!(due(tx.conn())?.is_empty(), "{to:?}");
                Ok(())
            })
            .await;
        }
    }

    /// What a yes covers is all that was done since your last no, whichever
    /// bot did it: also when that yes came to nothing.
    #[tokio::test]
    async fn the_work_is_every_run_since_you_said_it_isnt_done() {
        with(|tx, card| {
            let ids = |tx: &Tx<'_>| -> Result<Vec<String>> {
                let runs = work(tx.conn(), card)?.runs;
                Ok(runs.into_iter().map(|run| run.id).collect())
            };
            run_on(tx, "own", card, true)?;
            ends(tx, "own", RunStatus::Completed)?;
            ask(tx, card)?;
            // What you wrote starts the next run, in the same transaction.
            run_on(tx, "next", card, true)?;
            approvals::not_done(tx, card, Caller::Mac)?;
            assert!(to_ask(tx.conn())?.is_empty(), "you said what's missing");
            run_on(tx, "review", card, false)?;
            for id in ["next", "review"] {
                ends(tx, id, RunStatus::Completed)?;
            }
            assert_eq!(ids(tx)?, ["next", "review"]);
            not_due(tx, card)?;
            assert!(to_ask(tx.conn())?.is_empty(), "you said yes");
            again(tx, card)?;
            assert_eq!(to_ask(tx.conn())?, [card]);
            assert_eq!(ids(tx)?, ["next", "review"]);
            Ok(())
        })
        .await;
    }

    #[tokio::test]
    async fn a_yes_that_comes_to_nothing_leaves_a_card_in_done_alone() {
        with(|tx, card| {
            run_on(tx, "own", card, true)?;
            ends(tx, "own", RunStatus::Completed)?;
            let version = get(tx.conn(), card)?.expect("it").version;
            cards::move_to(tx, card, version, Column::Done, By::You)?;
            again(tx, card)?;
            assert!(due(tx.conn())?.is_empty());
            Ok(())
        })
        .await;
    }

    /// You put the card in Done while its work comes in. That answers for
    /// what was done only once it's in: until then a later yes brings it in
    /// too, so the next ask is about it.
    #[tokio::test]
    async fn done_answers_for_work_on_its_way_in_only_once_its_in() {
        let landing = Step::Landing {
            from: "m".into(),
            merge: "n".into(),
            checks: Vec::new(),
        };
        for (step, is_in) in [
            (landing.clone(), false),
            (landing, true),
            // This yes is taken back by the move.
            (Step::Merging { again: false }, false),
        ] {
            with(move |tx, card| {
                run_on(tx, "own", card, true)?;
                ends(tx, "own", RunStatus::Completed)?;
                branch_at(tx, card, "aaa")?;
                let turn = card_arrivals::agreed(tx, card, "/shop", "aaa", 1)?.turn;
                let turn = turn.expect("a turn");
                card_arrivals::at_step(tx, card, turn, &step)?.expect("its turn");
                moves(tx, card, Column::Done)?;
                if is_in {
                    let arrived = Arrived {
                        onto: "main".into(),
                        merge: Some("n".into()),
                        checks: Vec::new(),
                        folder: "/shop".into(),
                        files: YourFiles::Along,
                    };
                    card_arrivals::arrived(tx, card, arrived)?;
                } else {
                    card_arrivals::missed(tx, card, turn, Cause::Gone)?;
                }
                let closed = ColumnId::new("closed").expect("an id");
                moves(tx, card, Spot::new(Column::Done, Some(closed)))?;
                assert!(due(tx.conn())?.is_empty(), "{step:?}: it's in Done");
                moves(tx, card, Column::Ready)?;
                assert!(due(tx.conn())?.is_empty(), "{step:?}: nothing ended since");
                run_on(tx, "next", card, true)?;
                ends(tx, "next", RunStatus::Completed)?;
                assert_eq!(to_ask(tx.conn())?, [card]);
                let runs = work(tx.conn(), card)?.runs;
                let ids: Vec<_> = runs.iter().map(|run| run.id.as_str()).collect();
                let about: &[&str] = if is_in { &["next"] } else { &["own", "next"] };
                assert_eq!(ids, about, "{step:?}");
                Ok(())
            })
            .await;
        }
    }

    /// Done says nothing about work that's on the card's branch and nowhere
    /// else, however often you put the card there: your next yes brings it
    /// in, so the ask has to be about it.
    #[tokio::test]
    async fn done_answers_only_for_what_isnt_left_on_the_cards_branch() {
        type On = fn(&mut Tx<'_>, i64) -> Result<()>;
        let states: [(&str, bool, On); 7] = [
            ("no branch", true, |_, _| Ok(())),
            ("nothing on it", true, |tx, card| branch_at(tx, card, "m")),
            ("it's in", true, |tx, card| {
                branch_at(tx, card, "aaa")?;
                comes_in(tx, card, "aaa")
            }),
            ("it never came in", false, |tx, card| {
                branch_at(tx, card, "aaa")
            }),
            ("there's more since", false, |tx, card| {
                branch_at(tx, card, "bbb")?;
                comes_in(tx, card, "aaa")
            }),
            ("more is written", false, |tx, card| {
                branch_at(tx, card, "aaa")?;
                comes_in(tx, card, "aaa")?;
                let work = Unlanded {
                    sha: "bbb".into(),
                    parent: "aaa".into(),
                };
                card_copies::worked(tx, card, &Left::Written(work), None).map(drop)
            }),
            ("it can't be committed", false, |tx, card| {
                branch_at(tx, card, "m")?;
                let left = Left::Uncommitted("no".into());
                card_copies::worked(tx, card, &left, None).map(drop)
            }),
        ];
        for (name, is_answered, on) in states {
            with(move |tx, card| {
                run_on(tx, "own", card, true)?;
                ends(tx, "own", RunStatus::Completed)?;
                on(tx, card)?;
                for to in [Column::Done, Column::Ready, Column::Done, Column::Ready] {
                    moves(tx, card, to)?;
                    assert!(due(tx.conn())?.is_empty(), "{name}");
                    let counts = work(tx.conn(), card)?.runs.len();
                    assert_eq!(counts, usize::from(!is_answered), "{name}: {to:?}");
                }
                Ok(())
            })
            .await;
        }
    }

    /// The branch got more work as what you said yes to came in, and the
    /// card is in Done: that work isn't in.
    #[tokio::test]
    async fn work_that_comes_in_answers_for_no_more_than_that() {
        for (tip, counts) in [("aaa", 0), ("bbb", 1)] {
            with(move |tx, card| {
                run_on(tx, "own", card, true)?;
                ends(tx, "own", RunStatus::Completed)?;
                branch_at(tx, card, tip)?;
                moves(tx, card, Column::Done)?;
                comes_in(tx, card, "aaa")?;
                assert_eq!(work(tx.conn(), card)?.runs.len(), counts, "{tip}");
                Ok(())
            })
            .await;
        }
    }

    /// A review that was stopped had only said what it would do.
    #[tokio::test]
    async fn the_report_is_of_a_run_that_completed_if_one_did() {
        with(|tx, card| {
            let report = |tx: &Tx<'_>| -> Result<Option<String>> {
                let said = work(tx.conn(), card)?.report(tx.conn())?;
                Ok(said.map(|message| message.text))
            };
            run_on(tx, "stopped", card, false)?;
            says(tx, "stopped", card, "I'll read it first.")?;
            ends(tx, "stopped", RunStatus::Cancelled)?;
            assert_eq!(report(tx)?.as_deref(), Some("I'll read it first."));
            run_on(tx, "own", card, true)?;
            says(tx, "own", card, "Exported.")?;
            ends(tx, "own", RunStatus::Completed)?;
            run_on(tx, "failed", card, false)?;
            says(tx, "failed", card, "I'll look.")?;
            ends(tx, "failed", RunStatus::Failed)?;
            assert_eq!(report(tx)?.as_deref(), Some("Exported."));
            Ok(())
        })
        .await;
    }
}
