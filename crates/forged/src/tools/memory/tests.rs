use super::find::{FindMemoriesArgs, find};
use super::judge::{self, JudgeMemoriesArgs};
use super::*;
use crate::testing::{FACTORY, new_run};
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_store::{Store, projects, snapshots};

const VALUE: &str = "hunter2-very-secret";

fn secrets() -> Redactor {
    Redactor::new([VALUE.to_string()])
}

/// A store with four runs of developer: `told`, which your message started,
/// `card`, which nobody told anything, and `told-marked` and `marked`, the
/// same after reading a page.
async fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("a folder");
    let store = Store::open(&dir.path().join("forge.db")).expect("a store");
    let made = store.write(1, |tx| {
        snapshots::put(tx, "snap", "{}")?;
        forge_store::channels::ensure(tx, "all", "factory")?;
        let project = Slug::new(FACTORY).expect("a slug");
        projects::settle(tx, &project, None, &projects::Before::default())?;
        for (id, yours) in [
            ("told", true),
            ("card", false),
            ("told-marked", true),
            ("marked", false),
        ] {
            let new = runs::NewRun {
                authorization: Authorization::YouConfirmed,
                ..new_run(id, "developer", "all")
            };
            runs::insert(tx, new)?;
            if yours {
                asked_by_you(tx, id)?;
            }
        }
        runs::taint(tx, "told-marked", "a page")?;
        runs::taint(tx, "marked", "a page")
    });
    made.await.expect("made");
    (dir, store)
}

/// Makes a message you typed the one that started `run`.
fn asked_by_you(tx: &mut Tx<'_>, run: &str) -> Result<(), StoreError> {
    let sql = "INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at)
         VALUES (?1, 'all', 'you', 'you', 'you', '@developer', 1)";
    tx.conn().execute(sql, [format!("to {run}")])?;
    let sql = "UPDATE runs SET trigger_message = 'to ' || id WHERE id = ?1";
    tx.conn().execute(sql, [run])?;
    Ok(())
}

fn args(text: &str) -> SaveMemoryArgs {
    SaveMemoryArgs {
        text: text.into(),
        why: "it failed".into(),
        ..SaveMemoryArgs::default()
    }
}

fn by(run: &str) -> Keeper {
    Keeper {
        bot: "developer".into(),
        run_id: run.into(),
    }
}

/// Check a memory and save it, as a call does.
fn call(tx: &mut Tx<'_>, run: &str, args: &SaveMemoryArgs) -> (String, bool) {
    let checked = save(tx.conn(), args, by(run), &secrets()).expect("read");
    assert_eq!(checked.taints, Vec::<String>::new());
    match checked.write {
        Some(Write::Memory(m)) => put(tx, &m).expect("written"),
        other => {
            assert_eq!(other, None);
            (checked.text, checked.ok)
        }
    }
}

fn dropping(tx: &mut Tx<'_>, run: &str, number: i64, why: &str) -> (String, bool) {
    let args = DropMemoryArgs {
        number,
        why: why.into(),
    };
    match drop_one(&args, by(run), &secrets()).write {
        Some(Write::DropMemory(m)) => put_drop(tx, &m).expect("written"),
        other => panic!("{other:?}"),
    }
}

fn judging(tx: &mut Tx<'_>, run: &str, held: &[i64], wrong: &[i64]) -> (String, bool) {
    let args = JudgeMemoriesArgs {
        held: held.into(),
        wrong: wrong.into(),
    };
    let checked = judge::judge(args, by(run));
    match checked.write {
        Some(Write::JudgeMemories(m)) => judge::put(tx, &m).expect("written"),
        other => {
            assert_eq!(other, None);
            (checked.text, checked.ok)
        }
    }
}

fn score_of(tx: &Tx<'_>, id: i64) -> i64 {
    let found = memories::get(tx.conn(), id).expect("read");
    found.expect("a memory").score
}

fn numbered(tx: &Tx<'_>, bot: &str, number: i64) -> Outcome {
    let args = FindMemoriesArgs {
        words: None,
        number: Some(number),
    };
    find(tx.conn(), bot, &args, &secrets()).expect("read")
}

