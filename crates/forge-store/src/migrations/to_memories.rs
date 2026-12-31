//! An older factory's memories brought to what they say of themselves now:
//! whose they are, and how one that's gone went (ADR 67).

use super::migrate;
use super::steps::MIGRATIONS;
use rusqlite::Connection;

/// Its run has a project, which may be one it was only given later. Yours
/// had no run, and is for every project; one of a bot's that you edited is
/// still the bot's.
#[test]
fn a_memory_from_before_projects_were_kept_is_of_none_unless_its_yours() {
    use crate::memories::Whose;
    let dir = tempfile::tempdir().unwrap();
    let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
    for sql in &MIGRATIONS[..52] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", 52).unwrap();
    // A bare run, without the channel and config it belongs to.
    conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
    conn.execute_batch(
        "INSERT INTO runs (id, number, bot, channel, status, authorization, mode,
             workspace, root_id, config_snapshot, budget_tokens, created_at, updated_at,
             project)
         VALUES ('r', 1, 'qa', 'all', 'completed', 'you_confirmed', 'interactive',
             'none', 'r', 's', 1, 1, 1, 'shop');
         INSERT INTO memories (bot_id, user_actor_id, body, tags, source_run_id, tainted,
             created_by, created_at, updated_at)
         VALUES ('qa', NULL, 'Seed it.', '', 'r', 0, 'bot', 1, 4),
             ('qa', 'onur', 'Seed it first.', '', 'r', 0, 'bot', 1, 3),
             ('qa', 'onur', 'Say what you ran.', '', NULL, 0, 'you', 1, 2);",
    )
    .unwrap();
    migrate(&mut conn, &dir.path().join("backups")).unwrap();
    let kept = crate::memories::list(&conn, "qa", 10).unwrap();
    let whose: Vec<_> = kept.into_iter().map(|m| (m.run, m.whose)).collect();
    assert_eq!(
        whose,
        [
            (Some(1), Whose::NotKnown),
            (Some(1), Whose::NotKnown),
            (None, Whose::EveryProject),
        ]
    );
}

/// One that names its project stays that project's (ADR 67).
#[test]
fn a_memory_that_names_its_project_stays_that_projects() {
    use crate::memories::Whose;
    let dir = tempfile::tempdir().unwrap();
    let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
    for sql in &MIGRATIONS[..55] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", 55).unwrap();
    conn.execute_batch(
        "INSERT INTO memories (bot_id, body, tags, tainted, created_by, created_at,
             updated_at, project)
         VALUES ('qa', 'Seed it.', '', 0, 'bot', 1, 1, 'shop');",
    )
    .unwrap();
    migrate(&mut conn, &dir.path().join("backups")).unwrap();
    let kept = crate::memories::list(&conn, "qa", 10).unwrap();
    assert_eq!(kept[0].whose, Whose::Project("shop".into()));
}

/// The words of one you deleted before they were kept for 30 days alone
/// go with the rest, and until then its bot can read them (ADR 67).
#[test]
fn a_memory_you_deleted_before_is_gone_by_you() {
    use crate::memories::{gone::How, list, of_bot};
    let dir = tempfile::tempdir().unwrap();
    let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
    for sql in &MIGRATIONS[..56] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", 56).unwrap();
    conn.execute_batch(
        "INSERT INTO memories (bot_id, body, tags, tainted, created_by, created_at,
             updated_at, project, deleted_at)
         VALUES ('qa', 'Kept.', '', 0, 'bot', 1, 1, 'shop', NULL),
             ('qa', 'Deleted.', '', 0, 'bot', 1, 1, 'shop', 7);",
    )
    .unwrap();
    migrate(&mut conn, &dir.path().join("backups")).unwrap();
    let kept = list(&conn, "qa", 10).unwrap();
    let kept: Vec<_> = kept.iter().map(|m| (m.id, m.why.as_deref())).collect();
    assert_eq!(kept, [(1, None)]);
    let deleted = of_bot(&conn, "qa", 2).unwrap().expect("still read");
    let gone = deleted.gone.expect("gone");
    assert_eq!((gone.how, gone.at_ms), (How::Deleted, 7));
}

/// The column that says how is made anew: each still says what it did.
#[test]
fn memories_that_went_before_a_new_bot_let_any_go_still_say_how() {
    use crate::memories::{gone::How, list, of_bot};
    let dir = tempfile::tempdir().unwrap();
    let mut conn = Connection::open(dir.path().join("x.db")).unwrap();
    for sql in &MIGRATIONS[..57] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", 57).unwrap();
    conn.execute_batch(
        "INSERT INTO memories (bot_id, body, tags, tainted, created_by, created_at,
             updated_at, deleted_at, gone)
         VALUES ('qa', 'Kept.', '', 0, 'bot', 1, 1, NULL, NULL),
             ('qa', 'Dropped.', '', 0, 'bot', 1, 1, 7, 'dropped'),
             ('qa', 'Made room.', '', 0, 'bot', 1, 1, 7, 'made_room');",
    )
    .unwrap();
    migrate(&mut conn, &dir.path().join("backups")).unwrap();
    assert_eq!(list(&conn, "qa", 10).unwrap().len(), 1);
    for (id, how) in [(2, How::Dropped), (3, How::MadeRoom)] {
        let went = of_bot(&conn, "qa", id).unwrap().expect("still read");
        assert_eq!(went.gone.expect("gone").how, how);
    }
}
