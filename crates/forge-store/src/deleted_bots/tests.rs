use super::*;
use crate::cards::create;
use crate::cards::testing::{bot, new as new_card};
use crate::projects::{NewProject, make};
use crate::testing::{insert_run, store};
use crate::{channels, events, notes, runs, snapshots};
use forge_core::trust::Version;

const FOLDER: &str = "bots/developer";

fn slug(name: &str) -> Slug {
    Slug::new(name).expect(name)
}

fn project(tx: &mut Tx<'_>, name: &str, bots: &[&str]) -> Result<()> {
    let new = NewProject {
        name: slug(name),
        about: String::new(),
        folder: None,
        columns: None,
        bots: bots.iter().map(|b| slug(b)).collect(),
    };
    make(tx, &new).map(drop)
}

fn card(tx: &mut Tx<'_>, title: &str, column: Column, of: &str) -> Result<i64> {
    let of = bot(of);
    Ok(create(tx, &new_card(title, column, Some(&of)), &Who::You)?.number)
}

fn memory(tx: &mut Tx<'_>, bot: &str, body: &str) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO memories (bot_id, body, tags, why, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?2, ?2, 'bot', 1, 1)",
        [bot, body],
    )?;
    Ok(())
}

fn delete_developer(tx: &mut Tx<'_>) -> Result<Contents> {
    Ok(delete(tx, &slug("developer"), FOLDER)?.expect("nothing is in the way"))
}

fn texts(conn: &Connection, sql: &str) -> Result<Vec<String>> {
    let mut st = conn.prepare(sql)?;
    let texts = st.query_map([], |r| r.get(0))?;
    Ok(texts.collect::<rusqlite::Result<_>>()?)
}

#[tokio::test]
async fn a_bots_memories_and_its_places_go_and_what_it_did_stays() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        let factorys = ["developer".to_string(), "qa".to_string()];
        let had = faces::settle(tx, &factorys)?;
        project(tx, "web", &["developer", "qa"])?;
        project(tx, "docs", &["qa"])?;
        insert_run(tx, "r")?;
        tx.conn()
            .execute("UPDATE runs SET status = 'completed' WHERE id = 'r'", [])?;
        tx.conn().execute(
            "INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at)
             VALUES ('said', 'all', 'developer', 'bot', 'bot', 'Done.', 1)",
            [],
        )?;
        memory(tx, "developer", "zebra")?;
        memory(tx, "qa", "panther")?;
        let ready = card(tx, "Ready", Column::Ready, "developer")?;
        let backlog = card(tx, "Backlog", Column::Backlog, "developer")?;
        let done = card(tx, "Done", Column::Done, "developer")?;
        let others = card(tx, "Other", Column::Ready, "qa")?;
        let note = notes::NewNote {
            from_bot: "qa",
            to_bot: "developer",
            body: "Look.",
            run_id: "r",
        };
        notes::send(tx, note)?.expect("sent");
        let toml = format!("{FOLDER}/bot.toml");
        for path in [&*toml, "bots/developer-two/bot.toml"] {
            factory_files::trust(tx, path, &Version::new(b"x".to_vec()), TrustSource::You)?;
        }

        let expected = Contents {
            memories: 1,
            words: true,
            cards: vec![ready, backlog],
            projects: vec![slug("web")],
        };
        assert_eq!(contents(tx.conn(), &slug("developer"))?, expected);
        assert_eq!(delete_developer(tx)?, expected);

        let assignee = |number| {
            let card = cards::get(tx.conn(), number)?.expect("it's there");
            Ok::<_, StoreError>((card.column, card.assignee))
        };
        assert_eq!(assignee(ready)?, (Column::Ready, None));
        assert_eq!(assignee(backlog)?, (Column::Backlog, None));
        assert_eq!(assignee(done)?, (Column::Done, Some(bot("developer"))));
        assert_eq!(assignee(others)?, (Column::Ready, Some(bot("qa"))));
        let all = projects::all(tx.conn())?;
        assert_eq!(all.get("web").expect("web").bots, [slug("qa")]);
        assert_eq!(all.get("docs").expect("docs").bots, [slug("qa")]);

        // The words are nowhere, in the search index neither.
        let left = texts(
            tx.conn(),
            "SELECT body || tags || COALESCE(why, '') FROM memories",
        )?;
        assert_eq!(left, ["", "pantherpantherpanther"]);
        for (word, found) in [("zebra", 0), ("panther", 1)] {
            let sql = "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH ?1";
            let rows: i64 = tx.conn().query_row(sql, [word], |r| r.get(0))?;
            assert_eq!(rows, found, "{word}");
        }
        let unfinished = projects::deleting::unfinished(tx.conn())?;
        assert!(matches!(&*unfinished, [one] if one.folders.is_empty()));

        assert_eq!(notes::for_run(tx.conn(), "developer")?, []);
        let trusted = factory_files::all(tx.conn())?;
        assert!(trusted[&toml].trusted.is_none());
        assert!(trusted["bots/developer-two/bot.toml"].trusted.is_some());

        assert_eq!(
            runs::get(tx.conn(), "r")?.expect("its run").bot,
            "developer"
        );
        let said = "SELECT author FROM messages WHERE id = 'said'";
        assert_eq!(texts(tx.conn(), said)?, ["developer"]);
        assert_eq!(faces::deleted(tx.conn())?["developer"], had["developer"]);
        Ok(())
    });
    let ((), events) = tried.await.expect("tried");
    let last = events.last().expect("an event");
    assert_eq!(
        (last.kind.as_str(), last.subject.as_str(), &last.data),
        ("bot.deleted", "factory", &json!({ "bot": "developer" }))
    );
}

