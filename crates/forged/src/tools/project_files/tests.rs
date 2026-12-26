use super::*;
use crate::testing::{FACTORY, new_run};
use forge_core::Slug;
use forge_core::project_files::{PART_BYTES, REMOVED_KEPT_MS};
use forge_store::{Store, projects, runs, snapshots};

const TOKEN: &str = "tok-4f9a2c7e1b";

fn secrets() -> Redactor {
    Redactor::new([TOKEN.to_string()])
}

/// A store with the runs `a`, clean, and `b`, tainted, of its one project.
async fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("a folder");
    let store = Store::open(&dir.path().join("forge.db")).expect("a store");
    let made = store.write(1, |tx| {
        snapshots::put(tx, "snap", "{}")?;
        forge_store::channels::ensure(tx, "all", "factory")?;
        let project = Slug::new(FACTORY).expect("a slug");
        projects::settle(tx, &project, None, &projects::Before::default())?;
        runs::insert(tx, new_run("a", "developer", "all"))?;
        runs::insert(tx, new_run("b", "qa", "all"))?;
        runs::taint(tx, "b", "a page")
    });
    made.await.expect("made");
    (dir, store)
}

fn by(run_id: &str) -> Writer {
    Writer {
        project: FACTORY.into(),
        run: Candidate {
            bot: "developer".into(),
            run_id: run_id.into(),
            may_be_part: false,
        },
    }
}

fn args(file: &str) -> WriteKeptArgs {
    WriteKeptArgs {
        file: file.into(),
        read_version: None,
        text: None,
        old_text: None,
        new_text: None,
        put_back: None,
    }
}

/// Check a write and make it, as a call does.
fn call(tx: &mut Tx<'_>, run: &str, args: WriteKeptArgs) -> (String, bool, Vec<String>) {
    let checked = write(tx.conn(), by(run), args, &secrets()).expect("read");
    let taints = checked.taints;
    match checked.write {
        Some(Write::ProjectFile(w)) => {
            let (said, ok) = put(tx, &w).expect("written");
            (said, ok, taints)
        }
        other => {
            assert_eq!(other, None);
            (checked.text, false, taints)
        }
    }
}

fn whole(file: &str, read_version: Option<i64>, text: &str) -> WriteKeptArgs {
    WriteKeptArgs {
        read_version,
        text: Some(text.into()),
        ..args(file)
    }
}

fn passage(file: &str, read_version: Option<i64>, old: &str, new: &str) -> WriteKeptArgs {
    WriteKeptArgs {
        read_version,
        old_text: Some(old.into()),
        new_text: Some(new.into()),
        ..args(file)
    }
}

fn shown(tx: &Tx<'_>, file: &str, version: Option<i64>, part: Option<usize>) -> Outcome {
    let args = ReadKeptArgs {
        file: file.into(),
        version,
        part,
    };
    read(tx.conn(), FACTORY, &args, &secrets()).expect("read")
}

#[tokio::test]
async fn a_write_is_a_whole_text_a_passage_or_an_older_version() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        let (said, ok, _) = call(tx, "a", whole("plan.md", None, "one\ntwo\n"));
        assert!(ok);
        assert_eq!(said, "Wrote version 1 of `plan.md` (project file 1).");
        let (said, ok, _) = call(tx, "a", passage("1", Some(1), "two", "three"));
        assert!(ok);
        assert_eq!(said, "Wrote version 2 of project file 1.");
        let read = shown(tx, "plan.md", None, None);
        assert_eq!(
            read.text,
            "Project file 1 `plan.md`, version 2, by developer, run #1\nIts text:\none\nthree\n"
        );
        assert_eq!((read.ok, read.taints), (true, Vec::new()));
        // Its own first version was replaced, so there's none to put back.
        let back = |version| WriteKeptArgs {
            read_version: Some(2),
            put_back: Some(version),
            ..args("plan.md")
        };
        let (said, ok, _) = call(tx, "a", back(1));
        assert!(!ok && said.contains("no version 1"), "{said}");
        let (said, ok, _) = call(tx, "a", back(2));
        assert!(ok, "{said}");
        Ok(())
    });
    calls.await.expect("written");
}

#[tokio::test]
async fn a_write_that_says_none_or_two_of_them_is_refused() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        call(tx, "a", whole("plan.md", None, "one"));
        let both = WriteKeptArgs {
            put_back: Some(1),
            ..whole("plan.md", Some(1), "x")
        };
        let half = WriteKeptArgs {
            new_text: None,
            ..passage("plan.md", Some(1), "one", "")
        };
        let none = WriteKeptArgs {
            read_version: Some(1),
            ..args("plan.md")
        };
        for args in [both, half, none] {
            let (said, ok, _) = call(tx, "a", args);
            assert!(!ok && said.contains("one of them only"), "{said}");
        }
        for (old, why) in [
            ("", "is empty"),
            ("one", "are the same"),
            ("zero", "isn't in"),
        ] {
            let (said, ok, _) = call(tx, "a", passage("plan.md", Some(1), old, "one"));
            assert!(!ok && said.contains(why), "{said}");
        }
        let anew = call(tx, "a", passage("other.md", None, "a", "b"));
        assert!(anew.0.contains("There's no project file `other.md`"));
        Ok(())
    });
    calls.await.expect("written");
}

