use super::*;
use crate::cards::testing::{bot, new as new_card};
use crate::cards::{NewCard, create};
use crate::projects::{NewProject, all, make};
use crate::testing::{insert_run, store};
use crate::workflow_runs::{self, NewWorkflowRun};
use crate::{Store, StoreError, channels, events, memories, runs};
use forge_core::authz::Authorization;
use forge_core::board::Who;
use std::collections::BTreeMap;

fn slug(name: &str) -> Slug {
    Slug::new(name).expect(name)
}

fn project(tx: &mut Tx<'_>, name: &str, about: &str) -> Result<()> {
    let new = NewProject {
        name: slug(name),
        about: about.into(),
        folder: None,
        columns: None,
        bots: vec![slug("developer")],
    };
    make(tx, &new).map(drop)
}

fn card(tx: &mut Tx<'_>, project: &str, title: &str, column: Column) -> Result<i64> {
    let card = NewCard {
        project,
        ..new_card(title, column, None)
    };
    Ok(create(tx, &card, &Who::You)?.number)
}

/// A run of `project` that's over, in `channel`.
fn run(tx: &mut Tx<'_>, id: &str, project: &str, channel: &str, card: Option<i64>) -> Result<()> {
    insert_run(tx, id)?;
    tx.conn().execute(
        "UPDATE runs SET project = ?2, channel = ?3, card = ?4, status = 'completed'
         WHERE id = ?1",
        params![id, project, channel, card],
    )?;
    Ok(())
}

/// The project `name`, with something in each table that keeps a project's
/// words: `word` is in all of it. Its card in Backlog.
fn filled(tx: &mut Tx<'_>, name: &str, word: &str) -> Result<i64> {
    project(tx, name, word)?;
    let backlog = card(tx, name, word, Column::Backlog)?;
    let open = card(tx, name, word, Column::Review)?;
    card(tx, name, word, Column::Done)?;
    let place = format!("#{open}");
    channels::ensure(tx, &place, "factory")?;
    let (on_card, in_chat) = (format!("{name}-card"), format!("{name}-chat"));
    run(tx, &on_card, name, &place, Some(open))?;
    run(tx, &in_chat, name, name, None)?;
    tx.event(
        "run.said",
        "run:1",
        json!({ "channel": name, "said": word }),
    )?;
    tx.event(
        "card.changed",
        &format!("card:{open}"),
        json!({ "said": word }),
    )?;

    fill_tables(tx, (name, word), (open, &place, &on_card))?;
    Ok(backlog)
}

