//! A card's work coming in, as clients see it: what came of it, which is on
//! the card's messages and in its ask; and `card.take_back`, which ends a
//! yes that isn't through (spec §10.1).

use super::{Failure, admitting, board, host, stored, waits_for_you, wire};
use crate::board::{Again, Starter};
use crate::copies::{left, outlook};
use crate::daemon::Daemon;
use crate::redaction;
use forge_core::arrival::{Arrived, Cause, Missed, News, YourFiles};
use forge_core::run::RunStatus;
use forge_proto::{CardComing, CardInfo, CardNews, CardParams, ComingNow, DidntComeIn, NotInWhy};
use forge_store::card_arrivals::{self, Arrival, Step};
use forge_store::{Connection, StoreError, card_copies};
use std::path::Path;
use std::sync::Arc;

/// Take back your yes to a card whose work isn't in yet: nothing of it
/// comes in, and you're asked again.
pub async fn take_back(daemon: &Arc<Daemon>, p: CardParams) -> Result<CardInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let starter = Starter::new(daemon, &host, secrets).map_err(Failure::conflict)?;
    let card = stored(p.number);
    let taken = host
        .write(daemon.now_ms(), move |tx| {
            let Some(was) = card_arrivals::take_back(tx, card)? else {
                return Ok(false);
            };
            starter.ask_again(tx, &was, Again::TakenBack).map(|_| true)
        })
        .await?;
    if !taken {
        return Err(Failure::conflict(format!(
            "there's no yes to take back: card #{} isn't coming in, or is all but in",
            p.number
        )));
    }
    daemon.arriving.wake();
    board::shown(daemon, &host, card).await
}

/// How far the work of `arrival` is on its way in, among all that's
/// `coming`. What becomes of your files is said later ([`with_files`]).
pub(super) fn coming_info(
    conn: &Connection,
    coming: &[Arrival],
    arrival: &Arrival,
) -> Result<Option<CardComing>, StoreError> {
    let Some(copy) = card_copies::of_card(conn, arrival.card)? else {
        return Ok(None);
    };
    let before = coming
        .iter()
        .take_while(|other| other.card != arrival.card)
        .filter(|other| other.repository == arrival.repository)
        .last();
    let now = match (&arrival.step, before) {
        (_, Some(before)) => ComingNow::After(wire(before.card)),
        (Step::Checking { command, .. }, None) => ComingNow::Checking(command.clone()),
        (Step::Merging { again: true }, None) => ComingNow::Merging { again: true },
        (_, None) => {
            let there = left::working_in(conn, &copy)?;
            let asks = |run: &&forge_store::runs::Run| {
                run.status == RunStatus::Waiting && run.wait_reason.is_some_and(waits_for_you)
            };
            let asking: Vec<_> = there.iter().filter(asks).collect();
            let asks = !asking.is_empty();
            let named = if asks { asking } else { there.iter().collect() };
            let mut bots: Vec<String> = Vec::new();
            for run in named {
                if !bots.contains(&run.bot) {
                    bots.push(run.bot.clone());
                }
            }
            if bots.is_empty() {
                ComingNow::Merging { again: false }
            } else {
                ComingNow::Once { bots, asks }
            }
        }
    };
    Ok(Some(CardComing {
        onto: copy.onto,
        folder: arrival.repository.clone(),
        files: forge_proto::YourFiles::Along,
        now,
    }))
}

/// Say of each card that comes in what becomes of the files in your
/// checkout, as it is now.
pub(super) async fn with_files(daemon: &Daemon, cards: &mut [CardInfo]) {
    for coming in cards.iter_mut().filter_map(|card| card.coming.as_mut()) {
        let folder = Path::new(&coming.folder);
        coming.files = your_files(&outlook::yours(daemon, folder, &coming.onto).await);
    }
}

