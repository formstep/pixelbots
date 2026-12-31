//! What the upgrades of 47 to 50 leave of the chats bots had of their own:
//! a setup's run still only reads, what waited goes to the lead's chat, and
//! each bot keeps its face.

use super::{MIGRATIONS, migrate};
use rusqlite::Connection;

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