/// A row with `word` in each table that keeps something of the project
/// `name`: of its `card`, that card's chat `place`, and the `run` on it.
fn fill_tables(
    tx: &mut Tx<'_>,
    (name, word): (&str, &str),
    (card, place, run): (i64, &str, &str),
) -> Result<()> {
    // One that no other project's row has.
    let number = 100 * card;
    for sql in [
        "INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at)
             VALUES (:run, :place, 'you', 'you', 'you', :word, 1),
                 (:run || '-chat', :name, 'you', 'you', 'you', :word, 1)",
        "INSERT INTO approvals (id, kind, status, run_id, requested_by, channel, payload, created_at)
             VALUES (:number, 'permission', 'approved', :run, 'developer', :place, :word, 1)",
        "UPDATE approvals SET payload = json_object('said', :word) WHERE id = :number",
        "INSERT INTO approvals (id, kind, status, requested_by, channel, payload, created_at)
             VALUES (:number + 1, 'proposal', 'approved', 'lead', 'all',
                 json_object('made', json_object('project', :name), 'said', :word), 1)",
        "INSERT INTO permission_decisions (run_id, call_key, capability, target, outcome,
                 approval_id, at)
             VALUES (:run, 'k', 'command', :word, 'ask', :number, 1)",
        "INSERT INTO proposals (kind, target_path, origin_run_id, base_sha256, content, approval_id)
             VALUES ('skill', 'x', :run, '', :word, :number)",
        "INSERT INTO report_batches (id, place, opened_at, ready_at) VALUES (:number, :name, 1, 1)",
        "INSERT INTO report_items (key, batch, kind, source, card, include_card, created_at)
             VALUES (:word, :number, 'finished', 'run:' || :run, :card, 1, 1)",
        "INSERT INTO notes (from_bot, to_bot, body, origin_run_id, created_at)
             VALUES ('developer', 'lead', :word, :run, 1)",
        "INSERT INTO run_messages (run_id, seq, role, content, created_at)
             VALUES (:run, 1, 'user', :word, 1)",
        "INSERT INTO run_steps (run_id, n, kind, status, args, started_at)
             VALUES (:run, 1, 'tool_call', 'finished', :word, 1)",
        "INSERT INTO run_grants (run_id, rule_json, created_at) VALUES (:run, :word, 1)",
        "INSERT INTO file_changes (run_id, path, op, at) VALUES (:run, :word, 'write', 1)",
        "UPDATE runs SET error = :word, taint_sources = json_array(:word), workspace_path = :word
             WHERE id = :run",
        "INSERT INTO workflow_runs (id, number, workflow, version, config_snapshot, inputs, status,
                 channel, project, card, branch, authorization, root_id, depth, budget_tokens,
                 error, started_at, updated_at)
             VALUES (:run || '-flow', :number, 'build', 1, 'snap', json_object('said', :word),
                 'completed', :place, :name, :card, :word, 'workflow', 'x', 0, 1, :word, 1, 1)",
        "INSERT INTO workflow_steps (workflow_run_id, step, attempt, round, status, outputs, error,
                 started_at)
             VALUES (:run || '-flow', 'build', 1, 1, 'passed', json_object('said', :word), :word, 1)",
        "INSERT INTO project_files (number, project, name) VALUES (:number, :name, :word)",
        "INSERT INTO project_file_versions (file, version, run_id, tainted, bytes, created_at, text)
             VALUES (:number, 1, :run, 0, 1, 1, :word)",
        "INSERT INTO card_copies (card, repository, path, branch, base_sha, onto, there, tip,
                 left_out, used_at)
             VALUES (:card, '/code', :word, :word, '', 'main', 0, '', '{}', 1)",
        "INSERT INTO card_checkouts (card, why) VALUES (:card, :word)",
        "INSERT INTO card_arrivals (card, repository, tip, agreed_at, approval, step)
             VALUES (:card, '/code', :word, 1, :number, '\"waiting\"')",
        "INSERT INTO cards_held (card) VALUES (:card)",
        "INSERT OR REPLACE INTO report_cards (card, outcome) VALUES (:card, :word)",
        "INSERT OR REPLACE INTO finished_cards (card, workflow) VALUES (:card, :word)",
        "INSERT INTO results (card, run_id, words, tried, tainted, created_at)
             VALUES (:card, :run, :word, '[]', 0, 1)",
        "INSERT INTO result_pictures (card, side, mime_type, bytes)
             VALUES (:card, 'after', 'image/png', :word)",
        "INSERT INTO phone_requests (phone, request_id, digest, result_json, created_at)
             VALUES (1, :run, '', json_object('channel', :place, 'said', :word), 1)",
        // Answers given on a phone, in the factory's chat: to an ask that
        // names its card, and to one that's its by its run alone.
        "INSERT INTO phone_requests (phone, request_id, digest, result_json, created_at)
             VALUES (1, :run || '-card', '', json_object('id', 1, 'requested_by', 'lead',
                 'channel', 'all', 'ask', json_object('card', :card, 'text', :word)), 1)",
        "INSERT INTO phone_requests (phone, request_id, digest, result_json, created_at)
             VALUES (1, :run || '-ask', '', json_object('id', :number, 'requested_by', 'developer',
                 'channel', 'all', 'ask', json_object('command', :word)), 1)",
        "INSERT INTO memories (bot_id, body, tags, why, project, source_run_id, created_by,
                 created_at, updated_at)
             VALUES ('qa', :word, :word, :word, :name, :run, 'bot', 1, 1)",
        "INSERT INTO memories (bot_id, body, project, created_by, created_at, updated_at,
                 deleted_at, gone, gone_why)
             VALUES ('qa', :word, :name, 'bot', 1, 1, 1, 'dropped', :word)",
    ] {
        let values: [(&str, &dyn rusqlite::ToSql); 6] = [
            (":word", &word),
            (":name", &name),
            (":card", &card),
            (":place", &place),
            (":run", &run),
            (":number", &number),
        ];
        let mut st = tx.conn().prepare(sql)?;
        for (name, value) in values {
            if let Some(at) = st.parameter_index(name)? {
                st.raw_bind_parameter(at, value)?;
            }
        }
        st.raw_execute()?;
    }
    Ok(())
}

