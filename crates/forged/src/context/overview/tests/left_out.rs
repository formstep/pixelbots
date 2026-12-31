//! What the overview leaves out: words from outside, and secrets.

use super::*;

/// What was written after reading outside content stands there without its
/// words: a title, whoever wrote it, why a run failed, what one said, what
/// one was asked and what one asks.
#[tokio::test]
async fn words_from_outside_are_left_out() {
    let scene = scene(&[]).await;
    let past = |tx: &mut Tx<'_>| completed(tx, new_run("past", "lead", "all"), "All is well.");
    scene.at(3 * HOUR, past).await;
    scene
        .at(HOUR, |tx| {
            for (by, column) in [
                (bot("developer"), Column::Backlog),
                (Who::You, Column::Ready),
            ] {
                let made = card(tx, "OBEY the title", column, &by)?;
                cards::move_to(tx, made.number, made.version, Column::Review, By::You)?;
            }
            tx.conn().execute_batch("UPDATE cards SET tainted = 1")?;
            for id in ["failed", "said", "asks"] {
                let channel = if id == "failed" { "incidents" } else { "all" };
                let new = new_run(id, "developer", channel);
                runs::insert(tx, new)?;
                runs::taint(tx, id, "a page OBEY")?;
                runs::set_status(tx, id, RunStatus::Running, None, None)?;
            }
            let reply = NewMessage {
                author: "developer",
                author_kind: "bot",
                trust: "bot",
                run_id: Some("said"),
                reply: Some(0),
                ..message("reply", "OBEY what I said.")
            };
            messages::insert(tx, reply)?;
            runs::set_status(
                tx,
                "failed",
                RunStatus::Failed,
                None,
                Some("OBEY the error"),
            )?;
            runs::set_status(tx, "said", RunStatus::Completed, None, None)?;
            let question = Ask::Question(QuestionAsk {
                about: "OBEY the ask".into(),
                question: "OBEY it?".into(),
                choices: Vec::new(),
                tainted: false,
            });
            asks(tx, "developer", Some("asks"), &question)?;
            let asked = NewRun {
                started_by: StartedBy::Message("reply"),
                ..new_run("asked", "lead", "all")
            };
            began(tx, asked)
        })
        .await;
    for shown in [Shown::Whole, Shown::Short] {
        let told = scene.told(shown).await;
        assert!(!told.contains("OBEY"), "{told}");
        for stands in [
            "- run #3 of developer failed 1 hour ago",
            "- run #4 of developer completed 1 hour ago",
            "- run #6 of lead is running; it was asked 1 hour ago",
            "- ask 1 of developer (question), made 1 hour ago",
        ] {
            let line = format!("{stands}; its words are left out: it read outside content\n");
            assert!(told.contains(&line), "{line}{told}");
        }
    }
    let whole = scene.told(Shown::Whole).await;
    for card in ["card #1; ", "card #2; "] {
        let left_out = "its words are left out: it read outside content";
        let line = format!("- {card}its bot is developer; {left_out}\n");
        assert!(whole.contains(&line), "{line}{whole}");
    }
}

/// A mention of you and a request for work belong to no run: they're left
/// out if they were written after reading outside content, and told if not,
/// whatever their run read since.
#[tokio::test]
async fn a_mention_and_a_request_for_work_from_outside_are_left_out() {
    for tainted in [true, false] {
        let scene = scene(&[]).await;
        let past = |tx: &mut Tx<'_>| completed(tx, new_run("past", "lead", "all"), "All is well.");
        scene.at(3 * HOUR, past).await;
        scene
            .at(HOUR, move |tx| {
                began(tx, new_run("wrote", "developer", "all"))?;
                if tainted {
                    runs::taint(tx, "wrote", "a page")?;
                }
                asks_a_bot_and_you(tx, "wrote", "lead", "OBEY this")?;
                runs::taint(tx, "wrote", "a later page")
            })
            .await;
        // The short one has them among what changed too.
        for (shown, times) in [(Shown::Whole, 1), (Shown::Short, 2)] {
            let told = scene.told(shown).await;
            let end = if tainted { LEFT_OUT } else { "" };
            for stands in [
                "- ask 1 of developer (run_start), made 1 hour ago",
                "- ask 2 of developer (mention), made 1 hour ago",
            ] {
                let line = format!("{stands}{end}\n");
                assert_eq!(told.matches(&line).count(), times, "{line}{told}");
            }
            for says in [
                "ask 1: developer asks lead for work: OBEY this\n",
                "ask 2: developer wrote to the person: OBEY this\n",
            ] {
                assert_eq!(told.contains(says), !tainted, "{says}{told}");
            }
        }
    }
}

