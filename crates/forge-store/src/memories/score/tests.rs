//! Each row of the table in ADR 67, point 14, and what it leads to.

use super::*;
use crate::memories::tests::{by_bot, change, learned, told};
use crate::memories::{Beside, NewMemory, get, of_bot, save};
use crate::testing::{insert_run, store};
use Verdict::{Held, Wrong};
use forge_core::memory::score::Source;
use forge_core::run::RunMode;

/// The run `id` of qa's in `project`, for `card` if it's for one.
fn qas_run(tx: &mut Tx<'_>, id: &str, project: &str, card: Option<i64>) -> Result<()> {
    insert_run(tx, id)?;
    let sql = "UPDATE runs SET bot = 'qa', project = ?2, card = ?3 WHERE id = ?1";
    tx.conn().execute(sql, params![id, project, card])?;
    Ok(())
}

/// What qa says of `id` in a new run for `card` in `project`.
fn on_card(tx: &mut Tx<'_>, id: i64, project: &str, card: i64, said: Verdict) -> Result<Came> {
    let run = format!("{project} {card} {id} {said:?}");
    qas_run(tx, &run, project, Some(card))?;
    Ok(judge(tx, "qa", id, &run, said)?.expect("judged"))
}

fn score_of(tx: &Tx<'_>, id: i64) -> Result<i64> {
    Ok(of_bot(tx.conn(), "qa", id)?.expect("its row").score)
}

fn how(tx: &Tx<'_>, id: i64) -> Result<Option<How>> {
    let gone = of_bot(tx.conn(), "qa", id)?.expect("its row").gone;
    Ok(gone.map(|gone| gone.how))
}

/// Saves in a new run of `project` that says the same as memory `id`.
fn the_same(tx: &mut Tx<'_>, project: &str, id: i64) -> Result<Memory> {
    let run = format!("{project} says {id} too");
    qas_run(tx, &run, project, None)?;
    let new = NewMemory {
        run: &run,
        beside: Some(Beside::SameAs(id)),
        ..by_bot("qa", "The same.", &[])
    };
    Ok(save(tx, new)?.expect("saved"))
}

#[tokio::test]
async fn one_starts_at_50_at_70_if_you_told_it_and_at_40_if_its_marked() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        qas_run(tx, "clean", "shop", None)?;
        qas_run(tx, "marked", "shop", None)?;
        runs::taint(tx, "marked", "a page")?;
        for (run, source, starts) in [
            ("clean", Source::Learned, 50),
            ("clean", Source::You, 70),
            ("marked", Source::Learned, 40),
            ("marked", Source::You, 40),
        ] {
            let new = NewMemory {
                run,
                source,
                ..by_bot("qa", "A note.", &[])
            };
            let saved = save(tx, new)?.expect("saved");
            assert_eq!(saved.score, starts, "{run} {source:?}");
        }
        Ok(())
    });
    tried.await.unwrap();
}

/// However many runs work on the card, or are asked on it. The one it was
/// learned on has had its say.
#[tokio::test]
async fn one_that_held_gains_10_once_for_each_card() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        qas_run(tx, "learns", "shop", Some(3))?;
        let new = NewMemory {
            run: "learns",
            ..by_bot("qa", "Seed it.", &[])
        };
        let id = save(tx, new)?.expect("saved").id;
        assert_eq!(on_card(tx, id, "shop", 3, Held)?, Came::Already);
        assert_eq!(score_of(tx, id)?, 50);

        assert_eq!(on_card(tx, id, "shop", 7, Held)?, Came::Scored);
        for (run, card, channel) in [("again", Some(7), "shop"), ("asked", None, "#7")] {
            qas_run(tx, run, "shop", card)?;
            let sql = "UPDATE runs SET channel = ?2 WHERE id = ?1";
            tx.conn().execute(sql, [run, channel])?;
            let said = judge(tx, "qa", id, run, Held)?;
            assert_eq!(said, Ok(Came::Already), "{run}");
        }
        assert_eq!(score_of(tx, id)?, 60);

        // Runs that are for no card count one by one.
        for run in ["one", "two"] {
            qas_run(tx, run, "shop", None)?;
            assert_eq!(judge(tx, "qa", id, run, Held)?, Ok(Came::Scored));
            assert_eq!(judge(tx, "qa", id, run, Held)?, Ok(Came::Already));
        }
        assert_eq!(score_of(tx, id)?, 80);
        for card in [8, 9] {
            on_card(tx, id, "shop", card, Held)?;
        }
        assert_eq!(score_of(tx, id)?, 90, "no more");
        Ok(())
    });
    tried.await.unwrap();
}

