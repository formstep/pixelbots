//! An older factory's database brought to cards that are asked about once
//! nobody works on them: what you were asked, or said, is kept.

use super::migrate;
use super::steps::MIGRATIONS;
use rusqlite::{Connection, params};

/// A card you're asked about when Forge is upgraded is asked about again if
/// work takes its ask away; one you answered, only once work on it ends. What
/// was done since your last no counts, also what went on as you said it.
#[test]
fn a_card_asked_about_before_is_still_due_and_an_answered_one_isnt() {
    let kept = kept(|conn| {
        for (n, card, finished) in [
            (1, 1, Some(10)),
            (2, 1, Some(30)),
            (3, 2, Some(10)),
            (4, 3, Some(30)),
            (5, 4, None),
            (6, 5, Some(10)),
        ] {
            ran(conn, n, card, finished);
        }
        asked(conn, 1, "rejected", Some(20), None);
        asked(conn, 1, "pending", None, Some("ship"));
        asked(conn, 2, "rejected", Some(20), None);
        asked(conn, 3, "approved", Some(40), None);
        asked(conn, 4, "rejected", Some(20), None);
        asked(conn, 99, "pending", None, None);
    });
    let ship = Some("ship".to_string());
    assert_eq!(
        kept,
        [
            (1, true, ship, 1),
            (2, false, None, 6),
            (3, false, None, 3),
            (4, false, None, 4),
        ]
    );
}

/// What's kept of each card, once a database that `work` was done in before
/// is upgraded.
fn kept(work: impl FnOnce(&Connection)) -> Vec<(i64, bool, Option<String>, i64)> {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
    for sql in &MIGRATIONS[..54] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", 54).unwrap();
    // Bare runs, without the channel and config they belong to.
    conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
    for card in 1..=5 {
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
        .prepare("SELECT card, due, workflow, answered_run FROM finished_cards ORDER BY card")
        .unwrap();
    let kept = kept
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap();
    kept.collect::<rusqlite::Result<_>>().unwrap()
}

/// The run `n`, asked for on `card`, that ended at `finished`.
fn ran(conn: &Connection, n: i64, card: i64, finished: Option<i64>) {
    conn.execute(
        "INSERT INTO runs (id, number, bot, channel, status, authorization, mode,
             workspace, root_id, config_snapshot, budget_tokens, created_at, updated_at,
             project, finished_at)
         VALUES ('r' || ?1, ?1, 'qa', '#' || ?2, 'completed', 'system', 'interactive', 'none',
             'r', 's', 1, 1, 1, 'app', ?3)",
        params![n, card, finished],
    )
    .unwrap();
}

/// You were asked whether `card` is done, and answered at `resolved`.
fn asked(
    conn: &Connection,
    card: i64,
    status: &str,
    resolved: Option<i64>,
    workflow: Option<&str>,
) {
    conn.execute(
        "INSERT INTO approvals (kind, status, payload, requested_by, created_at, resolved_at)
         VALUES ('done', ?1, json_object('card', ?2, 'workflow', ?3), 'qa', 1, ?4)",
        params![status, card, workflow, resolved],
    )
    .unwrap();
}