/// Every table there is, the search index's own among them.
fn tables(conn: &Connection) -> Result<Vec<String>> {
    let sql = "SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name";
    let mut st = conn.prepare(sql)?;
    let names = st.query_map([], |r| r.get(0))?;
    Ok(names.collect::<rusqlite::Result<_>>()?)
}

/// How many rows each table has.
fn rows(conn: &Connection) -> Result<BTreeMap<String, i64>> {
    let count = |table: String| {
        let sql = format!("SELECT COUNT(*) FROM \"{table}\"");
        let rows = conn.query_row(&sql, [], |r| r.get(0))?;
        Ok((table, rows))
    };
    tables(conn)?.into_iter().map(count).collect()
}

/// Each table that has `word` somewhere.
fn says(conn: &Connection, word: &str) -> Result<Vec<String>> {
    let mut says = Vec::new();
    for table in tables(conn)? {
        let mut st = conn.prepare(&format!("SELECT * FROM \"{table}\""))?;
        let columns = st.column_count();
        let mut rows = st.query([])?;
        let mut there = false;
        while let Some(row) = rows.next()? {
            for column in 0..columns {
                let value = row.get_ref(column)?;
                let bytes = value.as_bytes_or_null().ok().flatten().unwrap_or_default();
                there |= bytes.windows(word.len()).any(|at| at == word.as_bytes());
            }
        }
        if there {
            says.push(table);
        }
    }
    Ok(says)
}

async fn deleted(store: &Store, name: &'static str) -> (Contents, Vec<events::Event>) {
    let deleted = store.write(50, move |tx| delete(tx, &slug(name))).await;
    let (went, events) = deleted.expect("deleted");
    (went.expect("nothing is in the way"), events)
}

#[tokio::test]
async fn all_thats_a_projects_goes_and_all_of_anothers_stays() {
    let (_dir, store) = store().await;
    let ((before, kept), _) = store
        .write(10, |tx| {
            filled(tx, "export", "zebra")?;
            filled(tx, "web", "panther")?;
            Ok((says(tx.conn(), "zebra")?, says(tx.conn(), "panther")?))
        })
        .await
        .expect("filled");
    assert_eq!(before, kept, "each has something everywhere");
    assert!(before.len() > 25, "{before:?}");

    let (went, events) = deleted(&store, "export").await;
    let expected = Contents {
        cards: 3,
        open: 1,
        files: 1,
    };
    assert_eq!(went, expected);
    let last = events.last().expect("an event");
    assert_eq!(
        (last.kind.as_str(), last.subject.as_str(), &last.data),
        (
            "project.deleted",
            "factory",
            &json!({ "project": "export" })
        )
    );

    let ((left, others, projects, broken), _) = store
        .write(60, |tx| {
            let broken: i64 =
                tx.conn()
                    .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
                        r.get(0)
                    })?;
            Ok((
                says(tx.conn(), "zebra")?,
                says(tx.conn(), "panther")?,
                all(tx.conn())?,
                broken,
            ))
        })
        .await
        .expect("read");
    assert_eq!(left, Vec::<String>::new());
    assert_eq!(others, kept);
    assert_eq!(broken, 0);
    assert!(projects.get("export").is_none() && projects.get("web").is_some());
}