#[tokio::test]
async fn one_that_was_wrong_loses_20_once_a_run_and_goes_under_30() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        let id = learned(tx, "shop", "Seed it.")?;
        qas_run(tx, "r", "shop", None)?;
        assert_eq!(judge(tx, "qa", id, "r", Wrong)?, Ok(Came::Scored));
        assert_eq!(judge(tx, "qa", id, "r", Wrong)?, Ok(Came::Already));
        assert_eq!((score_of(tx, id)?, how(tx, id)?), (30, None));

        assert_eq!(on_card(tx, id, "shop", 7, Wrong)?, Came::Dropped);
        let gone = of_bot(tx.conn(), "qa", id)?.expect("its row").gone;
        let gone = gone.expect("gone");
        assert_eq!((gone.how, gone.card), (How::Dropped, Some(7)));
        assert_eq!(gone.why.as_deref(), Some("it was wrong"));
        assert_eq!(judge(tx, "qa", id, "r", Held)?, Err(Refused::Missing));
        Ok(())
    });
    tried.await.unwrap();
}

/// However many cards say so. The weekly loss still lets it go.
#[tokio::test]
async fn a_general_one_thats_wrong_stops_at_30_and_only_fades_from_there() {
    let (_dir, store) = store().await;
    let judged = store.write(0, |tx| {
        let id = told(tx, "Say what you ran.")?;
        for (card, scores) in [(1, 50), (2, 30), (3, 30), (4, 30)] {
            assert_eq!(on_card(tx, id, "shop", card, Wrong)?, Came::Scored);
            assert_eq!(score_of(tx, id)?, scores, "card {card}");
        }
        assert_eq!(how(tx, id)?, None);
        Ok(id)
    });
    let (id, _) = judged.await.unwrap();
    works(&store, "shop", DAY, RunMode::Interactive).await;
    let faded = store.write(7 * DAY, move |tx| {
        assert_eq!(weigh(tx)?, 1);
        how(tx, id)
    });
    assert_eq!(faded.await.unwrap().0, Some(How::Faded));
}

/// The numbers ADR 67 counts with: four more cards, once both have held by
/// saying the same.
#[tokio::test]
async fn two_of_two_projects_that_say_the_same_become_one_at_an_average_of_80() {
    let (_dir, store) = store().await;
    let ((), events) = store
        .write(10, |tx| {
            let shops = learned(tx, "shop", "The older.")?;
            let webs = the_same(tx, "web", shops)?.id;
            assert_eq!((score_of(tx, shops)?, score_of(tx, webs)?), (60, 60));
            assert_eq!(on_card(tx, shops, "shop", 1, Held)?, Came::Scored);
            assert_eq!(on_card(tx, shops, "shop", 2, Held)?, Came::Scored);
            assert_eq!(on_card(tx, webs, "web", 3, Held)?, Came::Scored);
            // As good as each other, the newer stays.
            assert_eq!(on_card(tx, webs, "web", 4, Held)?, Came::General(webs));

            let one = get(tx.conn(), webs)?.expect("it stands");
            assert_eq!((&one.whose, one.score), (&Whose::EveryProject, 80));
            let gone = of_bot(tx.conn(), "qa", shops)?.expect("read").gone;
            let gone = gone.expect("gone");
            assert_eq!((gone.how, gone.replaced_by), (How::Replaced, Some(webs)));
            assert_eq!(gone.card, Some(4));
            let went = gone::lately(tx.conn(), "qa", 10)?;
            assert_eq!(went[0].now.as_deref(), Some("The same."));
            // From here on any project's run judges it.
            assert_eq!(on_card(tx, webs, "app", 5, Held)?, Came::Scored);
            Ok(())
        })
        .await
        .unwrap();
    let gone = events.iter().filter(|e| e.kind == "memory.deleted");
    assert_eq!(gone.count(), 1);
}