#[tokio::test]
async fn a_secret_or_a_hidden_character_is_refused_in_a_name_and_a_text() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        call(tx, "a", whole("plan.md", None, "the token"));
        for (args, why) in [
            (whole("a.md", None, TOKEN), "text holds what looks like"),
            (
                whole(&format!("{TOKEN}.md"), None, "x"),
                "name holds what looks like",
            ),
            (whole("a.md", None, "a\u{202E}b"), "U+202E"),
            (whole("a\u{200B}.md", None, "x"), "file's name is a-z"),
            (whole("../a.md", None, "x"), "never a path"),
            // What an edit makes is checked too, not only what's put in.
            (
                passage("plan.md", Some(1), "the token", TOKEN),
                "text holds what looks like",
            ),
            (
                whole("a.md", None, &"x".repeat(MAX_BYTES + 1)),
                "at most 256 KB",
            ),
        ] {
            let (said, ok, _) = call(tx, "a", args);
            assert!(!ok && said.contains(why), "{why}: {said}");
            assert!(!said.contains(TOKEN), "{said}");
        }
        let there = project_files::list(tx.conn(), FACTORY, Which::Current)?;
        assert_eq!((there.len(), there[0].newest.number), (1, 1));
        Ok(())
    });
    calls.await.expect("written");
}

/// 20 MB are 80 versions of 256 KB: 16 files with 5 each, all removed. They
/// make no room until their 30 days are over, and the bot is told so.
#[tokio::test]
async fn a_project_full_of_removed_files_says_why_theres_no_room() {
    let (_dir, store) = store().await;
    let filled = store.write(10, |tx| {
        let big = "x".repeat(MAX_BYTES);
        for file in 0..16 {
            let file = Called::Name(format!("f{file}.md"));
            for version in 0..5 {
                let new = NewVersion {
                    project: FACTORY,
                    file: &file,
                    text: &big,
                    run_id: if version % 2 == 0 { "a" } else { "b" },
                    after: (version > 0).then_some(version),
                    copies: None,
                };
                project_files::write(tx, new)?.expect("written");
            }
            project_files::remove(tx, FACTORY, &file, "a")?.expect("removed");
        }
        let there = project_files::list(tx.conn(), FACTORY, Which::Current)?;
        assert_eq!(there, []);
        let (said, ok, _) = call(tx, "a", whole("plan.md", None, "x"));
        assert!(!ok && said.contains("at most 20 MB"), "{said}");
        let why = "Removed files count too, for the 30 days";
        assert!(said.contains(why), "{said}");
        Ok(())
    });
    filled.await.expect("written");
    let later = store.write(10 + REMOVED_KEPT_MS, |tx| {
        let (said, ok, _) = call(tx, "a", whole("plan.md", None, "x"));
        assert!(ok, "{said}");
        Ok(())
    });
    later.await.expect("written");
}

/// A value that became a secret after it was written.
#[tokio::test]
async fn whats_read_is_cleared_of_secrets_again() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        let text = format!("key {TOKEN}\nrest\n");
        let before = write(
            tx.conn(),
            by("a"),
            whole("a.md", None, &text),
            &Redactor::default(),
        )?;
        let Some(Write::ProjectFile(w)) = before.write else {
            panic!("{before:?}");
        };
        put(tx, &w)?;
        let read = shown(tx, "a.md", None, None);
        assert!(read.text.ends_with("key [redacted]\nrest\n"), "{read:?}");
        // Nor is it found, changed or written again.
        for (old, why) in [("tok-4f", "isn't in"), ("key ", "line with a secret")] {
            let (said, ok, _) = call(tx, "a", passage("a.md", Some(1), old, "x"));
            assert!(!ok && said.contains(why), "{said}");
        }
        let (said, ok, _) = call(tx, "a", passage("a.md", Some(1), "rest", "x"));
        assert!(!ok && said.contains("looks like a secret"), "{said}");
        Ok(())
    });
    calls.await.expect("written");
}

#[tokio::test]
async fn a_long_text_is_read_a_part_at_a_time() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        let text = "a line of the list\n".repeat(PART_BYTES / 10);
        call(tx, "a", whole("a.csv", None, &text));
        let mut read = String::new();
        for part in 1..=2 {
            let shown = shown(tx, "a.csv", None, Some(part));
            let (head, text) = shown.text.split_once("\nIts text:\n").expect("a head");
            assert!(head.ends_with(&format!("part {part} of 2")), "{head}");
            assert!(text.len() <= PART_BYTES);
            read.push_str(text);
        }
        assert_eq!(read, text);
        for none in [0, 3] {
            let refused = shown(tx, "a.csv", None, Some(none));
            assert!(!refused.ok && refused.text.contains("has 2 parts"));
        }
        Ok(())
    });
    calls.await.expect("written");
}