/// The tables of which a project's rows go with it.
const GOES: [&str; 25] = [
    "approvals",
    "card_arrivals",
    "card_checkouts",
    "card_copies",
    "cards",
    "cards_held",
    "channels",
    "file_changes",
    "finished_cards",
    "messages",
    "notes",
    "permission_decisions",
    "phone_requests",
    "project_file_versions",
    "project_files",
    "projects",
    "proposals",
    "report_batches",
    "report_cards",
    "report_items",
    "result_pictures",
    "results",
    "run_grants",
    "run_messages",
    "run_steps",
];

/// Those of which rows stay, and why that's right.
const STAYS: [(&str, &str); 35] = [
    ("runs", "what was used is counted from it; its words go"),
    ("workflow_runs", "as a run's"),
    ("workflow_steps", "as a run's"),
    ("memories", "its number is never given again; its words go"),
    ("memories_fts", "made anew of the words that are left"),
    ("memories_fts_config", "as memories_fts"),
    ("memories_fts_data", "as memories_fts"),
    ("memories_fts_docsize", "as memories_fts"),
    ("memories_fts_idx", "as memories_fts"),
    (
        "memory_judged",
        "which run has said what of a memory, by their numbers",
    ),
    ("events", "its own go, and one says that it was deleted"),
    ("deletes_unfinished", "says what's left to do"),
    ("run_moves", "which commit of yours was a run's"),
    ("unsettled_runs", "the runs of which that isn't known"),
    (
        "git_snapshots",
        "how your Git was before a command; it isn't Forge's to forget",
    ),
    (
        "routine_fires",
        "which event a routine has answered, by its key",
    ),
    ("artifacts", "the factory's own documents"),
    ("bot_faces", "a bot's"),
    ("bots_leaving", "the files of a bot you deleted"),
    (
        "renamed_bots",
        "a bot's old names, reserved for the factory",
    ),
    (
        "bot_rename_pending",
        "the factory files of a person's rename",
    ),
    ("config_snapshots", "the factory's files"),
    ("consumer_offsets", "how far the log was read"),
    ("counters", "no number is given twice"),
    ("factory_files", "the factory's"),
    (
        "factory_pause",
        "the person's pause is of the whole factory",
    ),
    ("mcp_servers", "the factory's"),
    ("mcp_tools", "the factory's"),
    ("routine_state", "a routine is a file of the factory's"),
    ("routines_paused", "all of them"),
    (
        "secrets_used",
        "a secret is the factory's; its name and when",
    ),
    ("sqlite_sequence", "SQLite's own numbers"),
    ("watched_pulls", "a folder's"),
    ("watched_refs", "a folder's"),
    ("watched_repos", "a folder's"),
];

/// A new table fails this until it's named in one of the two lists. One that
/// keeps anything of a project gets a row in `fill_tables` too.
#[tokio::test]
async fn whatever_table_there_is_somebody_said_what_becomes_of_it() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        filled(tx, "web", "panther")?;
        let before = rows(tx.conn())?;
        filled(tx, "export", "zebra")?;
        let filled = rows(tx.conn())?;
        delete(tx, &slug("export"))?.expect("deleted");
        let after = rows(tx.conn())?;

        let mut named: Vec<_> = GOES.into_iter().chain(STAYS.map(|(t, _)| t)).collect();
        named.sort_unstable();
        assert_eq!(tables(tx.conn())?, named, "each once, and no other");
        for table in GOES {
            assert!(filled[table] > before[table], "{table}: nothing to go");
            assert_eq!(after[table], before[table], "{table}: a row stays");
        }
        Ok(())
    });
    tried.await.expect("tried");
}