/// The older copies of the database go for words alone.
#[tokio::test]
async fn a_bot_without_memories_leaves_the_backups_alone() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        memory(tx, "qa", "panther")?;
        assert!(!delete_developer(tx)?.words);
        assert_eq!(projects::deleting::unfinished(tx.conn())?, []);
        // One that went lately is there to be read still.
        tx.conn().execute(
            "UPDATE memories SET deleted_at = 1, gone = 'dropped' WHERE bot_id = 'qa'",
            [],
        )?;
        let qa = contents(tx.conn(), &slug("qa"))?;
        assert_eq!((qa.memories, qa.words), (0, true));
        Ok(())
    });
    tried.await.expect("tried");
}

#[tokio::test]
async fn work_of_its_thats_in_the_way_is_said_and_nothing_goes() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        memory(tx, "developer", "zebra")?;
        let number = insert_run(tx, "r")?.number;
        let refused = |tx: &mut Tx<'_>| {
            let events = tx.events.len();
            let why = delete(tx, &slug("developer"), FOLDER)?.expect_err("in the way");
            assert_eq!(tx.events.len(), events, "{why:?}");
            assert!(contents(tx.conn(), &slug("developer"))?.words, "{why:?}");
            assert_eq!(leaving(tx.conn())?, []);
            Ok::<_, StoreError>(why)
        };
        for &status in RunStatus::ALL.iter().filter(|s| !s.is_terminal()) {
            let set = "UPDATE runs SET status = ?1";
            tx.conn().execute(set, [status.as_str()])?;
            assert_eq!(refused(tx)?, InTheWay::Run { number, status });
        }
        tx.conn()
            .execute("UPDATE runs SET status = 'completed'", [])?;

        // The factory has another such workflow by now: this one goes on by
        // the one it began with.
        let body = json!({ "workflows": { "fix-it": { "steps": [
            { "key": "fix", "does": { "Bot": { "bot": "developer", "attempts": 1 } } },
        ] } } });
        snapshots::put(tx, "began", &body.to_string())?;
        tx.conn().execute(
            "INSERT INTO workflow_runs (id, number, workflow, version, config_snapshot, inputs,
                 status, channel, project, authorization, root_id, depth, budget_tokens,
                 started_at, updated_at)
             VALUES ('w', 7, 'fix-it', 1, 'began', '{}', 'paused', 'all', 'shop', 'workflow',
                 'w', 0, 1, 1, 1)",
            [],
        )?;
        let paused = WorkflowStatus::Paused;
        let flow = InTheWay::WorkflowRun {
            number: 7,
            status: paused,
        };
        assert_eq!(refused(tx)?, flow);
        assert_eq!(in_the_way(tx.conn(), &slug("qa"), "bots/qa")?, None);
        tx.conn()
            .execute("UPDATE workflow_runs SET status = 'completed'", [])?;

        let about = [
            ("developer", json!({})),
            ("lead", json!({ "bot": "developer" })),
            ("lead", json!({ "bot": "qa", "by": "developer" })),
            (
                "lead",
                json!({ "project": { "bots": ["qa", "developer"] } }),
            ),
            ("lead", json!({ "card": { "assignee": "bot:developer" } })),
            ("forge", json!({ "path": "bots/developer/bot.toml" })),
        ];
        for (by, payload) in about {
            tx.conn().execute(
                "INSERT INTO approvals (kind, status, requested_by, channel, payload, created_at)
                 VALUES ('permission', 'pending', ?1, 'all', ?2, 1)",
                [by, &payload.to_string()],
            )?;
            let id = tx.conn().last_insert_rowid();
            assert_eq!(refused(tx)?, InTheWay::Asks { id }, "{payload}");
            tx.conn()
                .execute("UPDATE approvals SET status = 'approved'", [])?;
        }
        // Another bot's, and one that only says its name.
        for payload in [
            json!({ "bot": "qa", "text": "developer" }),
            json!({ "path": "bots/developer-two/bot.toml" }),
        ] {
            tx.conn().execute(
                "INSERT INTO approvals (kind, status, requested_by, channel, payload, created_at)
                 VALUES ('permission', 'pending', 'qa', 'all', ?1, 1)",
                [payload.to_string()],
            )?;
        }
        delete_developer(tx).map(drop)
    });
    tried.await.expect("tried");
}

