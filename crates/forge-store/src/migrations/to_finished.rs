//! An older factory's database brought to cards that are asked about once
//! nobody works on them: what you said is kept, and what you were asked is
//! asked anew.

use super::migrate;
use super::steps::MIGRATIONS;
use crate::card_arrivals;
use crate::cards::finished;
use forge_core::arrival::{Cause, Missed, Trouble};
use rusqlite::{Connection, params};

/// A card you're asked about when Forge is upgraded is due; one you
/// answered is only once work on it ends, and one in Done isn't. What was
/// done since your last no counts, also what went on as you said it.
#[test]
fn a_card_asked_about_before_is_still_due_and_an_answered_one_isnt() {
    let (_dir, conn) = upgraded(|conn| {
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
        asked(conn, 5, "pending", None, None);
        conn.execute("UPDATE cards SET column_key = 'done' WHERE number = 5", [])
            .unwrap();
        asked(conn, 99, "pending", None, None);
    });
    let ship = Some("ship".to_string());
    assert_eq!(
        kept(&conn),
        [
            (1, true, ship, 1),
            (2, false, None, 6),
            (3, false, None, 3),
            (4, false, None, 4),
            (5, false, None, 5),
        ]
    );
}

/// An open ask knew only its card's last run, and stood while another went
/// on. It ends, and its card is asked about as any other is: once it's
/// quiet, and about every run.
#[test]
fn an_open_ask_from_before_ends_and_comes_back_once_the_card_is_quiet() {
    let (_dir, conn) = upgraded(|conn| {
        ran(conn, 1, 1, Some(10));
        conn.execute("UPDATE runs SET tainted = 1", []).unwrap();
        ran(conn, 2, 1, Some(20));
        ran(conn, 3, 2, Some(10));
        ran(conn, 4, 2, None);
        conn.execute("UPDATE runs SET status = 'running' WHERE number = 4", [])
            .unwrap();
        for card in [1, 2] {
            asked(conn, card, "pending", None, None);
        }
    });
    let open = "SELECT COUNT(*) FROM approvals WHERE status != 'expired' OR resolved_at IS NULL";
    let open: i64 = conn.query_row(open, [], |r| r.get(0)).unwrap();
    assert_eq!(open, 0, "both ended");
    assert_eq!(finished::due(&conn).unwrap(), [1, 2]);
    let asks = |card| finished::to_ask_about(&conn, card).unwrap().is_some();
    assert!(asks(1));
    let runs = finished::work(&conn, 1).unwrap().runs;
    let tainted: Vec<_> = runs.iter().map(|run| (run.number, run.tainted)).collect();
    assert_eq!(tainted, [(1, true), (2, false)]);
    assert!(!asks(2), "a bot works on it");
    conn.execute("UPDATE runs SET status = 'completed'", [])
        .unwrap();
    assert!(asks(2));
}

/// Why work didn't come in was kept with the end an ask gives it, which would
/// be there twice as you're asked again.
#[test]
fn what_mends_a_check_loses_the_end_that_an_ask_gives_it() {
    let missed = |mends: Option<&str>| Missed {
        cause: Cause::Other(Trouble {
            said: "`x` couldn't be started".into(),
            mends: mends.map(String::from),
            ..Trouble::default()
        }),
        at_ms: 5,
        in_a_row: 1,
    };
    let before = [
        missed(Some("Change it with `c \"…\"`, or try again with `y`.")),
        missed(None),
        Missed {
            cause: Cause::Gone,
            ..missed(None)
        },
    ];
    let kept = before.clone();
    let (_dir, conn) = upgraded(move |conn| {
        for (card, missed) in (1..).zip(&kept) {
            conn.execute(
                "INSERT INTO card_arrivals (card, repository, tip, agreed_at, approval, step,
                     missed)
                 VALUES (?1, '/shop', 'aaa', 1, 1, '{\"step\":\"back\"}', ?2)",
                params![card, serde_json::to_string(missed).unwrap()],
            )
            .unwrap();
            // The ask that followed has it too.
            conn.execute(
                "INSERT INTO approvals (kind, status, payload, requested_by, created_at)
                 VALUES ('done', 'approved', json_object('card', ?1, 'missed', json(?2)), 'qa', 1)",
                params![card, serde_json::to_string(missed).unwrap()],
            )
            .unwrap();
        }
    });
    let asked = |card: i64| {
        let missed = "SELECT payload ->> '$.missed' FROM approvals
            WHERE payload ->> '$.card' = ?1";
        let missed: String = conn.query_row(missed, [card], |r| r.get(0)).unwrap();
        Some(serde_json::from_str::<Missed>(&missed).unwrap())
    };
    for card in 1..=3 {
        let kept = card_arrivals::of_card(&conn, card).unwrap().unwrap();
        assert_eq!(asked(card), kept.missed);
    }
    let now = |card| card_arrivals::of_card(&conn, card).unwrap().unwrap().missed;
    assert_eq!(now(1), Some(missed(Some("Change it with `c \"…\"`"))));
    assert_eq!([now(2), now(3)].map(Option::unwrap), before[1..]);
}

/// A database that `work` was done in before, upgraded, and the folder it's
/// in.
fn upgraded(work: impl FnOnce(&Connection)) -> (tempfile::TempDir, Connection) {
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
    (dir, conn)
}

/// What's kept of each card.
fn kept(conn: &Connection) -> Vec<(i64, bool, Option<String>, i64)> {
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