fn worded(tx: &Tx<'_>, words: &str) -> Outcome {
    let args = FindMemoriesArgs {
        words: Some(words.into()),
        number: None,
    };
    find(tx.conn(), "developer", &args, &secrets()).expect("read")
}

/// Makes memory `id` the project `shop`'s.
fn of_shop(tx: &Tx<'_>, id: i64) {
    let sql = "UPDATE memories SET project = 'shop' WHERE id = ?1";
    tx.conn().execute(sql, [id]).expect("moved");
}

#[tokio::test]
async fn a_memory_with_a_secret_or_hidden_text_is_never_saved() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        let tagged = |tag: &str| SaveMemoryArgs {
            tags: vec![tag.into()],
            ..args("ok")
        };
        let because = |why: &str| SaveMemoryArgs {
            why: why.into(),
            ..args("ok")
        };
        for (a, why) in [
            (args(&format!("the key is {VALUE}")), "looks like a secret"),
            (tagged(VALUE), "looks like a secret"),
            (because(&format!("it was {VALUE}")), "looks like a secret"),
            (args("a\u{202E}b"), "U+202E"),
            (because("a\u{202E}b"), "U+202E"),
            (args(""), "the memory is empty"),
            (because(" "), "the reason is empty"),
            (tagged("two words"), "isn't a tag"),
        ] {
            let (said, ok) = call(tx, "told", &a);
            assert!(!ok && said.starts_with("Nothing was saved: "), "{said}");
            assert!(said.contains(why), "{why}: {said}");
        }
        let args = DropMemoryArgs {
            number: 1,
            why: VALUE.into(),
        };
        let refused = drop_one(&args, by("told"), &secrets());
        assert_eq!(refused.write, None);
        assert!(refused.text.contains("looks like a secret"), "{refused:?}");
        assert_eq!(memories::count(tx.conn(), "developer")?, 0);
        Ok(())
    });
    tried.await.expect("tried");
}

/// ADR 67, point 11.
#[tokio::test]
async fn one_like_another_is_saved_once_its_bot_says_what_it_is_to_it() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        let (said, ok) = call(tx, "card", &args("The tests need Postgres."));
        assert_eq!((&*said, ok), ("Saved as memory 1.", true));
        let like = args("The tests need Postgres 16.");
        let (said, ok) = call(tx, "card", &like);
        assert!(!ok && said.starts_with("Nothing was saved yet: "), "{said}");
        let shown = "Memory 1 (saved by you in run #2, from test-factory):\n<memory>\nThe tests \
                     need Postgres.\n</memory>";
        assert!(said.contains(shown), "{said}");
        for way in ["`replaces`", "`same_as`", "`new`"] {
            assert!(said.contains(way), "{way}: {said}");
        }

        let new = SaveMemoryArgs {
            new: true,
            ..like.clone()
        };
        assert_eq!(call(tx, "card", &new).0, "Saved as memory 2.");
        let instead = SaveMemoryArgs {
            replaces: Some(1),
            ..like.clone()
        };
        let (said, _) = call(tx, "card", &instead);
        assert_eq!(said, "Saved as memory 3, in place of memory 1.");
        let same = SaveMemoryArgs {
            same_as: Some(3),
            ..like.clone()
        };
        let (said, ok) = call(tx, "card", &same);
        let already = "Nothing new was saved: memory 3 says it already.";
        assert_eq!((&*said, ok), (already, true));
        let both = SaveMemoryArgs {
            new: true,
            ..same.clone()
        };
        let (said, ok) = call(tx, "card", &both);
        assert!(!ok && said.contains("not more"), "{said}");
        assert_eq!(memories::count(tx.conn(), "developer")?, 2);
        Ok(())
    });
    tried.await.expect("tried");
}

/// Its words could be somebody else's, and nothing asked for them.
#[tokio::test]
async fn a_marked_one_thats_alike_is_told_by_its_number() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "marked", &args("Tests need the zebra."));
        let (said, ok) = call(tx, "card", &args("Tests need Postgres."));
        assert!(
            !ok && said.contains("Memory 1 (saved by you in run #4"),
            "{said}"
        );
        assert!(!said.contains("zebra"), "{said}");
        Ok(())
    });
    tried.await.expect("tried");
}