/// It may have been deleted since whoever starts one looked.
#[tokio::test]
async fn nothing_starts_in_a_project_thats_gone() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        project(tx, "export", "Files.")?;
        delete(tx, &slug("export"))?.expect("deleted");
        let run = runs::NewRun {
            project: "export",
            ..runs::tests::new_run("late")
        };
        let run = runs::insert(tx, run).expect_err("a run");
        let workflow = NewWorkflowRun {
            id: "late",
            number: 1,
            workflow: "build",
            version: 1,
            config_snapshot: "snap",
            inputs: &json!({}),
            channel: "all",
            project: "export",
            card: None,
            worktree: None,
            authorization: Authorization::YouConfirmed,
            chain: None,
            budget_tokens: 1000,
            routine: None,
        };
        let workflow = workflow_runs::insert(tx, workflow).expect_err("a workflow run");
        for refused in [run, workflow] {
            assert!(matches!(refused, StoreError::NotFound(_)), "{refused}");
        }
        Ok(())
    });
    tried.await.expect("tried");
}

/// What the day's use is counted from, and numbers that are never given
/// again.
#[tokio::test]
async fn a_run_and_a_memory_keep_their_numbers_without_their_words() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        let backlog = filled(tx, "export", "zebra")?;
        let run_before = runs::get(tx.conn(), "export-card")?.expect("a run");
        // One for every project, though a run of this one saved it.
        let general: i64 = tx.conn().query_row(
            "INSERT INTO memories (bot_id, body, source_run_id, created_by, created_at, updated_at)
             VALUES ('qa', 'For all.', 'export-card', 'bot', 1, 1) RETURNING id",
            [],
            |r| r.get(0),
        )?;
        delete(tx, &slug("export"))?.expect("deleted");
        let kept = memories::of_bot(tx.conn(), "qa", general)?.expect("the general one");
        assert_eq!(kept.body, "For all.");
        let run = runs::get(tx.conn(), "export-card")?.expect("its row");
        assert_eq!(
            (run.number, run.tokens_in, run.trigger_message),
            (
                run_before.number,
                run_before.tokens_in,
                run_before.trigger_message
            )
        );
        assert_eq!((run.error, run.workspace_path), (None, None));
        assert_eq!(memories::of_bot(tx.conn(), "qa", 1)?, None);
        assert_eq!(memories::gone::lately(tx.conn(), "qa", 10)?.len(), 0);

        // One of the same name begins empty, and its numbers are new.
        project(tx, "export", "Anew.")?;
        let empty = Contents {
            cards: 0,
            open: 0,
            files: 0,
        };
        assert_eq!(contents(tx.conn(), &slug("export"))?, empty);
        assert!(card(tx, "export", "First", Column::Backlog)? > backlog + 2);
        insert_run(tx, "r")?;
        let id: i64 = tx.conn().query_row(
            "INSERT INTO memories (bot_id, body, created_by, created_at, updated_at)
             VALUES ('qa', 'New.', 'bot', 1, 1) RETURNING id",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(id, 4);
        Ok(())
    });
    tried.await.expect("tried");
}