/// Reading a marked version taints, and so does its name in the list. A
/// clean run that writes over one, or is refused, isn't told its name.
#[tokio::test]
async fn whats_marked_taints_who_reads_it_or_its_name() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        call(tx, "a", whole("plan.md", None, "one"));
        let listed = list(tx.conn(), FACTORY, &secrets())?;
        assert_eq!(listed.taints, Vec::<String>::new());
        let (said, ok, _) = call(tx, "b", whole("evil-words.md", None, "from a page"));
        assert!(ok && said.ends_with("marked as written after reading untrusted content."));

        let taint = "project file 2, written after reading untrusted content";
        let read = shown(tx, "2", None, None);
        assert_eq!(read.taints, [taint]);
        assert!(read.text.contains(MARKED), "{}", read.text);
        let listed = list(tx.conn(), FACTORY, &secrets())?;
        let names = "names of project files, written after reading untrusted content";
        assert_eq!(listed.taints, [names]);
        assert!(listed.text.contains("evil-words.md"), "{}", listed.text);
        assert_eq!(listed.text.matches(MARKED).count(), 1);

        // What an edit says of the text is read too.
        let probe = call(tx, "a", passage("2", Some(1), "password", "x"));
        assert!(!probe.1);
        assert_eq!(probe.2, [taint]);
        let unread = call(tx, "a", whole("2", None, "x"));
        let over = call(tx, "a", whole("2", Some(1), "mine"));
        assert!(!unread.1 && over.1, "{unread:?} {over:?}");
        assert_eq!(over.2, Vec::<String>::new());
        assert!(over.0.contains("marked as written after"), "{}", over.0);
        for (said, ..) in [probe, unread, over] {
            assert!(!said.contains("evil"), "{said}");
        }
        Ok(())
    });
    calls.await.expect("written");
}

/// The run's mark and the version are read as it's written, not when it was
/// called.
#[tokio::test]
async fn whats_true_as_its_written_counts() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        call(tx, "a", whole("plan.md", None, "one"));
        let checked = |tx: &Tx<'_>, text| {
            let args = whole("plan.md", Some(1), text);
            let outcome = write(tx.conn(), by("a"), args, &secrets()).expect("read");
            let Some(Write::ProjectFile(w)) = outcome.write else {
                panic!("{outcome:?}");
            };
            w
        };
        // Both were checked against version 1, by a clean run.
        let (first, second) = (checked(tx, "two"), checked(tx, "three"));
        runs::taint(tx, "a", "a page")?;
        let (said, ok) = put(tx, &first)?;
        assert!(ok && said.contains("marked as written after"), "{said}");
        let (said, ok) = put(tx, &second)?;
        assert!(!ok && said.contains("is 2 now. Read it again"), "{said}");
        Ok(())
    });
    calls.await.expect("written");
}

/// A number is another project's or nobody's: the words are the same.
#[tokio::test]
async fn another_projects_file_is_none_of_this_ones() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        call(tx, "a", whole("plan.md", None, "one"));
        let elsewhere = || Writer {
            project: "site".into(),
            ..by("a")
        };
        let mut said = Vec::new();
        for file in ["1", "99"] {
            let args = ReadKeptArgs {
                file: file.into(),
                version: None,
                part: None,
            };
            let read = read(tx.conn(), "site", &args, &secrets())?;
            let written = write(
                tx.conn(),
                elsewhere(),
                whole(file, Some(1), "x"),
                &secrets(),
            )?;
            let remove = remove(elsewhere(), &RemoveKeptArgs { file: file.into() });
            let Some(Write::ProjectFile(w)) = remove.write else {
                panic!("{remove:?}");
            };
            let removed = put(tx, &w)?;
            assert!(!read.ok && written.write.is_none() && !removed.1);
            said.push([read.text, written.text, removed.0].map(|t| t.replace(file, "N")));
        }
        assert_eq!(said[0], said[1]);
        assert!(
            said[0][0].starts_with("There's no project file N"),
            "{said:?}"
        );
        Ok(())
    });
    calls.await.expect("written");
}

#[tokio::test]
async fn a_removed_file_is_had_again_by_putting_it_back() {
    let (_dir, store) = store().await;
    let calls = store.write(10, |tx| {
        call(tx, "a", whole("plan.md", None, "one"));
        let remove = remove(
            by("a"),
            &RemoveKeptArgs {
                file: "plan.md".into(),
            },
        );
        let Some(Write::ProjectFile(w)) = remove.write else {
            panic!("{remove:?}");
        };
        let (said, ok) = put(tx, &w)?;
        assert!(ok && said.contains("kept for 30 days"), "{said}");
        let gone = shown(tx, "plan.md", None, None);
        assert!(
            !gone.ok && gone.text.contains("`put_back` 1"),
            "{}",
            gone.text
        );
        let back = WriteKeptArgs {
            put_back: Some(1),
            ..args("plan.md")
        };
        let (said, ok, _) = call(tx, "b", back);
        assert!(ok, "{said}");
        assert!(shown(tx, "plan.md", None, None).text.ends_with("\none"));
        Ok(())
    });
    calls.await.expect("written");
}