/// The other may stay, and it may be there as the new one is saved.
#[tokio::test]
async fn one_thats_saved_may_become_one_with_the_other_at_once() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        let shops = learned(tx, "shop", "The older.")?;
        change(tx, shops, "score = 90")?;
        qas_run(tx, "told", "web", None)?;
        let new = NewMemory {
            run: "told",
            source: Source::You,
            beside: Some(Beside::SameAs(shops)),
            ..by_bot("qa", "The newer.", &[])
        };
        let saved = save(tx, new)?.expect("saved");
        let gone = saved.gone.expect("the other stays");
        assert_eq!(gone.replaced_by, Some(shops));
        let one = get(tx.conn(), shops)?.expect("it stands");
        assert_eq!((one.whose, one.score), (Whose::EveryProject, 85));
        Ok(())
    });
    tried.await.unwrap();
}

/// Without its bot's word that they're the same, or in one project, two
/// good ones are two.
#[tokio::test]
async fn only_two_that_the_bot_said_are_the_same_become_one() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        let shops = learned(tx, "shop", "Seed it.")?;
        let webs = learned(tx, "web", "Seed it.")?;
        change(tx, webs, "score = 90")?;
        for card in 1..=4 {
            assert_eq!(on_card(tx, shops, "shop", card, Held)?, Came::Scored);
        }
        let here = learned(tx, "shop", "Seed it too.")?;
        change(tx, here, &format!("score = 90, same_as = {shops}"))?;
        assert_eq!(on_card(tx, shops, "shop", 5, Held)?, Came::Scored);
        for (id, project) in [(shops, "shop"), (webs, "web"), (here, "shop")] {
            let stands = get(tx.conn(), id)?.expect("it stands");
            assert_eq!(stands.whose, Whose::Project(project.into()));
        }
        Ok(())
    });
    tried.await.unwrap();
}

/// ADR 67, point 18: not by itself either, whichever of the two is marked.
#[tokio::test]
async fn a_marked_one_never_becomes_general_by_its_score() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        for (n, marked) in [[true, false], [false, true], [true, true]]
            .into_iter()
            .enumerate()
        {
            let shops = learned(tx, "shop", &format!("Note {n}."))?;
            let webs = the_same(tx, "web", shops)?.id;
            for (id, marked) in [(shops, marked[0]), (webs, marked[1])] {
                change(tx, id, &format!("score = 90, tainted = {marked}"))?;
            }
            let card = 10 * i64::try_from(n).expect("few");
            assert_eq!(on_card(tx, shops, "shop", card, Held)?, Came::Scored);
            assert_eq!(on_card(tx, webs, "web", card + 1, Held)?, Came::Scored);
            for id in [shops, webs] {
                let stands = get(tx.conn(), id)?.expect("it stands");
                assert_ne!(stands.whose, Whose::EveryProject, "{marked:?}");
            }
        }
        Ok(())
    });
    tried.await.unwrap();
}

/// ADR 67, point 18: neither by what it says of one, nor by saving one that
/// says the same.
#[tokio::test]
async fn a_marked_run_scores_marked_ones_only() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        let clean = learned(tx, "shop", "Mine.")?;
        let marked = learned(tx, "shop", "From a page.")?;
        change(tx, marked, "tainted = 1")?;
        for (run, project) in [("page", "shop"), ("elsewhere", "web")] {
            qas_run(tx, run, project, None)?;
            runs::taint(tx, run, "a page")?;
        }
        for said in [Held, Wrong] {
            let refused = judge(tx, "qa", clean, "page", said)?;
            assert_eq!(refused, Err(Refused::Unmarked), "{said:?}");
            assert_eq!(judge(tx, "qa", marked, "page", said)?, Ok(Came::Scored));
        }
        assert_eq!(score_of(tx, marked)?, 40, "50, and 10 more, and 20 less");
        let same = NewMemory {
            run: "elsewhere",
            beside: Some(Beside::SameAs(clean)),
            ..by_bot("qa", "The page says so too.", &[])
        };
        assert_eq!(save(tx, same)?.expect("saved").score, 40);
        assert_eq!(score_of(tx, clean)?, 50);
        let judged: i64 = tx.conn().query_row(
            "SELECT COUNT(*) FROM memory_judged WHERE memory = ?1 AND run_id != 'shop: Mine.'",
            [clean],
            |r| r.get(0),
        )?;
        assert_eq!(judged, 0);
        Ok(())
    });
    tried.await.unwrap();
}