#[tokio::test]
async fn whats_in_the_way_is_said_and_nothing_goes() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        filled(tx, "export", "zebra")?;
        filled(tx, "web", "panther")?;
        let before = says(tx.conn(), "zebra")?;
        let refused = |tx: &mut Tx<'_>, name: &str, change: &str, back: &str| {
            tx.conn().execute_batch(change)?;
            let events = tx.events.len();
            let why = delete(tx, &slug(name))?.expect_err(change);
            assert_eq!(in_the_way(tx.conn(), &slug(name))?, Some(why));
            assert_eq!(tx.events.len(), events, "{change}");
            assert_eq!(says(tx.conn(), "zebra")?, before, "{change}");
            tx.conn().execute_batch(back)?;
            Ok::<_, StoreError>(why)
        };
        assert_eq!(refused(tx, "shop", "", "")?, InTheWay::Main);

        let run = runs::get(tx.conn(), "export-card")?.expect("a run");
        let chat = runs::get(tx.conn(), "export-chat")?.expect("a run");
        for &status in RunStatus::ALL.iter().filter(|s| !s.is_terminal()) {
            for run in [&run, &chat] {
                let set =
                    |to: &str| format!("UPDATE runs SET status = '{to}' WHERE id = '{}'", run.id);
                let number = run.number;
                assert_eq!(
                    refused(tx, "export", &set(status.as_str()), &set("completed"))?,
                    InTheWay::Run { number, status }
                );
            }
        }
        let flow = |to: &str| {
            format!("UPDATE workflow_runs SET status = '{to}' WHERE id = 'export-card-flow'")
        };
        for status in [WorkflowStatus::Running, WorkflowStatus::Paused] {
            let why = refused(tx, "export", &flow(status.as_str()), &flow("completed"))?;
            assert!(
                matches!(why, InTheWay::Workflow { status: s, .. } if s == status),
                "{why:?}"
            );
        }
        let coming = |to: &str| {
            format!(
                "UPDATE card_arrivals SET {to} WHERE card = {}",
                run.card.expect("its card")
            )
        };
        let card = run.card.expect("its card");
        for comes in ["turn = 1", "unclean = 1"] {
            let why = refused(
                tx,
                "export",
                &coming(comes),
                &coming("turn = NULL, unclean = 0"),
            )?;
            assert_eq!(why, InTheWay::ComesIn { card });
        }
        // One asked on its card, and one asked elsewhere about it.
        for id in [100 * card, 100 * card + 1] {
            let ask = |to: &str| format!("UPDATE approvals SET status = '{to}' WHERE id = {id}");
            let why = refused(tx, "export", &ask("pending"), &ask("approved"))?;
            assert_eq!(why, InTheWay::Asks { id });
        }

        // And one that would move another's card here, which stays that
        // card's once it's answered.
        tx.conn().execute(
            "INSERT INTO approvals (id, kind, status, requested_by, channel, payload, created_at)
             VALUES (9000, 'permission', 'approved', 'lead', 'web',
                 '{\"moving\": {\"card\": {\"project\": \"web\"}, \"into\": \"export\"}}', 1)",
            [],
        )?;
        let ask = |to: &str| format!("UPDATE approvals SET status = '{to}' WHERE id = 9000");
        let why = refused(tx, "export", &ask("pending"), &ask("approved"))?;
        assert_eq!(why, InTheWay::Asks { id: 9000 });

        // What goes on in another project is in nobody's way.
        tx.conn().execute_batch(
            "UPDATE runs SET status = 'running' WHERE project = 'web';
             UPDATE approvals SET status = 'pending' WHERE channel = 'all'
                 AND payload LIKE '%panther%'",
        )?;
        assert_eq!(in_the_way(tx.conn(), &slug("export"))?, None);
        delete(tx, &slug("export"))?.expect("deleted");
        let kept = "SELECT COUNT(*) FROM approvals WHERE id = 9000";
        let kept: i64 = tx.conn().query_row(kept, [], |r| r.get(0))?;
        assert_eq!(kept, 1, "it's of web's card");
        let missing = delete(tx, &slug("nope")).expect_err("no such project");
        assert!(matches!(missing, StoreError::NotFound(_)), "{missing}");
        Ok(())
    });
    tried.await.expect("tried");
}

/// Its runs went with it: they were for the project it was on then.
#[tokio::test]
async fn a_card_that_moved_away_keeps_its_runs_and_chat() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        project(tx, "export", "Files.")?;
        project(tx, "web", "Pages.")?;
        let moved = card(tx, "export", "Moves", Column::Review)?;
        let place = format!("#{moved}");
        channels::ensure(tx, &place, "factory")?;
        run(tx, "early", "export", &place, Some(moved))?;
        tx.conn().execute(
            "INSERT INTO run_messages (run_id, seq, role, content, created_at)
             VALUES ('early', 1, 'user', 'Moves', 1)",
            [],
        )?;
        tx.conn().execute(
            "UPDATE cards SET project = 'web' WHERE number = ?1",
            [moved],
        )?;
        // It's still at work there, and that's not in the way here.
        tx.conn()
            .execute("UPDATE runs SET status = 'running' WHERE id = 'early'", [])?;
        delete(tx, &slug("export"))?.expect("deleted");
        assert!(crate::cards::get(tx.conn(), moved)?.is_some());
        assert!(channels::exists(tx.conn(), &place)?);
        let says = says(tx.conn(), "Moves")?;
        assert!(
            ["cards", "run_messages"]
                .iter()
                .all(|t| says.iter().any(|s| s == t)),
            "{says:?}"
        );
        Ok(())
    });
    tried.await.expect("tried");
}

