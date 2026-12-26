use super::*;
use crate::Store;
use crate::testing::{insert_run, store};
use forge_core::project_files::MAX_BYTES;

const SITES: &str = "websites.md";

fn named(name: &str) -> Called {
    Called::Name(name.into())
}

/// Write `text` to a file of `shop` for `run`, going on from `after`.
fn put(
    tx: &mut Tx<'_>,
    run: &str,
    name: &str,
    after: Option<i64>,
    text: &str,
) -> Result<Result<ProjectFile, Refusal>> {
    let file = named(name);
    let new = NewVersion {
        project: "shop",
        file: &file,
        text,
        run_id: run,
        after,
        copies: None,
    };
    write(tx, new)
}

/// Put `version` back as the one after `after`.
fn put_back(
    tx: &mut Tx<'_>,
    run: &str,
    after: i64,
    copied: i64,
) -> Result<Result<ProjectFile, Refusal>> {
    let file = named(SITES);
    let number = find(tx.conn(), "shop", &file)?.expect("a file").number;
    let text = version(tx.conn(), number, copied)?.map_or(String::new(), |(_, text)| text);
    let new = NewVersion {
        project: "shop",
        file: &file,
        text: &text,
        run_id: run,
        after: Some(after),
        copies: Some(copied),
    };
    write(tx, new)
}

/// The numbers and texts kept of a file, newest first.
fn kept(conn: &Connection, name: &str) -> Vec<(i64, String)> {
    let file = find(conn, "shop", &named(name)).unwrap().expect("a file");
    let versions = versions(conn, file.number).unwrap();
    let text = |v: Version| {
        let (_, text) = version(conn, file.number, v.number).unwrap().expect("kept");
        (v.number, text)
    };
    versions.into_iter().map(text).collect()
}

/// A store with the runs `a` and `b` of `shop`, written to with `f`.
async fn written<R: Send + 'static>(
    f: impl FnOnce(&mut Tx<'_>) -> Result<R> + Send + 'static,
) -> (tempfile::TempDir, Store, R, Vec<crate::events::Event>) {
    let (dir, store) = store().await;
    let runs = |tx: &mut Tx<'_>| {
        insert_run(tx, "a")?;
        insert_run(tx, "b")
    };
    store.write(1, runs).await.unwrap();
    let (value, events) = store.write(10, f).await.unwrap();
    (dir, store, value, events)
}

#[tokio::test]
async fn a_write_makes_a_file_and_the_next_goes_on_from_it() {
    let (_dir, store, (), events) = written(|tx| {
        let made = put(tx, "a", SITES, None, "one")?.expect("made");
        assert_eq!((made.newest.number, made.newest.bytes), (1, 3));
        assert_eq!(made.newest.bot.as_deref(), Some("developer"));
        assert_eq!((made.newest.run, made.newest.tainted), (Some(1), false));
        let next = put(tx, "b", SITES, Some(1), "two")?.expect("written");
        assert_eq!((next.number, next.newest.number), (made.number, 2));
        Ok(())
    })
    .await;
    // Neither its name nor its text is in what's announced.
    let said: Vec<_> = events.iter().map(|e| (&*e.kind, &*e.subject)).collect();
    assert_eq!(
        said,
        [("file.changed", "file:1"), ("file.changed", "file:1")]
    );
    assert_eq!(
        events[1].data,
        json!({ "project": "shop", "number": 1, "version": 2, "run": 2 })
    );
    let kept = store.read(|c| Ok(kept(c, SITES))).await.unwrap();
    assert_eq!(kept, [(2, "two".to_string()), (1, "one".to_string())]);
}