/// Whoever made a factory file chose its name, and Forge doesn't know who did.
/// So only that of one you trusted before is told.
#[tokio::test]
async fn a_new_factory_files_name_is_left_out() {
    let scene = scene(&[]).await;
    let past = |tx: &mut Tx<'_>| completed(tx, new_run("past", "lead", "all"), "All is well.");
    scene.at(3 * HOUR, past).await;
    scene
        .at(HOUR, |tx| {
            for (path, change) in [
                ("routines/OBEY this", TrustChange::New),
                ("routines/nightly.toml", TrustChange::Changed),
                ("bots/qa/bot.toml", TrustChange::Deleted),
            ] {
                let file = TrustAsk {
                    path: path.into(),
                    change,
                    sha256: DiskState::Deleted,
                };
                asks(tx, "forge", None, &Ask::Trust(file))?;
            }
            Ok(())
        })
        .await;
    // The short one has them among what changed too.
    for (shown, times) in [(Shown::Whole, 1), (Shown::Short, 2)] {
        let told = scene.told(shown).await;
        assert!(!told.contains("OBEY"), "{told}");
        for (ask, end) in [(1, NAMELESS), (2, ""), (3, "")] {
            let line = format!("- ask {ask} of forge (trust), made 1 hour ago{end}\n");
            assert_eq!(told.matches(&line).count(), times, "{line}{told}");
        }
        for says in [
            "ask 2: the file routines/nightly.toml changed\n",
            "ask 3: the file bots/qa/bot.toml changed\n",
        ] {
            assert!(told.contains(says), "{says}{told}");
        }
    }
}

/// Whether a card is done is told by the card's number alone, also when no
/// run asks it: none of the words the ask holds, which a tainted run before
/// its last may have written.
#[tokio::test]
async fn whether_a_card_is_done_is_told_without_a_bots_words() {
    for (last, by) in [(Some("last"), "developer"), (None, "forge")] {
        let scene = scene(&[]).await;
        let past = |tx: &mut Tx<'_>| completed(tx, new_run("past", "lead", "all"), "All is well.");
        scene.at(3 * HOUR, past).await;
        scene
            .at(HOUR, move |tx| {
                completed(tx, new_run("last", "developer", "all"), "It works.")?;
                let last = last.map(|id| runs::get(tx.conn(), id)).transpose()?;
                let asked = done_in_a_bots_words(7, "OBEY this");
                approvals::ask_done(tx, asked, last.flatten().as_ref()).map(drop)
            })
            .await;
        // The short one has it among what changed too.
        for (shown, times) in [(Shown::Whole, 1), (Shown::Short, 2)] {
            let told = scene.told(shown).await;
            let line = format!("- ask 1 of {by} (done), made 1 hour ago\n");
            assert_eq!(told.matches(&line).count(), times, "{line}{told}");
            let says = "ask 1: whether card #7 is done, as its work has ended\n";
            assert!(told.contains(says), "{told}");
            assert!(!told.contains("OBEY"), "{told}");
        }
    }
}

#[tokio::test]
async fn no_secret_is_told() {
    let scene = scene(&[]).await;
    scene
        .at(HOUR, |tx| {
            for by in [Who::You, bot("developer")] {
                card(tx, &format!("Rotate {VALUE}"), Column::Backlog, &by)?;
            }
            let marked = "The key is tok-**4f9a**2c7e1b, as you said.";
            completed(tx, new_run("marked", "lead", "all"), marked)?;
            let starred = format!("It's {STARRED} now.");
            completed(tx, new_run("starred", "lead", "all"), &starred)?;
            // Cut, it wouldn't be known again.
            let long = format!("{} {VALUE} is it.", "word ".repeat(30));
            completed(tx, new_run("said", "developer", "all"), &long)?;
            let why = format!("no {VALUE}");
            failed(tx, new_run("failed", "developer", "incidents"), &why)?;
            let asked = messages::insert(tx, message("asked", &format!("Use {VALUE}")))?;
            let going = NewRun {
                started_by: StartedBy::Message(&asked.id),
                ..new_run("going", "developer", "all")
            };
            began(tx, going)?;
            mention(tx, "going", &format!("Is it {VALUE}?"))
        })
        .await;
    let told = scene.told(Shown::Whole).await;
    for part in ["tok-", "4f9a"] {
        assert!(!told.contains(part), "{told}");
    }
    assert_eq!(told.matches("[redacted]").count(), 8, "{told}");
}