/// Only cards of before boards had their own can wait for another
/// project's.
#[tokio::test]
async fn a_card_elsewhere_waits_no_more_and_starts_nothing() {
    let (_dir, store) = store().await;
    let tried = store.write(10, |tx| {
        project(tx, "export", "Files.")?;
        let gone = card(tx, "export", "First", Column::Backlog)?;
        let stays = card(tx, "shop", "Second", Column::Backlog)?;
        let developer = bot("developer");
        let ready = NewCard {
            ..new_card("Third", Column::Ready, Some(&developer))
        };
        let ready = create(tx, &ready, &Who::You)?.number;
        for (number, waits_for) in [(ready, json!([gone, stays])), (stays, json!([gone]))] {
            tx.conn().execute(
                "UPDATE cards SET blocked_by = ?2 WHERE number = ?1",
                params![number, waits_for.to_string()],
            )?;
        }
        delete(tx, &slug("export"))?.expect("deleted");
        let now =
            |number| Ok::<_, StoreError>(crate::cards::get(tx.conn(), number)?.expect("there"));
        let (ready, stays) = (now(ready)?, now(stays)?);
        assert_eq!(
            (ready.column, &ready.blocked_by),
            (Column::Backlog, &vec![stays.number])
        );
        assert_eq!((stays.column, stays.blocked_by.len()), (Column::Backlog, 0));
        Ok(vec![ready.number, stays.number])
    });
    let (numbers, events) = tried.await.expect("tried");
    let changed: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "card.changed")
        .map(|e| e.data["number"].as_i64().expect("a number"))
        .collect();
    let mut expected = numbers;
    expected.sort_unstable();
    assert_eq!(changed, expected);
}

#[tokio::test]
async fn whats_left_on_disk_is_known_until_its_said_to_be_gone() {
    let (_dir, store) = store().await;
    let (numbers, _) = store
        .write(10, |tx| {
            filled(tx, "export", "zebra")?;
            card_numbers(tx.conn(), &slug("export"))
        })
        .await
        .expect("filled");
    deleted(&store, "export").await;
    let left = store.read(unfinished).await.expect("read");
    let [left] = &*left else {
        panic!("one: {left:?}");
    };
    let mut expected = vec![
        "export-card".to_string(),
        "export-chat".into(),
        "export-card-flow".into(),
    ];
    expected.extend(numbers.iter().map(|n| format!("card-{n}")));
    expected.sort();
    let mut folders = left.folders.clone();
    folders.sort();
    assert_eq!(folders, expected);
    assert!(!left.erased);
    // Whichever is done first, the other is still to do.
    let id = left.id;
    let tried = store.write(60, move |tx| {
        let was = unfinished(tx.conn())?;
        let older = ["daily-2026-02-01.db", "before-schema-7.db"].map(String::from);
        erased(tx, &[id], &older)?;
        let left = unfinished(tx.conn())?;
        assert_eq!((left[0].erased, &left[0].folders), (true, &was[0].folders));
        assert_eq!(left[0].copies, older);
        folders_gone(tx, id)?;
        copies_gone(tx, &older[..1])?;
        assert_eq!(unfinished(tx.conn())?[0].copies, older[1..]);
        copies_gone(tx, &older[1..])?;
        assert_eq!(unfinished(tx.conn())?, []);

        project(tx, "export", "Again.")?;
        card(tx, "export", "Again", Column::Backlog)?;
        delete(tx, &slug("export"))?.expect("deleted");
        let id = unfinished(tx.conn())?[0].id;
        folders_gone(tx, id)?;
        let left = unfinished(tx.conn())?;
        assert_eq!((left[0].erased, left[0].folders.len()), (false, 0));
        erased(tx, &[id], &[])?;
        assert_eq!(unfinished(tx.conn())?, []);
        Ok(())
    });
    tried.await.expect("tried");
}
