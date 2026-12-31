//! An older factory's database brought to projects (ADR 46): every card, run
//! and ask that named one, or none, is in one after.

use super::steps::MIGRATIONS;
use super::{SCHEMA_VERSION, migrate};
use crate::projects::{self, Before, settle};
use crate::{Store, StoreError, approvals, cards, git_snapshots, runs, workflow_runs};
use forge_core::Slug;
use forge_core::approval::{Ask, AskTarget};
use forge_core::chat::Chat;
use rusqlite::Connection;
use std::collections::BTreeMap;

fn slug(name: &str) -> Slug {
    Slug::new(name).expect(name)
}

/// The database as the Forge before projects left it, with `rows`.
fn older(rows: &str) -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("forge.db");
    let mut conn = Connection::open(&path).expect("a database");
    for sql in &MIGRATIONS[..40] {
        conn.execute_batch(sql).expect("a step");
    }
    conn.pragma_update(None, "user_version", 40).expect("set");
    // Bare rows, without the channels and snapshots they belong to.
    conn.pragma_update(None, "foreign_keys", "OFF")
        .expect("off");
    conn.execute_batch(rows).expect("its rows");
    migrate(&mut conn, &dir.path().join("backups")).expect("migrated");
    drop(conn);
    assert!(dir.path().join("backups/before-schema-41.db").exists());
    let store = Store::open(&path).expect("it opens");
    (dir, store)
}

const ROWS: &str = r#"
    INSERT INTO cards (number, project, column_key, rank, title, description, priority, labels,
            blocked_by, version, created_by, created_at, updated_at) VALUES
        (1, NULL, 'backlog', 1, 'a', '', 'normal', '[]', '[]', 1, 'you', 10, 1),
        (2, 'app', 'done', 1, 'b', '', 'normal', '[]', '[]', 1, 'you', 20, 1),
        (3, 'app', 'backlog', 1, 'c', '', 'normal', '[]', '[]', 1, 'you', 30, 1),
        (4, 'site', 'backlog', 1, 'd', '', 'normal', '[]', '[]', 1, 'you', 40, 1);
    INSERT INTO runs (id, number, bot, channel, status, authorization, mode, workspace, root_id,
            config_snapshot, budget_tokens, created_at, updated_at, project) VALUES
        ('r1', 1, 'qa', 'all', 'completed', 'you_confirmed', 'interactive', 'none', 'r1', 's', 1,
            5, 5, NULL),
        ('r2', 2, 'qa', 'all', 'completed', 'you_confirmed', 'interactive', 'none', 'r2', 's', 1,
            6, 6, 'site');
    INSERT INTO workflow_runs (id, number, workflow, version, status, config_snapshot, inputs,
            channel, authorization, root_id, depth, budget_tokens, started_at, updated_at)
        VALUES ('w', 1, 'heal', 1, 'running', 's', '{}', 'all', 'you_confirmed', 'w', 0, 1, 1, 1);
    INSERT INTO git_snapshots (git_ref, repo, commit_sha, kind, command, saved_refs, created_at,
            files)
        VALUES ('refs/forge/snapshots/1', '/p', 'c', 'restore', 'x', '[]', 1, 0);
    INSERT INTO watched_refs VALUES ('app', '', ''), ('app', 'refs/heads/main', 'abc');
    INSERT INTO approvals (kind, status, requested_by, payload, created_at) VALUES
        ('permission', 'pending', 'lead', '{"tool":"create_card","board":"create_card",
            "title":"a","rules":["board.create_card"]}', 1),
        ('permission', 'pending', 'lead', '{"tool":"create_card","board":"create_card",
            "project":"site","title":"a","rules":["board.create_card"]}', 1),
        ('permission', 'pending', 'lead', '{"tool":"move_card","board":"move_card","moving":{
            "card":{"number":1,"version":1,"title":"a","priority":"normal"},
            "from":"backlog","to":"review","starts":[]},"rules":["board.move_card"]}', 1),
        ('permission', 'pending', 'lead', '{"tool":"edit_card","board":"edit_card","editing":{
            "number":1,"version":1,"title":"a","new_title":"b"},"rules":["board.edit_card"]}', 1),
        ('permission', 'pending', 'lead', '{"tool":"comment_on_card","board":"comment","card":1,
            "text":"hi","rules":["board.comment"]}', 1),
        ('permission', 'pending', 'lead', '{"tool":"run_command","command":"ls","asking":["ls"],
            "cwd":"/p","rules":["ls"]}', 1);
"#;

