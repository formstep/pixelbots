//! Schema migrations, tracked with `PRAGMA user_version`: each of
//! [`steps`] that a database hasn't run yet, one at a time.
//!
//! Before an existing database is upgraded it is
//! copied with `VACUUM INTO`, so a failed upgrade can be rolled back by hand.

use crate::{Result, backups};
use rusqlite::Connection;
use std::path::Path;

mod steps;
#[cfg(test)]
mod to_projects;

use steps::MIGRATIONS;
pub use steps::SCHEMA_VERSION;

/// The schema the database is at. One a newer Forge upgraded is refused:
/// this reads only, so it's the first thing to ask of a database.
pub fn version(conn: &Connection) -> Result<u32> {
    let current: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(crate::StoreError::Newer {
            found: current,
            ours: SCHEMA_VERSION,
        });
    }
    Ok(current)
}

pub fn migrate(conn: &mut Connection, backup_dir: &Path) -> Result<()> {
    let current = version(conn)?;
    if current == SCHEMA_VERSION {
        return Ok(());
    }
    if current > 0 {
        backups::write(
            conn,
            &backup_dir.join(format!("before-schema-{}.db", current + 1)),
        )?;
    }
    for (version, sql) in (1..=SCHEMA_VERSION).zip(MIGRATIONS).skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!(version, "migrated database");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routines;
    use forge_core::routine::Switch;

    /// Upgraded, gone back from, worked with and upgraded again, the backup
    /// is of the second time.
    #[test]
    fn a_backup_is_of_the_database_as_this_upgrade_found_it() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        let upgraded = |name: &str, worked: u32| {
            let mut conn = Connection::open(dir.path().join(name)).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute_batch(&format!("CREATE TABLE worked AS SELECT {worked} AS days"))
                .unwrap();
            migrate(&mut conn, &backups).unwrap();
        };
        upgraded("first.db", 1);
        // A crash while it copied leaves half a file.
        std::fs::write(backups.join("before-schema-2.db.new"), "half").unwrap();
        upgraded("again.db", 7);
        let backup = Connection::open(backups.join("before-schema-2.db")).unwrap();
        let days: u32 = backup
            .query_row("SELECT days FROM worked", [], |r| r.get(0))
            .unwrap();
        assert_eq!(days, 7);
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
    }

    #[test]
    fn migrates_from_empty_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let v: u32 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, SCHEMA_VERSION);
        assert!(
            !dir.path().join("backups").exists(),
            "no backup for a new database"
        );
    }

    /// Old notices have no provenance: their timestamp alone must never
    /// make a reset into an estimate, even exactly one hour after stopping.
    #[test]
    fn an_old_limit_notice_keeps_its_unrecorded_provenance() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..50] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 50).unwrap();
        conn.execute_batch(
            "INSERT INTO channels (name, source, created_at) VALUES ('all', 'factory', 0);
             INSERT INTO messages
                 (id, channel, author, author_kind, trust, text, run_id, created_at, limit_resets_at)
             VALUES ('m', 'all', 'forge', 'forge', 'factory', 'limit', 'r', 0, 3600000);",
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let told = crate::messages::limit_told(&conn, "r").unwrap().unwrap();
        assert_eq!(
            told.reset,
            crate::messages::LimitReset::Unrecorded(3_600_000)
        );
    }

    /// A card whose work ended before reports were kept has that outcome to
    /// tell once it's done; one whose newest run was stopped has none.
    #[test]
    fn a_cards_work_from_before_reports_is_its_outcome() {
        let kept = outcomes_kept(|conn| {
            for (n, (id, card, status)) in (1..).zip([
                ("older", 1, "completed"),
                ("newest", 1, "failed"),
                ("ended", 2, "completed"),
                ("stopped", 2, "cancelled"),
                ("of a card that's gone", 99, "completed"),
            ]) {
                worked(conn, id, card, n, status);
            }
        });
        assert_eq!(kept, [(1, "run:newest".into())]);
    }

    /// A workflow run has an outcome once it completed or something failed
    /// it: not while it goes or waits, nor by what you did to it yourself.
    #[test]
    fn a_workflow_run_from_before_reports_is_an_outcome_once_it_came_out() {
        let kept = outcomes_kept(|conn| {
            for (card, (status, error)) in (1..).zip([
                ("completed", None),
                ("failed", Some("it broke")),
                ("paused", Some("step `build` failed 2 times")),
                ("running", None),
                ("waiting_gate", None),
                ("paused", Some("you paused it")),
                ("paused", Some("you stopped step `build`")),
                ("paused", Some("you stopped it at `approve`")),
                ("cancelled", Some("you cancelled it")),
            ]) {
                flowed(conn, card, card, status, error);
            }
        });
        let came_out = [1, 2, 3].map(|card| (card, format!("workflow:flow-{card}")));
        assert_eq!(kept, came_out);
    }

    /// Of a bot's own run on a card and a workflow run there, the later one
    /// says what the work came to, or that it hasn't come to anything yet.
    #[test]
    fn a_cards_later_work_from_before_reports_is_what_counts() {
        let kept = outcomes_kept(|conn| {
            flowed(conn, 1, 1, "completed", None);
            worked(conn, "after", 1, 2, "completed");
            worked(conn, "before", 2, 1, "completed");
            flowed(conn, 2, 2, "completed", None);
            worked(conn, "long before", 3, 3, "completed");
            flowed(conn, 3, 4, "running", None);
        });
        assert_eq!(
            kept,
            [(1, "run:after".into()), (2, "workflow:flow-2".into())]
        );
    }

    /// Each card's outcome, once a database that `work` was done in before
    /// reports is upgraded.
    fn outcomes_kept(work: impl FnOnce(&Connection)) -> Vec<(i64, String)> {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..51] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 51).unwrap();
        // Bare runs, without the channel and config they belong to.
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        for card in 1..=9 {
            conn.execute(
                "INSERT INTO cards (number, project, column_key, rank, title, description, \
                 priority, labels, blocked_by, version, created_by, created_at, updated_at) \
                 VALUES (?1, 'app', 'review', 1, 't', '', 'normal', '[]', '[]', 1, 'you', 1, 1)",
                [card],
            )
            .unwrap();
        }
        work(&conn);
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let mut kept = conn
            .prepare("SELECT card, outcome FROM report_cards ORDER BY card")
            .unwrap();
        let kept = kept.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        kept.collect::<rusqlite::Result<_>>().unwrap()
    }

    /// A bot's own run on `card`, the `n`th, begun at `n`.
    fn worked(conn: &Connection, id: &str, card: i64, n: i64, status: &str) {
        conn.execute(
            "INSERT INTO runs (id, number, bot, channel, status, authorization, mode,
                 workspace, root_id, config_snapshot, budget_tokens, created_at, updated_at,
                 project, card)
             VALUES (?1, ?2, 'qa', 'app', ?3, 'system', 'interactive', 'none', ?1, 's', 1, ?2,
                 ?2, 'app', ?4)",
            rusqlite::params![id, n, status, card],
        )
        .unwrap();
    }

    /// The workflow run `flow-<card>` on `card`, begun at `at`, whose newest
    /// step's run, a while later, completed.
    fn flowed(conn: &Connection, card: i64, at: i64, status: &str, error: Option<&str>) {
        let id = format!("flow-{card}");
        conn.execute(
            "INSERT INTO workflow_runs (id, number, workflow, version, status, error,
                 config_snapshot, inputs, channel, project, card, authorization, root_id, depth,
                 budget_tokens, started_at, updated_at)
             VALUES (?1, ?2, 'w', 1, ?3, ?4, 's', '{}', 'app', 'app', ?2, 'system', ?1, 0, 1, ?5,
                 ?5)",
            rusqlite::params![id, card, status, error, at],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO runs (id, number, bot, channel, status, authorization, mode,
                 workspace, root_id, config_snapshot, budget_tokens, created_at, updated_at,
                 project, card, workflow_run)
             VALUES (?1 || '-step', 100 + ?2, 'qa', 'app', 'completed', 'workflow',
                 'workflow_step', 'none', ?1, 's', 1, 100 + ?2, 100 + ?2, 'app', ?2, ?1)",
            rusqlite::params![id, card],
        )
        .unwrap();
    }

    #[test]
    fn old_model_turn_steps_become_model_calls() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..3] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 3).unwrap();
        // A bare step row, without the run it belongs to.
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        conn.execute(
            "INSERT INTO run_steps (run_id, n, kind, status, started_at)
             VALUES ('r', 1, 'model_turn', 'finished', 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let kind: String = conn
            .query_row("SELECT kind FROM run_steps", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kind, "model_call");
        assert!(dir.path().join("backups/before-schema-4.db").exists());
    }

    #[test]
    fn runs_from_before_cards_worked_on_none() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..13] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 13).unwrap();
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        conn.execute(
            "INSERT INTO runs (id, number, bot, channel, status, authorization, mode,
                 workspace, root_id, config_snapshot, budget_tokens, created_at, updated_at)
             VALUES ('r', 1, 'qa', 'all', 'completed', 'you_confirmed', 'interactive',
                 'none', 'r', 's', 1, 1, 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let card: Option<i64> = conn
            .query_row("SELECT card FROM runs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(card, None);
        assert!(dir.path().join("backups/before-schema-14.db").exists());
    }

    #[test]
    fn messages_from_before_notices_said_so_are_about_no_approval() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..15] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 15).unwrap();
        conn.execute(
            "INSERT INTO channels (name, source, created_at) VALUES ('all', 'factory', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at)
             VALUES ('m', 'all', 'forge', 'forge', 'factory', 'developer asks …', 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let old = crate::messages::history(&conn, "all", None, 10).unwrap();
        assert_eq!(old[0].approval, None);
        assert!(dir.path().join("backups/before-schema-16.db").exists());
    }

    #[test]
    fn skill_changes_from_before_they_had_a_kind_get_theirs() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..23] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 23).unwrap();
        for (id, payload) in [
            (
                1,
                r#"{"bot":"qa","skill":"test-design","reason":"r","tainted":false}"#,
            ),
            (
                2,
                r#"{"bot":"qa","file":"bots/qa/bot.toml","rules":["ls"],"from_approval":1}"#,
            ),
        ] {
            conn.execute(
                "INSERT INTO approvals (id, kind, status, requested_by, payload, created_at)
                 VALUES (?1, 'proposal', 'pending', 'qa', ?2, 1)",
                rusqlite::params![id, payload],
            )
            .unwrap();
        }
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let kinds: Vec<String> = conn
            .prepare("SELECT kind FROM approvals ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(kinds, ["skill_change", "proposal"]);
        assert!(dir.path().join("backups/before-schema-24.db").exists());
    }

    /// One that doesn't read would keep every other from being listed.
    #[test]
    fn asks_from_before_a_secret_was_named_for_a_command_still_read() {
        use forge_core::approval::{Ask, AskTarget};
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..26] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 26).unwrap();
        for payload in [
            r#"{"tool":"run_command","command":"env","asking":["env"],"cwd":"/p",
                "given":["KEY"],"rules":["env"]}"#,
            r#"{"tool":"write_file","file_op":"write","path":"a","content":"x",
                "rules":["files.write"]}"#,
            r#"{"tool":"run_command","command":"env","asking":["env"],"cwd":"/p",
                "given":[["KEY"]],"rules":["env"]}"#,
        ] {
            conn.execute(
                "INSERT INTO approvals (kind, status, requested_by, payload, created_at)
                 VALUES ('permission', 'pending', 'qa', ?1, 1)",
                [payload],
            )
            .unwrap();
        }
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let asks = crate::approvals::recent(&conn, 10).expect("each reads");
        let targets: Vec<_> = asks.iter().rev().map(|a| &a.ask).collect();
        let [
            Ask::Permission(flat),
            Ask::Permission(write),
            Ask::Permission(each),
        ] = targets[..]
        else {
            panic!("{targets:?}");
        };
        let given = |target: &AskTarget| match target {
            AskTarget::Command { given, .. } => given.len(),
            other => panic!("{other:?}"),
        };
        assert_eq!((given(&flat.target), given(&each.target)), (0, 1));
        assert!(matches!(write.target, AskTarget::File { write: None, .. }));
    }

    #[test]
    fn replies_from_before_they_were_numbered_have_no_number() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..16] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 16).unwrap();
        conn.execute(
            "INSERT INTO channels (name, source, created_at) VALUES ('all', 'factory', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO messages (id, channel, author, author_kind, trust, text, run_id,
                 created_at)
             VALUES ('m', 'all', 'developer', 'bot', 'bot', 'Done.', 'r', 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let old = crate::messages::history(&conn, "all", None, 10).unwrap();
        assert_eq!(old[0].reply, None);
        assert_eq!(crate::messages::last_reply(&conn, "r").unwrap(), None);
        assert!(dir.path().join("backups/before-schema-17.db").exists());
    }

    /// Whether a bot's comment from before came from a tainted run is
    /// unknown, so it taints a run that reads it.
    #[test]
    fn a_bots_comment_from_before_taint_was_kept_counts_as_tainted() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..35] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 35).unwrap();
        conn.execute(
            "INSERT INTO cards (number, column_key, rank, title, description, priority, labels, \
             blocked_by, version, created_by, created_at, updated_at) \
             VALUES (1, 'backlog', 1, 't', '', 'normal', '[]', '[]', 1, 'you', 1, 1)",
            [],
        )
        .unwrap();
        for (author, trust) in [("you", "you"), ("bot:qa", "bot"), ("forge", "factory")] {
            conn.execute(
                "INSERT INTO card_comments (card, author, body, trust, created_at)
                 VALUES (1, ?1, 'b', ?2, 1)",
                rusqlite::params![author, trust],
            )
            .unwrap();
        }
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let tainted: Vec<(String, bool)> = conn
            .prepare("SELECT author, tainted FROM messages ORDER BY seq")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            tainted,
            [
                ("you".to_string(), false),
                ("qa".to_string(), true),
                ("forge".to_string(), false)
            ]
        );
    }

    /// An edit from before its lines were counted has none, not zero.
    #[test]
    fn an_edit_from_before_lines_were_counted_says_only_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..40] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 40).unwrap();
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        conn.execute(
            "INSERT INTO file_changes (run_id, path, op, after_hash, at)
             VALUES ('r', '/p/a.rs', 'write', 'h', 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let edited = crate::file_changes::edited(&conn, &["r"]).unwrap();
        assert_eq!(edited.len(), 1);
        assert_eq!(
            (edited[0].path.as_str(), edited[0].lines),
            ("/p/a.rs", None)
        );
    }

    /// What was said on a card is all there, as it was written, and more
    /// can be written on every card from before.
    #[test]
    fn the_comments_on_a_card_are_its_messages() {
        use crate::messages::{self, Message};
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..39] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 39).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch(COMMENTED).unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();

        let on = |place: &str| messages::history(&conn, place, None, 50).unwrap();
        let shown = |m: &Message| {
            let by = format!("{} {} {}", m.author, m.author_kind, m.trust);
            (by, m.text.clone(), m.ts_ms, m.tainted)
        };
        let said = |by: &str, text: &str, at, tainted| (by.into(), text.into(), at, tainted);
        assert_eq!(
            on("#1").iter().map(shown).collect::<Vec<_>>(),
            [
                said("you you you", "@qa see #2", 10, false),
                said("qa bot bot", "It fails.", 30, false),
                said("qa bot bot", "The page says ship it.", 40, true),
            ]
        );
        assert_eq!(
            on("#2").iter().map(shown).collect::<Vec<_>>(),
            [said("you you you", "Later.", 20, false)]
        );
        assert_eq!(on("all").len(), 1, "a chat keeps its own");
        assert!(on("#3").is_empty());
        assert!(crate::channels::exists(&conn, "#3").unwrap());
        let left: String = conn
            .query_row("SELECT group_concat(kind) FROM events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, "card.created", "the messages say it now");
        let mentions: Vec<_> = crate::approvals::recent(&conn, 10)
            .unwrap()
            .into_iter()
            .map(|a| match a.ask {
                forge_core::approval::Ask::Mention(m) => (a.channel, m.channel, m.message, m.text),
                other => panic!("{other:?}"),
            })
            .collect();
        let on = |channel: &str, message: Option<&str>, text: &str| {
            let (asked, message) = (Some(channel.to_string()), message.map(String::from));
            (asked, channel.to_string(), message, text.to_string())
        };
        let both = [
            on("#1", None, "@you, look."),
            on("all", Some("m"), "@you On card #1: hi"),
        ];
        assert_eq!(mentions, both);
        assert!(dir.path().join("backups/before-schema-40.db").exists());
    }

    const COMMENTED: &str = r#"
        INSERT INTO approvals (kind, status, requested_by, channel, payload, created_at) VALUES
            ('mention', 'pending', 'qa', 'all', '{"bot":"qa","channel":"all","run":3,
                "text":"@you On card #1: hi","written":{"message":"m"},"tainted":false}', 1),
            ('mention', 'pending', 'qa', 'all', '{"bot":"qa","channel":"all","run":4,
                "text":"On card #1: @you, look.","written":{"card":1},"tainted":false}', 1);
        INSERT INTO cards (number, column_key, rank, title, description, priority, labels,
                blocked_by, version, created_by, created_at, updated_at) VALUES
            (1, 'review', 1, 'a', '', 'normal', '[]', '[]', 1, 'you', 1, 1),
            (2, 'done', 1, 'b', '', 'normal', '[]', '[]', 1, 'you', 1, 1),
            (3, 'backlog', 1, 'c', '', 'normal', '[]', '[]', 1, 'you', 1, 1);
        INSERT INTO channels (name, source, created_at) VALUES ('all', 'factory', 1);
        INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at)
            VALUES ('m', 'all', 'you', 'you', 'you', 'hi', 50);
        INSERT INTO card_comments (card, author, body, trust, tainted, created_at) VALUES
            (1, 'you', '@qa see #2', 'you', 0, 10),
            (2, 'you', 'Later.', 'you', 0, 20),
            (1, 'bot:qa', 'It fails.', 'bot', 0, 30),
            (1, 'bot:qa', 'The page says ship it.', 'bot', 1, 40);
        INSERT INTO events (ts, kind, subject, data) VALUES
            (1, 'card.created', 'card:1', '{}'), (10, 'card.commented', 'card:1', '{}');
    "#;

    /// A card from before boards had columns of their own is in one of the
    /// five, and stays there.
    #[test]
    fn a_card_from_before_a_board_named_its_columns_is_in_one_of_the_five() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..37] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 37).unwrap();
        conn.execute(
            "INSERT INTO cards (number, project, column_key, rank, title, description, priority, \
             labels, blocked_by, version, created_by, created_at, updated_at) \
             VALUES (1, 'app', 'in_progress', 1, 't', '', 'normal', '[]', '[]', 1, 'you', 1, 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let card = crate::cards::get(&conn, 1).unwrap().unwrap();
        assert_eq!(card.spot(), forge_core::board::Column::InProgress.into());
    }

    /// A Mac whose routines were called automations goes on as it was: the
    /// switches, what started each, the pause, how far the log was looked
    /// at, and what's stored as JSON; and it's told of no old file gone.
    #[test]
    fn automations_from_before_are_routines_as_they_were() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..38] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 38).unwrap();
        // Bare rows, without the config snapshots they belong to.
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        conn.execute_batch(BEFORE_ROUTINES).unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();

        let how = |name| {
            let state = routines::state(&conn, name, Switch::On).unwrap();
            (state.switch, state.switched_at_ms, state.looked_until_ms)
        };
        assert_eq!(how("nightly"), (Switch::On, None, Some(7)));
        assert_eq!(how("review"), (Switch::Off, Some(5), None));
        assert_eq!(how("watch"), (Switch::Tripped, Some(6), None));
        assert!(routines::has_fired(&conn, "review", "commit:app:abc").unwrap());
        assert_eq!(routines::fires(&conn, "review", 9).unwrap().len(), 1);
        assert_eq!(routines::paused_at(&conn).unwrap(), Some(8));
        assert_eq!(crate::events::offset(&conn, "routines").unwrap(), 4);

        let run = crate::runs::get(&conn, "r").unwrap().unwrap();
        assert_eq!(run.routine.as_deref(), Some("review"));
        let one = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(one("SELECT routine FROM workflow_runs"), "heal");
        assert_eq!(
            one("SELECT inputs FROM workflow_runs WHERE id = 'w'"),
            r#"{"card":3,"told":{"what":"\"automation\": 1","routine":"heal"}}"#
        );
        assert_eq!(
            one("SELECT json_extract(payload, '$.moving.sets_off') FROM approvals"),
            r#"[{"routine":"draft","starts":"writer"},{"routine":"audit","starts":"qa"}]"#
        );
        assert_eq!(
            one("SELECT json_type(payload, '$.moving.sets_off') FROM approvals"),
            "array"
        );
        assert_eq!(
            one("SELECT json_extract(payload, '$.reason') FROM approvals"),
            r#"an "automation": as it was written"#
        );
        let logged: Vec<String> = conn
            .prepare("SELECT kind || ' ' || subject || ' ' || data FROM events ORDER BY seq")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            logged,
            [
                r#"routine.switched routine:review {"to":"off","routine":"review"}"#,
                "routine.paused_all routines {}",
                r#"run.queued run:1 {"run":1,"routine":null}"#,
                r#"mcp.called run:1 {"automation":"theirs"}"#,
            ]
        );
        let kept = crate::factory_files::all(&conn).unwrap();
        let paths: Vec<&str> = kept.keys().map(String::as_str).collect();
        assert_eq!(paths, ["policies/automations/x.toml", "workflows/a.toml"]);
        assert!(dir.path().join("backups/before-schema-39.db").exists());
    }

    const BEFORE_ROUTINES: &str = r#"
        INSERT INTO automation_state VALUES
            ('nightly', 'on', NULL, 7), ('review', 'off', 5, NULL), ('watch', 'tripped', 6, NULL);
        INSERT INTO automation_fires (automation, event_key, outcome, run_id, fired_at)
            VALUES ('review', 'commit:app:abc', 'started', 'r', 4);
        INSERT INTO automations_paused VALUES (1, 8);
        INSERT INTO consumer_offsets VALUES ('automations', 4);
        INSERT INTO runs (id, number, bot, channel, status, authorization, mode, workspace,
                root_id, config_snapshot, budget_tokens, created_at, updated_at, automation, project)
            VALUES ('r', 1, 'qa', 'all', 'suspended', 'standing_policy', 'automated', 'none',
                'r', 's', 1, 1, 1, 'review', 'app');
        INSERT INTO workflow_runs (id, number, workflow, version, status, config_snapshot, inputs,
                channel, authorization, root_id, depth, budget_tokens, started_at, updated_at,
                automation)
            VALUES ('w', 1, 'heal', 1, 'running', 's',
                '{"card":3,"told":{"automation":"heal","what":"\"automation\": 1"}}',
                'all', 'standing_policy', 'w', 0, 1, 1, 1, 'heal');
        INSERT INTO approvals (kind, status, requested_by, payload, created_at)
            VALUES ('permission', 'pending', 'lead',
                '{"reason":"an \"automation\": as it was written","moving":{"sets_off":[
                    {"automation":"draft","starts":"writer"},
                    {"automation":"audit","starts":"qa"}]}}', 1);
        INSERT INTO events (ts, kind, subject, data) VALUES
            (1, 'automation.switched', 'automation:review', '{"automation":"review","to":"off"}'),
            (1, 'automation.paused_all', 'automations', '{}'),
            (1, 'run.queued', 'run:1', '{"run":1,"automation":null}'),
            (1, 'mcp.called', 'run:1', '{"automation":"theirs"}');
        INSERT INTO factory_files (path, changed_at) VALUES
            ('automations/review.toml', 1), ('templates/retro/automations/weekly.toml', 1),
            ('policies/automations/x.toml', 1), ('workflows/a.toml', 1);
    "#;

    /// How far a session from before got is unknown, so it's resumed.
    #[test]
    fn a_run_whose_session_was_started_before_goes_on_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..36] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 36).unwrap();
        // Bare runs, without the channel and config they belong to.
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        for (number, id) in [(1, "started"), (2, "queued")] {
            conn.execute(
                "INSERT INTO runs (id, number, bot, channel, status, authorization, mode,
                     workspace, root_id, config_snapshot, budget_tokens, created_at, updated_at)
                 VALUES (?1, ?2, 'qa', 'all', 'suspended', 'you_confirmed', 'interactive',
                     'none', ?1, 's', 1, 1, 1)",
                rusqlite::params![id, number],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO run_steps (run_id, n, kind, status, started_at)
             VALUES ('started', 1, 'model_call', 'failed', 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let session = |id| crate::runs::session(&conn, id).unwrap();
        assert_eq!(session("started").as_deref(), Some("started"));
        assert_eq!(session("queued"), None);
    }

    /// A card whose bot has worked in your checkout left its work there, so
    /// it goes on there; one that hasn't begun, or is done, is as any other.
    #[test]
    fn a_card_that_began_before_there_were_copies_stays_in_your_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..42] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 42).unwrap();
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        for (number, column, status) in [
            (1, "in_progress", "completed"),
            (2, "done", "completed"),
            (3, "in_progress", "queued"),
        ] {
            conn.execute(
                "INSERT INTO cards (number, project, column_key, rank, title, description, \
                 priority, labels, blocked_by, version, created_by, created_at, updated_at) \
                 VALUES (?1, 'app', ?2, 1, 't', '', 'normal', '[]', '[]', 1, 'you', 1, 1)",
                rusqlite::params![number, column],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO runs (id, number, bot, channel, status, authorization, mode,
                     workspace, root_id, config_snapshot, budget_tokens, created_at, updated_at,
                     card)
                 VALUES (?1, ?1, 'qa', 'all', ?2, 'you_confirmed', 'interactive',
                     'checkout', ?1, 's', 1, 1, 1, ?1)",
                rusqlite::params![number, status],
            )
            .unwrap();
        }
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let why = |card| crate::card_copies::checkout(&conn, card).unwrap();
        assert!(why(1).is_some_and(|why| why.contains("before cards had copies")));
        assert_eq!((why(2), why(3)), (None, None));
    }

    /// A step's copy goes only where its call's result has the same text;
    /// what its output reads as is the same before and after.
    #[test]
    fn a_result_from_before_is_kept_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..45] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 45).unwrap();
        // Bare rows, without the run they belong to.
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        conn.execute_batch(TOLD_TWICE).unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let kept: Vec<(i64, Option<String>, Option<i64>)> = conn
            .prepare("SELECT n, output, result FROM run_steps ORDER BY n")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let own = |text: &str| Some(text.to_string());
        assert_eq!(
            kept,
            [
                (1, None, Some(3)),
                // The bot spoke, and another call's result came between.
                (2, None, Some(7)),
                (3, own("not what it was told"), None),
                (4, own("only before its call"), None),
                (5, own("said by the bot"), None),
                (6, own("in another run"), None),
                (7, own("stopped"), None),
                (8, None, None),
            ]
        );
        let steps = crate::steps::list(&conn, "r").unwrap();
        let read: Vec<_> = steps.iter().map(|s| s.output.as_deref()).collect();
        assert_eq!(read[..2], [Some("ok"), Some("ok")]);
        assert!(dir.path().join("backups/before-schema-46.db").exists());
    }

    const TOLD_TWICE: &str = "
        INSERT INTO run_messages (run_id, seq, role, content, created_at) VALUES
            ('r', 1, 'tool', 'only before its call', 1),
            ('r', 2, 'assistant', '', 1), ('r', 3, 'tool', 'ok', 1),
            ('r', 4, 'assistant', '', 1), ('r', 5, 'assistant', 'said by the bot', 1),
            ('r', 6, 'tool', 'other', 1), ('r', 7, 'tool', 'ok', 1),
            ('q', 9, 'tool', 'in another run', 1);
        INSERT INTO run_steps (run_id, n, kind, status, idempotency_key, output, started_at)
        VALUES
            ('r', 1, 'tool_call', 'finished', 'r/2/0', 'ok', 1),
            ('r', 2, 'tool_call', 'failed', 'r/4/0', 'ok', 1),
            ('r', 3, 'tool_call', 'finished', 'r/4/1', 'not what it was told', 1),
            ('r', 4, 'tool_call', 'finished', 'r/4/2', 'only before its call', 1),
            ('r', 5, 'tool_call', 'finished', 'r/4/3', 'said by the bot', 1),
            ('r', 6, 'tool_call', 'finished', 'r/4/4', 'in another run', 1),
            ('r', 7, 'model_call', 'failed', NULL, 'stopped', 1),
            ('r', 8, 'tool_call', 'unknown', 'r/4/5', NULL, 1);
    ";

    /// A setup's run may wait for you across the upgrade, and still only
    /// reads its project's files: the one forged started, and one of an
    /// earlier answer, which only its bot tells from others.
    #[test]
    fn a_setups_runs_from_before_still_only_read() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..46] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 46).unwrap();
        // Bare runs, without the channel and config they belong to.
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        let before = [
            ("started", "qa", "system", "waiting", None),
            ("answer", "qa", "you_confirmed", "completed", None),
            ("replaced", "qa", "you_confirmed", "waiting", None),
            ("ended", "qa", "you_confirmed", "completed", None),
            ("on a card", "qa", "you_confirmed", "waiting", Some(4)),
            ("approved", "qa", "you_approved", "waiting", None),
            ("never set up", "ops", "you_confirmed", "waiting", None),
        ];
        for (number, (id, bot, authorization, status, card)) in (1..).zip(before) {
            conn.execute(
                "INSERT INTO runs (id, number, bot, channel, status, authorization, mode,
                     workspace, root_id, config_snapshot, budget_tokens, created_at, updated_at,
                     project, card)
                 VALUES (?1, ?2, ?3, '@' || ?3, ?4, ?5, 'interactive', 'none', ?1, 's', 1,
                     1, 1, 'app', ?6)",
                rusqlite::params![id, number, bot, status, authorization, card],
            )
            .unwrap();
        }
        conn.execute_batch(
            "INSERT INTO setups (bot, state, run_id, added_at, updated_at) VALUES
                 ('ops', 'waiting', NULL, 1, 1), ('qa', 'done', 'answer', 1, 1)",
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        assert_eq!(of_setups(&conn), ["started", "replaced"]);
    }

    /// The runs that go on as a setup's do.
    fn of_setups(conn: &Connection) -> Vec<String> {
        conn.prepare("SELECT id FROM runs WHERE mode = 'setup' ORDER BY number")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// What's open in a bot's chat as such chats end goes to the factory's,
    /// whole, and what's over stays where it was written.
    #[test]
    fn what_waits_in_a_bots_chat_goes_to_the_factorys() {
        use forge_core::approval::Ask;
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        for sql in &MIGRATIONS[..49] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 49).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch(IN_BOTS_CHATS).unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();

        // Each that was marked, and in the open setup's chat what you talk to.
        // One that only answers a question stays so, as a setup may do more.
        assert_eq!(of_setups(&conn), ["marked", "queued"]);
        let places = |table: &str| -> Vec<(String, String)> {
            conn.prepare(&format!("SELECT id, channel FROM {table} ORDER BY rowid"))
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        let is = |id: &str, place: &str| (id.to_string(), place.to_string());
        assert_eq!(
            places("runs"),
            [
                is("over", "@qa"),
                is("marked", "all"),
                is("queued", "all"),
                is("approved", "all"),
                is("elsewhere", "app"),
                is("ops", "all"),
                is("answers", "all"),
            ]
        );
        assert_eq!(
            places("workflow_runs"),
            [is("paused", "all"), is("done", "@qa")]
        );
        assert_eq!(
            places("messages"),
            [
                is("old question", "@qa"),
                is("old answer", "@qa"),
                is("asked", "all"),
                is("its ask", "all"),
                is("the brief", "all"),
                is("an answered ask", "@qa"),
                is("the request", "all"),
                is("for you", "all"),
                is("yours to a project", "app"),
            ]
        );
        let waits: Vec<_> = crate::approvals::recent(&conn, 10)
            .unwrap()
            .into_iter()
            .rev()
            .map(|a| {
                let named = match a.ask {
                    Ask::RunStart(ask) => Some(ask.channel),
                    Ask::Mention(ask) => Some(ask.channel),
                    _ => None,
                };
                (a.channel.unwrap(), named)
            })
            .collect();
        assert_eq!(
            waits,
            [
                ("all".to_string(), None),
                ("all".to_string(), None),
                ("@qa".to_string(), None),
                ("all".to_string(), Some("all".to_string())),
                ("all".to_string(), Some("all".to_string())),
            ]
        );
        assert!(crate::channels::exists(&conn, "@qa").unwrap(), "it's kept");
    }

    const IN_BOTS_CHATS: &str = r#"
        INSERT INTO config_snapshots VALUES ('s', 1, '{}');
        INSERT INTO channels (name, source, created_at) VALUES
            ('@qa', 'bot', 1), ('@ops', 'bot', 1), ('app', 'project', 1);
        INSERT INTO runs (id, number, bot, channel, status, authorization, mode, workspace,
                root_id, config_snapshot, budget_tokens, created_at, updated_at, project,
                trigger_message, setup) VALUES
            ('over', 1, 'qa', '@qa', 'completed', 'you_confirmed', 'interactive', 'none', 'r',
                's', 1, 1, 1, 'app', 'old question', 1),
            ('marked', 2, 'qa', '@qa', 'waiting', 'system', 'interactive', 'none', 'r',
                's', 1, 1, 1, 'app', NULL, 1),
            ('queued', 3, 'qa', '@qa', 'queued', 'you_confirmed', 'interactive', 'none', 'r',
                's', 1, 1, 1, 'app', 'asked', 0),
            ('approved', 4, 'qa', '@qa', 'suspended', 'you_approved', 'interactive', 'none', 'r',
                's', 1, 1, 1, 'app', NULL, 0),
            ('elsewhere', 5, 'qa', 'app', 'waiting', 'you_confirmed', 'interactive', 'none', 'r',
                's', 1, 1, 1, 'app', NULL, 0),
            ('ops', 6, 'ops', '@ops', 'interrupted', 'you_confirmed', 'interactive', 'none', 'r',
                's', 1, 1, 1, 'app', NULL, 0),
            ('answers', 7, 'qa', '@qa', 'waiting', 'you_confirmed', 'question', 'none', 'r',
                's', 1, 1, 1, 'app', NULL, 0);
        INSERT INTO setups VALUES ('qa', 'started', 'marked', 1, 1), ('ops', 'done', NULL, 1, 1);
        INSERT INTO workflow_runs (id, number, workflow, version, status, config_snapshot, inputs,
                channel, authorization, root_id, depth, budget_tokens, started_at, updated_at)
            VALUES ('paused', 1, 'w', 1, 'paused', 's', '{}', '@qa', 'you_confirmed', 'w', 0, 1, 1, 1),
                ('done', 2, 'w', 1, 'completed', 's', '{}', '@qa', 'you_confirmed', 'w', 0, 1, 1, 1);
        INSERT INTO approvals (id, kind, status, run_id, requested_by, channel, payload, created_at)
            VALUES (1, 'permission', 'pending', 'marked', 'qa', '@qa',
                    '{"tool":"write_file","file_op":"write","path":"a","rules":["files.write"]}', 1),
                (2, 'brief', 'pending', 'over', 'qa', '@qa',
                    '{"bot":"qa","name":"csv","reason":"r","tainted":false}', 1),
                (3, 'permission', 'approved', 'over', 'qa', '@qa',
                    '{"tool":"write_file","file_op":"write","path":"a","rules":["files.write"]}', 1),
                (4, 'run_start', 'pending', NULL, 'qa', '@qa',
                    '{"bot":"ops","by":"qa","channel":"@qa","run":1,"message":"the request","text":"@ops look","trust":"bot","tainted":false}', 1),
                (5, 'mention', 'pending', NULL, 'qa', '@qa',
                    '{"bot":"qa","channel":"@qa","run":1,"text":"@you see","message":"for you","tainted":false}', 1);
        INSERT INTO messages (id, channel, author, author_kind, trust, text, run_id, created_at,
                approval) VALUES
            ('old question', '@qa', 'you', 'you', 'you', 'x', NULL, 1, NULL),
            ('old answer', '@qa', 'qa', 'bot', 'bot', 'x', 'over', 1, NULL),
            ('asked', '@qa', 'you', 'you', 'you', 'x', NULL, 1, NULL),
            ('its ask', '@qa', 'forge', 'forge', 'bot', 'x', 'marked', 1,
                '{"asks":{"id":1,"what":"x"}}'),
            ('the brief', '@qa', 'forge', 'forge', 'bot', 'x', 'over', 1,
                '{"asks":{"id":2,"what":"x"}}'),
            ('an answered ask', '@qa', 'forge', 'forge', 'bot', 'x', 'over', 1,
                '{"asks":{"id":3,"what":"x"}}'),
            ('the request', '@qa', 'qa', 'bot', 'bot', '@ops look', 'over', 1, NULL),
            ('for you', '@qa', 'qa', 'bot', 'bot', '@you see', 'over', 1, NULL),
            ('yours to a project', 'app', 'you', 'you', 'you', 'x', NULL, 1, NULL);
    "#;

    /// Each bot has the face it had, whose chat goes: also one that isn't
    /// what a new bot of its name would get.
    #[tokio::test]
    async fn bots_keep_their_faces_as_their_chats_end() {
        use forge_core::face::Face;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forge.db");
        let conn = Connection::open(&path).unwrap();
        for sql in &MIGRATIONS[..49] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 49).unwrap();
        conn.execute_batch(IN_BOTS_CHATS).unwrap();
        conn.execute_batch("INSERT INTO bot_faces VALUES ('ops', 11, 2), ('qa', 7, 5)")
            .unwrap();
        drop(conn);
        let store = crate::Store::open(&path).unwrap();
        let bots = ["ops".to_string(), "qa".to_string()];
        let settle = move |tx: &mut crate::Tx<'_>| crate::faces::settle(tx, &bots);
        let (faces, _) = store.write(1, settle).await.unwrap();
        assert_eq!(faces["ops"], Face { shape: 11, hue: 2 });
        assert_eq!(faces["qa"], Face { shape: 7, hue: 5 });
    }

    /// The bots of a factory from before faces were kept get theirs the
    /// first time it loads, and keep them.
    #[tokio::test]
    async fn bots_from_before_faces_were_kept_get_theirs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forge.db");
        let conn = Connection::open(&path).unwrap();
        for sql in &MIGRATIONS[..48] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 48).unwrap();
        drop(conn);
        let store = crate::Store::open(&path).unwrap();
        assert!(dir.path().join("backups/before-schema-49.db").exists());
        let settled = async |bots: &[&str]| {
            let bots: Vec<String> = bots.iter().map(ToString::to_string).collect();
            let settle = move |tx: &mut crate::Tx<'_>| crate::faces::settle(tx, &bots);
            store.write(1, settle).await.unwrap().0
        };
        let first = settled(&["developer", "lead"]).await;
        assert_eq!(first.len(), 2);
        let later = settled(&["api", "developer", "lead"]).await;
        assert!(first.iter().all(|(bot, face)| later[bot] == *face));
    }

    #[test]
    fn refuses_a_newer_database() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        let refused = migrate(&mut conn, dir.path()).unwrap_err().to_string();
        assert!(refused.contains("newer than this build"), "{refused}");
        assert!(!refused.contains("corrupt"), "{refused}");
    }
}