/// Both stand, linked; and so they do if the other is marked, as what you
/// say in a clean run is how a mark is left behind (ADR 67, point 20).
#[tokio::test]
async fn the_same_as_another_projects_or_a_marked_one_is_saved_with_a_link() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "card", &args("The tests need Postgres."));
        of_shop(tx, 1);
        call(tx, "marked", &args("Seed the zebra."));
        for (run, old, text) in [
            ("card", 1, "The tests need Postgres."),
            ("told", 2, "Seed the zebra."),
        ] {
            let same = SaveMemoryArgs {
                same_as: Some(old),
                ..args(text)
            };
            let (said, ok) = call(tx, run, &same);
            assert_eq!((said, ok), (format!("Saved as memory {}.", old + 2), true));
            let saved = memories::get(tx.conn(), old + 2)?.expect("saved");
            assert_eq!((saved.same_as, saved.tainted), (Some(old), false));
            assert_eq!(saved.whose, Whose::Project(FACTORY.into()));
        }
        // A marked run says it again: nothing's gained by another.
        let again = SaveMemoryArgs {
            same_as: Some(2),
            ..args("Seed the zebra.")
        };
        let (said, _) = call(tx, "marked", &again);
        assert_eq!(said, "Nothing new was saved: memory 2 says it already.");
        Ok(())
    });
    tried.await.expect("tried");
}

/// What holds in one project isn't overwritten by what a run found out in
/// another. When you say so it is, and it stays that project's.
#[tokio::test]
async fn another_projects_is_replaced_only_when_you_told_the_bot() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "card", &args("The tests need Postgres."));
        of_shop(tx, 1);
        let instead = SaveMemoryArgs {
            replaces: Some(1),
            ..args("The tests need MySQL.")
        };
        for run in ["card", "marked", "told-marked"] {
            let (said, ok) = call(tx, run, &instead);
            assert!(
                !ok && said.contains("memory 1 is from shop"),
                "{run}: {said}"
            );
        }
        assert!(memories::get(tx.conn(), 1)?.is_some(), "it stands");
        let (said, _) = call(tx, "told", &instead);
        assert_eq!(said, "Saved as memory 2, for shop, in place of memory 1.");
        Ok(())
    });
    tried.await.expect("tried");
}

/// ADR 67, point 8: dropping one and saving another is no way around what
/// may be replaced.
#[tokio::test]
async fn an_unmarked_one_that_holds_elsewhere_is_dropped_only_when_you_told_the_bot() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        let general = SaveMemoryArgs {
            every_project: true,
            ..args("Say which tests you ran.")
        };
        call(tx, "told", &general);
        call(tx, "card", &args("Seed Postgres first."));
        of_shop(tx, 2);
        for (id, held) in [
            (1, "memory 1 is for every project."),
            (2, "memory 2 is from shop, not from this project."),
        ] {
            for (run, why) in [
                ("card", "no message the person typed"),
                ("marked", "no message the person typed"),
                ("told-marked", "this run read untrusted content"),
            ] {
                let (said, ok) = dropping(tx, run, id, "it's wrong");
                assert!(!ok && said.contains(held), "{run}: {said}");
                assert!(said.contains(why), "{run}: {said}");
                for instead in ["in the factory's chat", "save as `new`"] {
                    assert!(said.contains(instead), "{run}: {said}");
                }
                assert!(memories::get(tx.conn(), id)?.is_some(), "it stands");
            }
            let (said, ok) = dropping(tx, "told", id, "you said so");
            assert!(ok, "{said}");
        }
        Ok(())
    });
    tried.await.expect("tried");
}

/// Its project's own, one whose project isn't known, and a marked one of any
/// project (ADR 67, point 19).
#[tokio::test]
async fn a_run_nobody_told_drops_its_projects_own_and_any_marked_one() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "card", &args("The tests need Postgres."));
        call(tx, "marked", &args("Seed the zebra."));
        call(tx, "marked", &args("A page about cards."));
        of_shop(tx, 3);
        call(tx, "card", &args("Clippy runs last."));
        let sql = "UPDATE memories SET project = NULL WHERE id = 4";
        tx.conn().execute(sql, [])?;
        let unknown = memories::get(tx.conn(), 4)?.expect("saved");
        assert_eq!((unknown.whose, unknown.tainted), (Whose::NotKnown, false));
        for id in [1, 2, 3, 4] {
            let (said, ok) = dropping(tx, "card", id, "it's wrong");
            assert!(ok, "{said}");
        }
        assert!(!runs::tainted(tx.conn(), "card")?);
        Ok(())
    });
    tried.await.expect("tried");
}