/// How many cards each board has.
fn on_each(conn: &Connection) -> crate::Result<BTreeMap<Option<String>, i64>> {
    let mut st = conn.prepare("SELECT project, COUNT(*) FROM cards GROUP BY project")?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[tokio::test]
async fn each_name_becomes_a_project_and_what_had_none_is_the_main_ones() {
    let (_dir, store) = older(ROWS);
    let before = store.read(on_each).await.expect("counted");
    let count = |of: &[(Option<&str>, i64)]| -> BTreeMap<Option<String>, i64> {
        of.iter().map(|(p, n)| (p.map(String::from), *n)).collect()
    };
    assert_eq!(
        before,
        count(&[(None, 1), (Some("app"), 2), (Some("site"), 1)])
    );
    // `docs` was linked and has no card; `site` was unlinked since.
    let was = Before {
        default: Some(slug("app")),
        folders: [("app", "app"), ("docs", "app")]
            .map(|(project, folder)| (slug(project), slug(folder)))
            .into(),
    };
    let (is_new, events) = store
        .write(99, move |tx| settle(tx, &slug("factory"), None, &was))
        .await
        .expect("settled");
    assert!(is_new);
    assert_eq!(events.len(), 3, "each is made: {events:?}");

    let after = store.read(on_each).await.expect("counted");
    assert_eq!(after, count(&[(Some("app"), 3), (Some("site"), 1)]));
    let all = store.read(projects::all).await.expect("projects");
    let shown: Vec<_> = all
        .iter()
        .map(|p| {
            let folder = p.folder.as_ref().map(Slug::as_str);
            (p.name.as_str(), folder, p.main, p.created_at)
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("site", None, false, 6),
            ("app", Some("app"), true, 20),
            ("docs", Some("app"), false, 99),
        ],
        "the oldest first, as their first card or run says"
    );

    let (runs, workflow, snapshot, refs, asks) = store
        .read(|c| {
            Ok((
                runs::list(c, 9)?,
                workflow_runs::get(c, "w")?,
                git_snapshots::recent(c, 1)?.remove(0),
                crate::routines::watched_refs(c, "app")?,
                approvals::recent(c, 9)?,
            ))
        })
        .await
        .expect("each reads");
    let of: Vec<&str> = runs.iter().map(|r| r.project.as_str()).collect();
    assert_eq!(of, ["site", "app"]);
    assert_eq!(workflow.expect("the run").project, "app");
    assert_eq!(snapshot.project, "app");
    assert_eq!(refs.expect("looked at")["refs/heads/main"], "abc");
    let asked: Vec<Option<String>> = asks
        .into_iter()
        .rev()
        .map(|a| match a.ask {
            Ask::Permission(ask) => match ask.target {
                AskTarget::Card { project, .. } => Some(project),
                AskTarget::Move(moving) => Some(moving.card.project),
                AskTarget::Edit(editing) => Some(editing.project),
                _ => None,
            },
            other => panic!("{other:?}"),
        })
        .collect();
    let named = |name: &str| Some(name.to_string());
    let app = || named("app");
    assert_eq!(asked, [app(), named("site"), app(), app(), None, None]);
}

/// The projects of the Forge that kept channels beside them have their chat
/// after: a channel of the same name gives its messages, and one of another
/// stays, with no project's chat.
#[tokio::test]
async fn each_project_there_is_has_its_chat_and_a_channels_messages_stay() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("forge.db");
    let mut conn = Connection::open(&path).expect("a database");
    for sql in &MIGRATIONS[..42] {
        conn.execute_batch(sql).expect("a step");
    }
    conn.pragma_update(None, "user_version", 42).expect("set");
    conn.execute_batch(
        r#"
        INSERT INTO channels VALUES ('all', 'factory', 1), ('launch', 'factory', 2),
            ('retro', 'factory', 3);
        INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at) VALUES
            ('m1', 'launch', 'you', 'you', 'you', 'The 4th of May.', 4),
            ('m2', 'retro', 'qa', 'bot', 'bot', 'Too long.', 5);
        INSERT INTO projects (name, about, bots, main, created_at) VALUES
            ('shop', '', '[]', 1, 6), ('launch', 'The launch.', '["qa"]', 0, 7);
        INSERT INTO factory_files (path, changed_at) VALUES
            ('channels.toml', 1), ('templates/bug/channels.toml', 1), ('forge.toml', 1);
        "#,
    )
    .expect("its rows");
    migrate(&mut conn, &dir.path().join("backups")).expect("migrated");
    drop(conn);
    let store = Store::open(&path).expect("it opens");
    let (all, launch, retro, asked_of) = store
        .read(|c| {
            for place in ["shop", "launch"] {
                assert!(crate::channels::exists(c, place)?, "{place}");
            }
            let files = crate::factory_files::all(c)?;
            Ok((
                projects::all(c)?,
                crate::messages::history(c, "launch", None, 9)?,
                crate::messages::history(c, "retro", None, 9)?,
                files.into_keys().collect::<Vec<_>>(),
            ))
        })
        .await
        .expect("read");
    assert_eq!((launch.len(), retro.len()), (1, 1));
    assert_eq!(launch[0].text, "The 4th of May.");
    assert_eq!(all.chat("launch"), Some(Chat::Project(&[slug("qa")])));
    assert_eq!(
        all.chat("retro"),
        None,
        "no project, so nobody writes there"
    );
    assert_eq!(asked_of, ["forge.toml"]);
}

/// Nothing says which was the default, as where two were linked and none
/// was chosen: the main one is new, and has what named none.
#[tokio::test]
async fn without_a_default_the_main_project_is_the_factorys() {
    let (_dir, store) = older(ROWS);
    let unsettled = store.read(projects::all).await;
    assert!(
        matches!(unsettled, Err(StoreError::Corrupt(_))),
        "{unsettled:?}"
    );
    store
        .write(99, |tx| settle(tx, &slug("acme"), None, &Before::default()))
        .await
        .expect("settled");
    let all = store.read(projects::all).await.expect("projects");
    assert_eq!(all.main().name.as_str(), "acme");
    assert_eq!(all.iter().count(), 3);
    let on_main = store.read(|c| cards::on_board(c, "acme")).await;
    assert_eq!(on_main.expect("its cards").len(), 1);
}

/// A new factory's one project works in the folder you made it with.
#[tokio::test]
async fn a_new_factory_has_one_project() {
    let dir = tempfile::tempdir().expect("a folder");
    let store = Store::open(&dir.path().join("forge.db")).expect("a store");
    store
        .write(1, |tx| {
            let folder = slug("shop");
            settle(tx, &folder, Some(&folder), &Before::default())
        })
        .await
        .expect("settled");
    let all = store.read(projects::all).await.expect("projects");
    assert_eq!(all.iter().count(), 1);
    assert_eq!(all.main().folder, Some(slug("shop")));
    const { assert!(SCHEMA_VERSION >= 41) };
}