/// Whoever starts one may have looked before it was deleted.
#[tokio::test]
async fn no_run_of_it_begins_until_an_actual_replacement_loads() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        faces::settle(tx, &["developer".into(), "lead".into()])?;
        delete_developer(tx)?;
        let gone = slug("developer");
        assert_eq!(leaving(tx.conn())?, [(gone.clone(), FOLDER.to_string())]);
        let refused = insert_run(tx, "late").expect_err("a run");
        assert!(matches!(refused, StoreError::Conflict(_)), "{refused}");
        left(tx, &gone)?;
        assert_eq!(leaving(tx.conn())?, []);
        for bots in [vec!["lead".into()], vec!["lead".into(), "qa".into()]] {
            faces::settle(tx, &bots)?;
            let refused = insert_run(tx, "after-cleanup").expect_err("still deleted");
            assert!(matches!(refused, StoreError::Conflict(_)), "{refused}");
        }
        // Only an actual replacement loaded under its id permits a start.
        faces::settle(tx, &["developer".into(), "lead".into()])?;
        insert_run(tx, "new").map(drop)
    });
    tried.await.expect("tried");
}

/// The factory's log and its chats say who it was as before.
#[tokio::test]
async fn the_log_of_what_it_did_stays() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        insert_run(tx, "r")?;
        tx.conn()
            .execute("UPDATE runs SET status = 'completed'", [])?;
        delete_developer(tx)?;
        assert!(channels::exists(tx.conn(), "all")?);
        Ok(())
    });
    tried.await.expect("tried");
    let all = store
        .read(|c| events::after(c, 0, 100))
        .await
        .expect("read");
    let queued = all.iter().find(|e| e.kind == "run.queued");
    assert_eq!(queued.expect("its run").data["bot"], "developer");
}