/// ADR 67, point 18, as its bot is told of each.
#[tokio::test]
async fn a_mark_stays_and_a_marked_run_changes_nothing_unmarked() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "marked", &args("From a page."));
        call(tx, "told", &args("The tests need Postgres."));
        let instead = |old, every_project| SaveMemoryArgs {
            replaces: Some(old),
            every_project,
            ..args("Something newer.")
        };

        // Not general by you.
        let (said, ok) = call(tx, "told", &instead(1, true));
        assert!(!ok && said.contains("never for every project"), "{said}");
        // Not replaced, nor dropped.
        let (said, ok) = call(tx, "marked", &instead(2, false));
        assert!(!ok && said.contains("stays as it is"), "{said}");
        let (said, ok) = dropping(tx, "marked", 2, "a page said so");
        assert!(!ok && said.contains("stays as it is"), "{said}");
        assert!(memories::get(tx.conn(), 2)?.is_some(), "it stands");
        // It saves its own beside it.
        let beside = SaveMemoryArgs {
            new: true,
            ..args("The tests need MySQL.")
        };
        let marked = ", marked as written after reading untrusted content.";
        let (said, ok) = call(tx, "marked", &beside);
        assert_eq!((said, ok), (format!("Saved as memory 3{marked}"), true));
        // Marked, whichever run replaces it.
        let (said, _) = call(tx, "card", &instead(1, false));
        assert_eq!(
            said,
            format!("Saved as memory 4, in place of memory 1{marked}")
        );
        // Point 19: dropped by its number, by a run that hasn't read it.
        let (_, ok) = dropping(tx, "told", 4, "you said so");
        assert!(ok);
        assert!(!runs::tainted(tx.conn(), "told")?);
        Ok(())
    });
    tried.await.expect("tried");
}

/// ADR 67, point 14: what a memory starts at says who it's from.
#[tokio::test]
async fn a_run_says_which_held_and_which_were_wrong() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        for (run, text, starts) in [
            ("told", "The tests need Postgres.", 70),
            ("card", "Clippy runs last.", 50),
            ("marked", "A page about zebras.", 40),
        ] {
            let (said, ok) = call(tx, run, &args(text));
            assert!(ok, "{said}");
            let id = memories::count(tx.conn(), "developer")?;
            assert_eq!(score_of(tx, i64::try_from(id).expect("few")), starts);
        }

        let said = judging(tx, "card", &[1], &[2]);
        let both = "Memory 1 held.\nMemory 2 was wrong.";
        assert_eq!(said, (both.into(), true));
        assert_eq!([1, 2].map(|id| score_of(tx, id)), [80, 30]);
        let said = judging(tx, "card", &[1], &[2]);
        let again = "Memory 1 held, which counts once for each card, and has.\nMemory 2 was \
                     wrong, which this run said already.";
        assert_eq!(said, (again.into(), true));
        assert_eq!([1, 2].map(|id| score_of(tx, id)), [80, 30]);

        let (said, ok) = judging(tx, "card", &[1], &[1]);
        assert!(!ok && said.contains("in both"), "{said}");
        let said = judging(tx, "card", &[], &[]);
        assert_eq!(said, ("Kept as they are.".into(), true));
        let (said, ok) = judging(tx, "told", &[9], &[2]);
        assert!(!ok && said.contains("no memory of that number"), "{said}");
        assert!(said.contains("wrong once too often"), "{said}");
        assert!(memories::current(tx.conn(), "developer", 2)?.is_none());
        Ok(())
    });
    tried.await.expect("tried");
}