pub(super) fn your_files(files: &YourFiles) -> forge_proto::YourFiles {
    match files {
        YourFiles::Along => forge_proto::YourFiles::Along,
        YourFiles::OnBranch(branch) => forge_proto::YourFiles::OnBranch(branch.clone()),
        YourFiles::OnNone => forge_proto::YourFiles::OnNone,
        YourFiles::Behind(why) => forge_proto::YourFiles::Behind(why.clone()),
    }
}

pub(super) fn news(news: News) -> CardNews {
    match news {
        News::CameIn(Arrived {
            onto,
            merge,
            checks,
            folder,
            files,
        }) => CardNews::CameIn(forge_proto::CameIn {
            onto,
            merge,
            checks,
            folder,
            files: your_files(&files),
        }),
        News::DidntComeIn {
            onto,
            why,
            at_ms,
            again,
        } => CardNews::DidntComeIn(DidntComeIn {
            onto,
            why: not_in(why),
            at_ms,
            again,
        }),
        News::NotCommitted { why } => CardNews::NotCommitted { why },
    }
}

/// Why the work of a card didn't come into `onto` the last time.
pub(super) fn missed(missed: &Missed, onto: &str) -> DidntComeIn {
    DidntComeIn {
        onto: onto.into(),
        why: not_in(missed.cause.clone()),
        at_ms: missed.at_ms,
        again: missed.is_twice(),
    }
}

fn not_in(cause: Cause) -> NotInWhy {
    match cause {
        // The commit it conflicts with is Forge's to know.
        Cause::Conflicts { files, .. } => NotInWhy::Conflicts { files },
        Cause::Check {
            command,
            ran_out_ms,
            printed,
        } => NotInWhy::Check {
            command,
            ran_out_ms,
            printed,
        },
        Cause::InTheWay { files } => NotInWhy::InTheWay { files },
        Cause::Gone => NotInWhy::Gone,
        Cause::Unlinked => NotInWhy::Unlinked,
        Cause::Other(trouble) => NotInWhy::Other(forge_proto::Trouble {
            said: trouble.said,
            to_do: trouble.to_do,
            printed: trouble.printed,
            moved: trouble.moved,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::arrival::{Clash, Trouble, Unmarked};

    /// A client reads the news of a message from its event in the store and
    /// from `channel.history`: the two are the same to it.
    #[test]
    fn a_client_reads_the_same_news_from_the_event_as_from_the_history() {
        let causes = [
            Cause::Conflicts {
                files: vec!["a".into()],
                with: "aaa".into(),
                unmarked: vec![Unmarked {
                    path: "a".into(),
                    clash: Clash::BothChanged,
                }],
            },
            Cause::Check {
                command: "cargo test".into(),
                ran_out_ms: Some(5),
                printed: "x".into(),
            },
            Cause::InTheWay {
                files: vec!["a".into()],
            },
            Cause::Gone,
            Cause::Unlinked,
            Cause::Other(Trouble {
                said: "Git refused to merge it".into(),
                to_do: Some("x".into()),
                printed: Some("y".into()),
                moved: true,
            }),
        ];
        let not_in = causes.map(|why| News::DidntComeIn {
            onto: "main".into(),
            why,
            at_ms: 7,
            again: true,
        });
        let files = [
            YourFiles::Along,
            YourFiles::OnBranch("fix".into()),
            YourFiles::OnNone,
            YourFiles::Behind("x".into()),
        ];
        let came_in = files.map(|files| {
            News::CameIn(Arrived {
                onto: "main".into(),
                merge: Some("aaa".into()),
                checks: vec!["cargo test".into()],
                folder: "/shop".into(),
                files,
            })
        });
        let not_committed = News::NotCommitted { why: "x".into() };
        for told in not_in.into_iter().chain(came_in).chain([not_committed]) {
            let event = serde_json::to_value(&told).expect("JSON");
            let read: CardNews = serde_json::from_value(event).expect("a client reads it");
            assert_eq!(read, news(told));
        }
    }
}