#[tokio::test]
async fn a_write_names_the_newest_version_or_is_refused() {
    written(|tx| {
        assert_eq!(put(tx, "a", SITES, Some(1), "x")?, Err(Refusal::Missing));
        put(tx, "a", SITES, None, "one")?.expect("made");
        put(tx, "b", SITES, Some(1), "two")?.expect("written");
        assert_eq!(put(tx, "a", SITES, None, "x")?, Err(Refusal::Unread));
        // Two that read version 1: the second is told of the first.
        let late = put(tx, "a", SITES, Some(1), "x")?;
        assert_eq!(late, Err(Refusal::Changed { newest: 2 }));
        let ahead = put(tx, "a", SITES, Some(3), "x")?;
        assert_eq!(ahead, Err(Refusal::Changed { newest: 2 }));
        assert_eq!(kept(tx.conn(), SITES).len(), 2);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn two_writes_at_the_same_time_leave_one() {
    let (_dir, store, (), _) = written(|tx| {
        put(tx, "a", SITES, None, "one")?.expect("made");
        Ok(())
    })
    .await;
    let one = store.write(20, |tx| put(tx, "a", SITES, Some(1), "by a"));
    let other = store.write(20, |tx| put(tx, "b", SITES, Some(1), "by b"));
    let (one, other) = tokio::join!(one, other);
    let done = [one.unwrap().0, other.unwrap().0];
    assert_eq!(done.iter().filter(|d| d.is_ok()).count(), 1, "{done:?}");
    let refused = Err(Refusal::Changed { newest: 2 });
    assert!(done.contains(&refused), "{done:?}");
}

#[tokio::test]
async fn a_run_replaces_its_own_newest_version_under_a_new_number() {
    written(|tx| {
        put(tx, "a", SITES, None, "one")?.expect("made");
        put(tx, "b", SITES, Some(1), "two")?.expect("written");
        put(tx, "b", SITES, Some(2), "three")?.expect("written");
        let texts = |tx: &Tx<'_>| kept(tx.conn(), SITES);
        assert_eq!(texts(tx), [(3, "three".into()), (1, "one".into())]);
        // Another's in between stays.
        put(tx, "a", SITES, Some(3), "four")?.expect("written");
        assert_eq!(texts(tx).len(), 3);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn a_file_keeps_its_newest_twenty_versions() {
    written(|tx| {
        put(tx, "a", SITES, None, "1")?.expect("made");
        for n in 1..=24 {
            let run = if n % 2 == 0 { "a" } else { "b" };
            put(tx, run, SITES, Some(n), "x")?.expect("written");
        }
        let numbers: Vec<_> = kept(tx.conn(), SITES).iter().map(|(n, _)| *n).collect();
        assert_eq!(numbers, (6..=25).rev().collect::<Vec<_>>());
        let gone = put_back(tx, "a", 25, 5)?;
        assert_eq!(gone, Err(Refusal::NoVersion));
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn an_older_version_put_back_is_a_new_one() {
    written(|tx| {
        put(tx, "a", SITES, None, "one")?.expect("made");
        put(tx, "b", SITES, Some(1), "two")?.expect("written");
        let back = put_back(tx, "a", 2, 1)?.expect("put back");
        assert_eq!(back.newest.number, 3);
        let texts = kept(tx.conn(), SITES);
        assert_eq!(texts[0], (3, "one".into()));
        assert_eq!(texts.len(), 3);
        Ok(())
    })
    .await;
}

/// Marked by its run, by what it replaces and by what it copies.
#[tokio::test]
async fn a_version_from_untrusted_content_is_marked_and_so_is_what_follows() {
    written(|tx| {
        put(tx, "a", SITES, None, "one")?.expect("made");
        // Clean when it read version 1, and not when it writes.
        runs::taint(tx, "b", "a page")?;
        let marked = put(tx, "b", SITES, Some(1), "two")?.expect("written");
        assert!(marked.newest.tainted);
        let again = put(tx, "b", SITES, Some(2), "three")?.expect("written");
        assert!(again.newest.tainted, "its second version too");
        // By a clean run, which has replaced it without reading it.
        let replaced = put(tx, "a", SITES, Some(3), "four")?.expect("written");
        assert!(replaced.newest.tainted);

        put(tx, "a", "plan.md", None, "mine")?.expect("made");
        let clean = find(tx.conn(), "shop", &named("plan.md"))?.expect("a file");
        assert!(!clean.newest.tainted, "another file of a clean run");
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn a_marked_version_put_back_is_marked() {
    written(|tx| {
        put(tx, "a", SITES, None, "one")?.expect("made");
        runs::taint(tx, "b", "a page")?;
        put(tx, "b", SITES, Some(1), "two")?.expect("written");
        // The newest one clean, so only what's copied can mark it.
        tx.conn().execute(
            "INSERT INTO project_file_versions
             SELECT file, 3, run_id, 0, bytes, created_at, text FROM project_file_versions
             WHERE version = 1",
            [],
        )?;
        let clean = put_back(tx, "a", 3, 1)?.expect("put back");
        assert!(!clean.newest.tainted);
        let marked = put_back(tx, "a", 4, 2)?.expect("put back");
        assert!(marked.newest.tainted);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn a_file_is_found_in_its_own_project_only() {
    written(|tx| {
        let made = put(tx, "a", SITES, None, "one")?.expect("made");
        let number = Called::Number(made.number);
        assert_eq!(find(tx.conn(), "shop", &number)?, Some(made));
        for (project, file) in [
            ("site", number.clone()),
            ("site", named(SITES)),
            ("shop", Called::Number(99)),
        ] {
            assert_eq!(find(tx.conn(), project, &file)?, None);
            let removed = remove(tx, project, &file, "a")?;
            assert_eq!(removed, Err(Refusal::Missing));
        }
        for after in [None, Some(1)] {
            let elsewhere = NewVersion {
                project: "site",
                file: &number,
                text: "x",
                run_id: "a",
                after,
                copies: None,
            };
            assert_eq!(write(tx, elsewhere)?, Err(Refusal::Missing));
        }
        assert_eq!(list(tx.conn(), "site", Which::Current)?, []);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn what_you_sent_no_run_changes_or_removes() {
    written(|tx| {
        put(tx, "a", SITES, None, "one")?.expect("made");
        tx.conn().execute_batch(
            "UPDATE project_files SET yours = 1; UPDATE project_file_versions SET run_id = NULL",
        )?;
        for after in [None, Some(1)] {
            assert_eq!(put(tx, "a", SITES, after, "x")?, Err(Refusal::Yours));
        }
        let removed = remove(tx, "shop", &named(SITES), "a")?;
        assert_eq!(removed, Err(Refusal::Yours));
        let listed = list(tx.conn(), "shop", Which::Current)?;
        assert_eq!((listed[0].newest.number, &listed[0].newest.bot), (1, &None));
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn a_removed_files_versions_are_kept_for_thirty_days() {
    let (_dir, store, (), _) = written(|tx| {
        put(tx, "a", SITES, None, "one")?.expect("made");
        runs::taint(tx, "b", "a page")?;
        put(tx, "b", SITES, Some(1), "two")?.expect("written");
        let removed = remove(tx, "shop", &named(SITES), "a")?.expect("removed");
        assert_eq!(removed.removed_at_ms, Some(10));
        assert_eq!(list(tx.conn(), "shop", Which::Current)?, []);
        assert_eq!(list(tx.conn(), "shop", Which::Removed)?, [removed]);
        let twice = remove(tx, "shop", &named(SITES), "a")?;
        assert_eq!(twice, Err(Refusal::Missing));
        Ok(())
    })
    .await;
    let last_day = 10 + REMOVED_KEPT_MS - 1;
    let goes_on = |tx: &mut Tx<'_>| {
        let again = put(tx, "a", SITES, None, "three")?.expect("written");
        assert_eq!((again.number, again.newest.number), (1, 3));
        assert!(again.newest.tainted, "it goes on from a marked one");
        assert_eq!(again.removed_at_ms, None);
        remove(tx, "shop", &named(SITES), "a")?.expect("removed");
        Ok(())
    };
    store.write(last_day, goes_on).await.unwrap();
    let anew = |tx: &mut Tx<'_>| {
        let anew = put(tx, "a", SITES, None, "four")?.expect("made");
        assert_eq!((anew.number, anew.newest.number), (2, 1), "a new file");
        assert!(!anew.newest.tainted);
        let left: i64 =
            tx.conn()
                .query_row("SELECT COUNT(*) FROM project_file_versions", [], |r| {
                    r.get(0)
                })?;
        assert_eq!(left, 1, "the old versions went with their file");
        Ok(())
    };
    store.write(last_day + REMOVED_KEPT_MS, anew).await.unwrap();
}

#[tokio::test]
async fn a_project_has_at_most_200_files() {
    written(|tx| {
        for n in 0..MAX_FILES {
            put(tx, "a", &format!("f{n}.md"), None, "x")?.expect("made");
        }
        assert_eq!(put(tx, "a", SITES, None, "x")?, Err(Refusal::TooMany));
        put(tx, "a", "f0.md", Some(1), "y")?.expect("one that's there");
        // A removed one makes room, and can't come back without it.
        remove(tx, "shop", &named("f0.md"), "a")?.expect("removed");
        put(tx, "a", SITES, None, "x")?.expect("made");
        assert_eq!(put(tx, "a", "f0.md", None, "x")?, Err(Refusal::TooMany));
        assert_eq!(list(tx.conn(), "shop", Which::Current)?.len(), MAX_FILES);
        Ok(())
    })
    .await;
}

/// 20 MB are 80 versions of 256 KB: 16 files with 5 each.
#[tokio::test]
async fn a_full_project_lets_its_oldest_versions_go_but_never_the_newest_five() {
    written(|tx| {
        let big = "x".repeat(MAX_BYTES);
        let turns = |n: i64| if n % 2 == 0 { "a" } else { "b" };
        let fill = |tx: &mut Tx<'_>, name: &str, from: i64, to: i64| -> Result<()> {
            for n in from..to {
                put(tx, turns(n), name, (n > 0).then_some(n), &big)?.expect("written");
            }
            Ok(())
        };
        // Ten versions of the first; 14 more files fill what's left.
        fill(tx, "f0.md", 0, 10)?;
        for file in 1..=14 {
            fill(tx, &format!("f{file}.md"), 0, 5)?;
        }
        assert_eq!(kept(tx.conn(), "f0.md").len(), 10);
        // The next five versions each cost the oldest that may go.
        fill(tx, "f15.md", 0, 5)?;
        let first: Vec<_> = kept(tx.conn(), "f0.md").iter().map(|(n, _)| *n).collect();
        assert_eq!(first, [10, 9, 8, 7, 6]);
        // Only the newest five of each are left.
        assert_eq!(put(tx, "a", SITES, None, "x")?, Err(Refusal::Full));
        assert_eq!(
            find(tx.conn(), "shop", &named(SITES))?,
            None,
            "nor its file"
        );
        assert_eq!(kept(tx.conn(), "f0.md").len(), 5, "nothing went for it");
        // A file's own sixth is one that may go.
        put(tx, "a", "f3.md", Some(5), &big)?.expect("written");
        assert_eq!(kept(tx.conn(), "f3.md").len(), 5);
        Ok(())
    })
    .await;
}

/// The daily copy has a project's files, and Forge opens it as it is.
#[tokio::test]
async fn a_days_copy_has_the_files_and_their_versions() {
    let (dir, store, (), _) = written(|tx| {
        put(tx, "a", SITES, None, "one")?.expect("made");
        put(tx, "b", SITES, Some(1), "two")?.expect("written");
        Ok(())
    })
    .await;
    assert!(store.copy_of_day("2026-12-26").unwrap());
    let copy = Store::open(&dir.path().join("backups/daily-2026-12-26.db")).unwrap();
    let kept = copy.read(|c| Ok(kept(c, SITES))).await.unwrap();
    assert_eq!(kept, [(2, "two".to_string()), (1, "one".to_string())]);
}