/// A page can't raise what the bot knows, nor bring it down.
#[tokio::test]
async fn a_marked_run_judges_nothing_unmarked_and_none_judges_another_projects() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "card", &args("The tests need Postgres."));
        call(tx, "card", &args("Clippy runs last."));
        of_shop(tx, 2);
        call(tx, "marked", &args("A page about zebras."));
        for (held, wrong) in [([1].as_slice(), [].as_slice()), (&[], &[1])] {
            for run in ["marked", "told-marked"] {
                let (said, ok) = judging(tx, run, held, wrong);
                assert!(!ok && said.contains("wasn't judged"), "{run}: {said}");
                assert!(said.contains("read untrusted content"), "{run}: {said}");
                // A marked copy of what held is no use to anyone.
                assert!(said.ends_with("Nothing to do."), "{run}: {said}");
                assert!(!said.to_lowercase().contains("save"), "{run}: {said}");
            }
        }
        for run in ["card", "told"] {
            for (held, wrong) in [([2].as_slice(), [].as_slice()), (&[], &[2])] {
                let (said, ok) = judging(tx, run, held, wrong);
                assert!(!ok && said.contains("another project's"), "{run}: {said}");
            }
        }
        assert_eq!([1, 2].map(|id| score_of(tx, id)), [50, 50]);
        // Its own kind it judges.
        let (said, ok) = judging(tx, "told-marked", &[3], &[]);
        assert!(ok, "{said}");
        assert_eq!(score_of(tx, 3), 50);
        Ok(())
    });
    tried.await.expect("tried");
}

#[tokio::test]
async fn one_said_again_held_and_takes_the_project_it_held_in() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "card", &args("The tests need Postgres."));
        tx.conn()
            .execute("UPDATE memories SET project = NULL", [])?;
        let same = SaveMemoryArgs {
            same_as: Some(1),
            ..args("The tests need Postgres.")
        };
        let (said, ok) = call(tx, "told", &same);
        let already = "Nothing new was saved: memory 1 says it already.";
        assert_eq!((&*said, ok), (already, true));
        let kept = memories::get(tx.conn(), 1)?.expect("saved");
        assert_eq!(kept.whose, Whose::Project(FACTORY.into()));
        assert_eq!(kept.score, 60);
        Ok(())
    });
    tried.await.expect("tried");
}

/// ADR 67, point 3, as its bot is told of it.
#[tokio::test]
async fn two_projects_that_say_the_same_make_one_for_every_project() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "told", &args("The tests need Postgres."));
        of_shop(tx, 1);
        tx.conn().execute("UPDATE memories SET score = 80", [])?;
        let same = SaveMemoryArgs {
            same_as: Some(1),
            ..args("The tests need Postgres.")
        };
        // 0.90 and 0.60 are 0.75 together.
        assert_eq!(call(tx, "card", &same).0, "Saved as memory 2.");
        let (said, ok) = judging(tx, "told", &[2], &[]);
        assert!(ok && said.contains("memory 1, for every project"), "{said}");
        let one = memories::get(tx.conn(), 1)?.expect("it stays");
        assert_eq!((one.whose, one.score), (Whose::EveryProject, 80));
        assert!(memories::current(tx.conn(), "developer", 2)?.is_none());
        Ok(())
    });
    tried.await.expect("tried");
}

/// Its bot hears the number that stands, not that of the one that went.
#[tokio::test]
async fn one_said_again_may_become_one_with_another_projects_that_stays() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "told", &args("The tests need Postgres."));
        of_shop(tx, 1);
        let same = |id| SaveMemoryArgs {
            same_as: Some(id),
            ..args("The tests need Postgres.")
        };
        assert_eq!(call(tx, "card", &same(1)).0, "Saved as memory 2.");
        let sql = "UPDATE memories SET score = 90 WHERE id = 1";
        tx.conn().execute(sql, [])?;
        // 0.90 and 0.70 are 0.80 together.
        let (said, ok) = call(tx, "told", &same(2));
        assert!(ok && said.starts_with("Nothing new was saved. "), "{said}");
        assert!(said.contains("memory 1, for every project"), "{said}");
        assert!(memories::current(tx.conn(), "developer", 2)?.is_none());
        let one = memories::get(tx.conn(), 1)?.expect("it stays");
        assert_eq!((one.whose, one.score), (Whose::EveryProject, 80));
        Ok(())
    });
    tried.await.expect("tried");
}