/// What a card in one project found says nothing of another's, nor of
/// another bot's.
#[tokio::test]
async fn a_run_judges_no_other_projects_or_bots() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        let shops = learned(tx, "shop", "Seed it.")?;
        let general = told(tx, "Say what you ran.")?;
        qas_run(tx, "web", "web", None)?;
        for said in [Held, Wrong] {
            let refused = judge(tx, "qa", shops, "web", said)?;
            assert_eq!(refused, Err(Refused::Elsewhere));
            let missing = judge(tx, "developer", shops, "web", said)?;
            assert_eq!(missing, Err(Refused::Missing));
        }
        assert_eq!(score_of(tx, shops)?, 50);
        assert_eq!(judge(tx, "qa", general, "web", Held)?, Ok(Came::Scored));
        assert_eq!(score_of(tx, general)?, 80);
        Ok(())
    });
    tried.await.unwrap();
}

#[tokio::test]
async fn one_of_no_known_project_is_that_of_the_first_run_it_held_in() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        let id = learned(tx, "shop", "Seed it.")?;
        change(tx, id, "project = NULL")?;
        let whose = |tx: &Tx<'_>| get(tx.conn(), id).map(|m| m.expect("it stands").whose);
        on_card(tx, id, "app", 1, Wrong)?;
        assert_eq!(whose(tx)?, Whose::NotKnown, "it didn't hold there");
        on_card(tx, id, "web", 2, Held)?;
        assert_eq!(whose(tx)?, Whose::Project("web".into()));
        qas_run(tx, "r", "app", None)?;
        let elsewhere = judge(tx, "qa", id, "r", Held)?;
        assert_eq!(elsewhere, Err(Refused::Elsewhere));
        Ok(())
    });
    tried.await.unwrap();
}

const DAY: i64 = 24 * 60 * 60 * 1000;

/// qa works in `project` at `at`, in a run of `mode` made then.
async fn works(store: &crate::Store, project: &'static str, at: i64, mode: RunMode) {
    let worked = store.write(at, move |tx| {
        let id = format!("{project} at {at}");
        qas_run(tx, &id, project, None)?;
        tx.conn().execute(
            "UPDATE runs SET mode = ?2 WHERE id = ?1",
            [id.as_str(), mode.as_str()],
        )?;
        tx.conn().execute(
            "INSERT INTO run_steps (run_id, n, kind, status, started_at)
             VALUES (?1, 1, 'model_call', 'finished', ?2)",
            params![id, at],
        )?;
        runs::set_status(tx, &id, forge_core::run::RunStatus::Cancelled, None, None)
    });
    worked.await.unwrap();
}

/// The scores after Forge's look at `at`.
async fn weighed(store: &crate::Store, at: i64, ids: &'static [i64]) -> Vec<i64> {
    let looked = store.write(at, |tx| {
        weigh(tx)?;
        ids.iter().map(|id| score_of(tx, *id)).collect()
    });
    looked.await.unwrap().0
}

/// One of shop's, one of web's, one for every project and one whose project
/// isn't known, saved at 0.
async fn four(store: &crate::Store) {
    let kept = store.write(0, |tx| {
        assert_eq!(learned(tx, "shop", "Of shop.")?, 1);
        assert_eq!(learned(tx, "web", "Of web.")?, 2);
        assert_eq!(told(tx, "For all.")?, 3);
        assert_eq!(learned(tx, "shop", "Of before.")?, 4);
        change(tx, 4, "project = NULL")
    });
    kept.await.unwrap();
}
const FOUR: &[i64] = &[1, 2, 3, 4];

