//! An older factory's database brought to reports: what each card's work had
//! come to is its outcome after.

use super::migrate;
use super::steps::MIGRATIONS;
use rusqlite::Connection;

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