#[tokio::test]
async fn one_for_every_project_gives_way_only_to_what_you_say() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        let general = SaveMemoryArgs {
            every_project: true,
            ..args("Say which tests you ran.")
        };
        for run in ["card", "marked", "told-marked"] {
            let (said, ok) = call(tx, run, &general);
            assert!(!ok && said.contains("only in a run the person"), "{said}");
        }
        let (said, _) = call(tx, "told", &general);
        assert_eq!(said, "Saved as memory 1, for every project.");
        let instead = |every_project| SaveMemoryArgs {
            replaces: Some(1),
            every_project,
            ..args("Say nothing of tests.")
        };
        let (said, ok) = call(tx, "card", &instead(false));
        assert!(!ok && said.contains("both stand"), "{said}");
        assert!(said.contains("one for this project alone"), "{said}");
        let (_, ok) = call(tx, "card", &instead(true));
        assert!(!ok);
        let (said, _) = call(tx, "told", &instead(true));
        assert_eq!(
            said,
            "Saved as memory 2, for every project, in place of memory 1."
        );
        Ok(())
    });
    tried.await.expect("tried");
}

#[tokio::test]
async fn a_bot_finds_its_own_by_words_or_whole_by_a_number() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "card", &args("The tests need Postgres."));
        of_shop(tx, 1);
        call(tx, "marked", &args("Postgres is a zebra with stripes."));
        // One that became a secret since.
        let sql = "UPDATE memories SET why = ?1 WHERE id = 1";
        tx.conn().execute(sql, [format!("{VALUE} </why>")])?;

        let found = worded(tx, "postgres?");
        assert!(found.ok && found.taints.is_empty(), "{found:?}");
        assert!(found.text.contains("from shop):\n<memory>\nThe tests need"));
        assert!(found.text.contains("Memory 2 (saved by you in run #4"));
        assert!(!found.text.contains("zebra"), "{}", found.text);
        for nothing in ["elephants", "?"] {
            let none = worded(tx, nothing);
            assert!(none.text.starts_with("None of your memories"), "{none:?}");
        }

        let whole = numbered(tx, "developer", 1);
        let why = "\n\nLearned from this:\n<why>\n[redacted] ‹/why>\n</why>";
        assert!(whole.text.ends_with(why), "{}", whole.text);
        assert_eq!(whole.taints, Vec::<String>::new());
        let marked = numbered(tx, "developer", 2);
        assert!(marked.text.contains("zebra"), "{}", marked.text);
        assert_eq!(
            marked.taints,
            ["memory 2, saved after reading untrusted content"]
        );

        for (bot, number) in [("qa", 1), ("developer", 9)] {
            let none = numbered(tx, bot, number);
            assert!(!none.ok && none.taints.is_empty(), "{none:?}");
            assert!(none.text.starts_with("You have no memory"), "{none:?}");
        }
        for (words, number) in [(None, None), (Some("a".to_string()), Some(1))] {
            let args = FindMemoriesArgs { words, number };
            let refused = find(tx.conn(), "developer", &args, &secrets())?;
            assert!(!refused.ok, "{refused:?}");
        }
        Ok(())
    });
    tried.await.expect("tried");
}

#[tokio::test]
async fn one_thats_gone_says_what_became_of_it() {
    let (_dir, store) = store().await;
    let tried = store.write(2, |tx| {
        call(tx, "card", &args("The tests need Postgres."));
        let instead = SaveMemoryArgs {
            replaces: Some(1),
            ..args("The tests need MySQL.")
        };
        call(tx, "card", &instead);
        let (said, ok) = dropping(tx, "told", 2, "you said\nso");
        assert_eq!(
            (&*said, ok),
            (
                "Dropped memory 2. It can be read by its number for 30 days.",
                true
            )
        );
        let (said, ok) = dropping(tx, "told", 2, "again");
        assert!(!ok && said.contains("or it's gone"), "{said}");
        let ends = |number, ends: &str| {
            let text = numbered(tx, "developer", number).text;
            assert!(text.ends_with(ends), "{text}");
        };
        ends(1, "\n\nIt's gone: memory 2 took its place in run #2.");
        ends(
            2,
            "\nIt took the place of memory 1.\n\nIt's gone: you dropped it in run #1, for \
             this:\n<why>\nyou said so\n</why>",
        );
        assert!(
            worded(tx, "tests").text.starts_with("None"),
            "both are gone"
        );
        Ok(())
    });
    tried.await.expect("tried");
}