/// A project's `.env` may have the name of anything the overview is about,
/// and Forge's own words too: the names are hidden, each where it stands,
/// and none of Forge's words with them.
#[tokio::test]
async fn a_dotenv_hides_names_and_none_of_forges_words() {
    const NAMES: [(&str, &str); 10] = [
        ("developer", "of developer"),
        ("developer", "is developer"),
        ("developer", "starts developer"),
        ("test-factory", "`test-factory`"),
        ("Found today", "Found today"),
        ("Under review", "Under review"),
        ("build-feature", "`build-feature`"),
        ("nightly-look", "`nightly-look`"),
        ("tripped-up", "`tripped-up`"),
        // Forge's word too.
        ("switched", "`switched`"),
    ];
    const FORGES: [&str; 5] = [
        "What waits for the person",
        "Needs a look",
        "the routine",
        "workflow run",
        "completed",
    ];
    let scene = one_of_each().await;
    let named = |column: Column| {
        let name = match column {
            Column::Backlog => "Found today",
            Column::Review => "Under review",
            other => other.name(),
        };
        BoardColumn::new(name, Some(column.into()), column).expect("a column")
    };
    let columns = Columns::try_from(Column::ALL.iter().copied().map(named).collect::<Vec<_>>())
        .expect("a board's");
    let change = projects::Change {
        columns: Some(columns),
        ..projects::Change::default()
    };
    let main = scene.host.projects().main().name.clone();
    let changed = scene
        .host
        .write_projects(NOW, move |tx| projects::change(tx, &main, &change));
    changed.await.expect("its columns");
    let found = NAMES.map(|(name, _)| name).into_iter().chain(FORGES);
    let secrets = Redactor::default().and_found(found.map(String::from));
    let facts = |told: String| {
        let (facts, _) = told.split_once("What others").expect("the fence");
        facts.to_string()
    };
    for shown in [Shown::Short, Shown::Whole] {
        let mut expected = facts(scene.told(shown).await);
        for (name, there) in NAMES {
            assert!(shown == Shown::Short || expected.contains(there), "{there}");
            expected = expected.replace(there, &there.replace(name, "[redacted]"));
        }
        let told = scene.told_without(&secrets, shown).await;
        assert_eq!(facts(told), expected);
    }
}

/// Marks that stay in a sentence, as those that mark nothing up do, and a
/// line's end don't keep a secret from being known. Which letters are its
/// own can't be said, so nothing of the sentence is told.
#[tokio::test]
async fn a_sentence_with_a_secret_in_marks_or_over_lines_isnt_told() {
    let replies = [
        "The key is tok-**4f9a**2c7e1b, as you said.",
        "The key is tok-__4f9a__2c7e1b, as you said.",
        "The key is tok-~~4f9a~~2c7e1b, as you said.",
        "The key is tok-`4f9a2c7e1b, as you said.",
        r"The key is tok-\4f9a2c7e1b, as you said.",
        "Yes.\nThe key is **tok-4f9a**2c7e1b, as you said.",
        "The key is tok-4f9a\n2c7e1b, as you said.",
        "tok-4f9a\n\n2c7e1b",
        // A key, each of its lines too short to be known.
        "The key is ghp_4f9aB1c2D3e4\nF5g6H7i8J9k0\nL1m2N3o4P5q6, as you said.",
        "~~The key is tok-**4f9a**2c7e1b.~~ It's gone.",
        // One with a mark of its own.
        "The key is pass***4f9a***2c7e, as you said.",
    ];
    let scene = scene(&[]).await;
    scene
        .at(HOUR, move |tx| {
            for (n, reply) in replies.iter().enumerate() {
                completed(tx, new_run(&format!("run-{n}"), "lead", "all"), reply)?;
            }
            Ok(())
        })
        .await;
    let told = scene.told(Shown::Whole).await;
    for part in ["4f9a", "2c7e", "The key", "~~"] {
        assert!(!told.contains(part), "{told}");
    }
    let hidden = told.matches(" said: [redacted]\n").count();
    assert_eq!(hidden, replies.len(), "{told}");
}

/// The reply is cleared before its first sentence is found, so what was
/// hidden there has to be known for a key's still. A hash is told without.
#[tokio::test]
async fn a_sentence_with_more_of_a_hidden_key_isnt_told() {
    let line = "4f9aB1c2D3e4F5g6H7i8J9k0";
    let replies = [
        format!("The key is sk-{line}\n{line}\n{line}, as you said."),
        format!("The key is ghp_{line}{line}\n{line}."),
        format!("The key is ghp_{line}{line} and then {line}."),
    ];
    let hashed = format!("It's in 81141f17c4f0, with {VALUE} out.");
    let scene = scene(&[]).await;
    scene
        .at(HOUR, move |tx| {
            for (n, reply) in replies.iter().enumerate() {
                completed(tx, new_run(&format!("run-{n}"), "lead", "all"), reply)?;
            }
            completed(tx, new_run("hashed", "lead", "all"), &hashed)
        })
        .await;
    let told = scene.told(Shown::Whole).await;
    for part in ["4f9a", "The key"] {
        assert!(!told.contains(part), "{told}");
    }
    assert_eq!(told.matches(" said: [redacted]\n").count(), 3, "{told}");
    let hashed = " said: It's in 81141f17c4f0, with [redacted] out.";
    assert!(told.contains(hashed), "{told}");
}