/// A project that rests loses nothing.
#[tokio::test]
async fn a_week_of_its_bots_work_costs_2_and_a_week_of_rest_nothing() {
    let (_dir, store) = store().await;
    four(&store).await;
    works(&store, "shop", 2 * DAY, RunMode::Interactive).await;
    assert_eq!(weighed(&store, 6 * DAY, FOUR).await, [50, 50, 70, 50]);
    assert_eq!(weighed(&store, 7 * DAY, FOUR).await, [48, 50, 68, 48]);
    assert_eq!(weighed(&store, 7 * DAY + 1, FOUR).await, [48, 50, 68, 48]);

    // Nobody works for a year, then in web, and only answers in shop.
    works(&store, "web", 367 * DAY, RunMode::Automated).await;
    for mode in [RunMode::Question, RunMode::RollCall] {
        let at = 367 * DAY + i64::from(mode == RunMode::RollCall);
        works(&store, "shop", at, mode).await;
    }
    assert_eq!(weighed(&store, 372 * DAY, FOUR).await, [48, 48, 66, 46]);
}

/// It can't say that an unmarked memory held.
#[tokio::test]
async fn a_week_of_marked_runs_alone_costs_nothing() {
    let (_dir, store) = store().await;
    four(&store).await;
    works(&store, "shop", DAY, RunMode::Interactive).await;
    let marked = store.write(DAY, |tx| {
        runs::taint(tx, &format!("shop at {DAY}"), "a page")
    });
    marked.await.unwrap();
    assert_eq!(weighed(&store, 7 * DAY, FOUR).await, [50, 50, 70, 50]);

    // One that read nothing from outside makes it a week of work.
    works(&store, "shop", 8 * DAY, RunMode::Interactive).await;
    let marked = store.write(8 * DAY, |tx| {
        runs::taint(tx, &format!("shop at {}", 8 * DAY), "a page")
    });
    marked.await.unwrap();
    works(&store, "shop", 9 * DAY, RunMode::Interactive).await;
    assert_eq!(weighed(&store, 14 * DAY, FOUR).await, [48, 50, 68, 48]);
}

#[tokio::test]
async fn a_week_in_which_one_fitted_a_request_or_held_costs_nothing() {
    let (_dir, store) = store().await;
    four(&store).await;
    works(&store, "shop", DAY, RunMode::Interactive).await;
    let used = store.write(2 * DAY, |tx| crate::memories::used(tx, &[1]));
    used.await.unwrap();
    let held = store.write(3 * DAY, |tx| on_card(tx, 3, "shop", 1, Held));
    held.await.unwrap();
    assert_eq!(weighed(&store, 7 * DAY, FOUR).await, [50, 50, 80, 48]);
    // The next week is another.
    works(&store, "shop", 8 * DAY, RunMode::Interactive).await;
    assert_eq!(weighed(&store, 14 * DAY, FOUR).await, [48, 50, 78, 46]);
}

/// Each of the weeks that ended while forged was stopped is looked at.
#[tokio::test]
async fn one_that_nobody_needs_for_long_goes() {
    let (_dir, store) = store().await;
    four(&store).await;
    for week in 0..10 {
        works(&store, "shop", week * 7 * DAY + DAY, RunMode::Interactive).await;
    }
    assert_eq!(weighed(&store, 70 * DAY, FOUR).await, [30, 50, 50, 30]);
    works(&store, "shop", 71 * DAY, RunMode::Interactive).await;
    assert_eq!(weighed(&store, 77 * DAY, FOUR).await, [28, 50, 48, 28]);
    let ways = store.read(|c| {
        let went = gone::lately(c, "qa", 77 * DAY)?;
        let each = went
            .into_iter()
            .map(|w| (w.memory.id, w.gone.how, w.gone.run));
        Ok(each.collect::<Vec<_>>())
    });
    let faded = [(4, How::Faded, None), (1, How::Faded, None)];
    assert_eq!(ways.await.unwrap(), faded);
}
