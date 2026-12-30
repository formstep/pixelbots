//! An older factory's database brought to routines, which were called
//! automations before.

use super::migrate;
use super::steps::MIGRATIONS;
use crate::routines;
use forge_core::routine::Switch;
use rusqlite::Connection;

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
