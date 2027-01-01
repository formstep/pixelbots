//! A bot's new id, its reserved old names and the durable file work in between.
//!
//! The daemon writes the planned files before finishing the identity change;
//! neither name may start work meanwhile. Free text and permission rules are
//! never rewritten here.

use crate::{Connection, Result, StoreError, Tx, deleted_bots, named};
use forge_core::Slug;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// One file to rewrite, at its path after the folder moves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rewrite {
    pub path: String,
    pub before: String,
    pub after: String,
}

/// A person's rename, recoverable before the factory loads after a crash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub bot: Slug,
    pub to: Slug,
    pub folder: String,
    pub new_folder: String,
    pub files: Vec<Rewrite>,
    pub local: Identity,
}

/// Exact original local state. Mandatory in the journal: old journals without
/// this proof must be refused, not interpreted as absent grants and pins.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub grants: Option<Vec<forge_core::permissions::Grant>>,
    pub pin: Option<String>,
}

/// The old names and their current ids. An old name is not a forwarding alias.
pub fn all(conn: &Connection) -> Result<Vec<(Slug, Slug)>> {
    let mut st = conn.prepare("SELECT old, bot FROM renamed_bots ORDER BY old")?;
    let rows = st.query_map([], |r| {
        Ok((
            named(r, 0, "old bot", |s| Slug::new(s).ok())?,
            named(r, 1, "bot", |s| Slug::new(s).ok())?,
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What remains to be written. Only one rename is admitted at a time.
pub fn pending(conn: &Connection) -> Result<Option<Pending>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT plan FROM bot_rename_pending WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    text.map(|text| serde_json::from_str(&text).map_err(|e| StoreError::Corrupt(e.to_string())))
        .transpose()
}

/// A name with an earlier identity must not acquire somebody else's history
/// or grants. Deleted bots count too; choose an unused name.
pub fn available(conn: &Connection, to: &Slug) -> Result<()> {
    let sql = "SELECT EXISTS (SELECT 1 FROM bot_faces WHERE bot = ?1)
        OR EXISTS (SELECT 1 FROM renamed_bots WHERE old = ?1 OR bot = ?1)
        OR EXISTS (SELECT 1 FROM runs WHERE bot = ?1)
        OR EXISTS (SELECT 1 FROM memories WHERE bot_id = ?1)
        OR EXISTS (SELECT 1 FROM messages WHERE author = ?1 AND author_kind = 'bot')
        OR EXISTS (SELECT 1 FROM cards WHERE assignee = 'bot:' || ?1 OR created_by = 'bot:' || ?1)
        OR EXISTS (SELECT 1 FROM notes WHERE from_bot = ?1 OR to_bot = ?1)
        OR EXISTS (SELECT 1 FROM approvals WHERE requested_by = ?1)
        OR EXISTS (SELECT 1 FROM projects WHERE name = ?1
            OR EXISTS (SELECT 1 FROM json_each(projects.bots) WHERE value = ?1))";
    if conn.query_row(sql, [to.as_str()], |r| r.get::<_, bool>(0))? {
        return Err(StoreError::Conflict(format!(
            "the bot name `{to}` is taken; choose an unused name"
        )));
    }
    Ok(())
}

/// Reserve both names before any file changes. This transaction is also the
/// admission barrier against a start planned with the old loaded factory.
pub fn begin(tx: &mut Tx<'_>, plan: &Pending) -> Result<()> {
    if pending(tx.conn())?.is_some() {
        return Err(StoreError::Conflict(
            "a bot rename is unfinished; restart forged to finish it".into(),
        ));
    }
    deleted_bots::must_stay(tx.conn(), plan.bot.as_str())?;
    available(tx.conn(), &plan.to)?;
    if let Some(why) = deleted_bots::in_the_way(tx.conn(), &plan.bot, &plan.folder)? {
        return Err(StoreError::Conflict(format!(
            "`{}` still has work or an ask open ({why:?}); finish it before renaming",
            plan.bot
        )));
    }
    let text = serde_json::to_string(plan).map_err(|e| StoreError::Corrupt(e.to_string()))?;
    tx.conn().execute(
        "INSERT INTO bot_rename_pending (id, plan) VALUES (1, ?1)",
        [text],
    )?;
    Ok(())
}

/// Refuse starts by either name during the file work, and by an old name
/// forever after it. Calling an old @ name must say the new one, not start it.
pub fn must_stay(conn: &Connection, bot: &str) -> Result<()> {
    let new: Option<String> = conn
        .query_row("SELECT bot FROM renamed_bots WHERE old = ?1", [bot], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(new) = new {
        return Err(StoreError::Conflict(format!(
            "`{bot}` is now called `{new}`; use @{new}"
        )));
    }
    if let Some(plan) = pending(conn)?
        && (plan.bot.as_str() == bot || plan.to.as_str() == bot)
    {
        return Err(StoreError::Conflict(
            "a bot rename is unfinished; restart forged to finish it".into(),
        ));
    }
    Ok(())
}

/// Check structured bot references, never arbitrary instruction text. This is
/// used at the transactional admission boundaries for captured configurations.
pub(crate) fn references(conn: &Connection, value: &serde_json::Value) -> Result<()> {
    match value {
        serde_json::Value::Object(fields) => {
            for (key, value) in fields {
                match (key.as_str(), value) {
                    ("bot" | "by", serde_json::Value::String(bot)) => must_stay(conn, bot)?,
                    ("bot", serde_json::Value::Object(bot)) => {
                        if let Some(id) = bot.get("id").and_then(serde_json::Value::as_str) {
                            must_stay(conn, id)?;
                        }
                    }
                    ("bots", serde_json::Value::Array(bots)) => {
                        for bot in bots.iter().filter_map(serde_json::Value::as_str) {
                            must_stay(conn, bot)?;
                        }
                    }
                    ("new_bots", serde_json::Value::Array(bots)) => {
                        for bot in bots {
                            if let Some(id) = bot.get("id").and_then(serde_json::Value::as_str) {
                                must_stay(conn, id)?;
                            }
                        }
                    }
                    ("assignee" | "created_by", serde_json::Value::String(who)) => {
                        if let Some(bot) = who.strip_prefix("bot:") {
                            must_stay(conn, bot)?;
                        }
                    }
                    ("path" | "file", serde_json::Value::String(path)) => file(conn, path)?,
                    _ => {}
                }
                references(conn, value)?;
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                references(conn, value)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn file(conn: &Connection, path: &str) -> Result<()> {
    let parts = path.split('/').collect::<Vec<_>>();
    if let ["bots", bot, ..] | ["templates", _, "bots", bot, ..] = parts.as_slice() {
        must_stay(conn, bot)?;
    }
    Ok(())
}

/// The files and local grants are written. Move the identity in one
/// transaction; leave historical config snapshots and audit permission
/// decisions intact. Run grants belong to run ids and need no change.
pub fn finish(tx: &mut Tx<'_>, plan: &Pending) -> Result<()> {
    if pending(tx.conn())?.as_ref() != Some(plan) {
        return Err(StoreError::Conflict(
            "the pending bot rename changed".into(),
        ));
    }
    let (old, new) = (plan.bot.as_str(), plan.to.as_str());
    for (table, column) in [
        ("memories", "bot_id"),
        ("runs", "bot"),
        ("bot_faces", "bot"),
        ("notes", "from_bot"),
        ("notes", "to_bot"),
        ("approvals", "requested_by"),
        ("approvals", "resolved_by"),
    ] {
        tx.conn().execute(
            &format!("UPDATE {table} SET {column} = ?2 WHERE {column} = ?1"),
            [old, new],
        )?;
    }
    tx.conn().execute(
        "UPDATE messages SET author = ?2 WHERE author = ?1 AND author_kind = 'bot'",
        [old, new],
    )?;
    tx.conn().execute(
        "UPDATE cards SET
            assignee = CASE WHEN assignee = 'bot:' || ?1 THEN 'bot:' || ?2 ELSE assignee END,
            created_by = CASE WHEN created_by = 'bot:' || ?1 THEN 'bot:' || ?2 ELSE created_by END,
            version = version + 1
         WHERE assignee = 'bot:' || ?1 OR created_by = 'bot:' || ?1",
        [old, new],
    )?;
    // Replace array elements, not substrings of other bot ids.
    tx.conn().execute(
        "UPDATE projects SET bots = (SELECT json_group_array(
            CASE WHEN value = ?1 THEN ?2 ELSE value END) FROM json_each(projects.bots))
         WHERE EXISTS (SELECT 1 FROM json_each(projects.bots) WHERE value = ?1)",
        [old, new],
    )?;
    tx.conn().execute(
        "UPDATE renamed_bots SET bot = ?2 WHERE bot = ?1",
        [old, new],
    )?;
    tx.conn().execute(
        "INSERT INTO renamed_bots (old, bot) VALUES (?1, ?2)",
        [old, new],
    )?;
    tx.conn()
        .execute("DELETE FROM bot_rename_pending WHERE id = 1", [])?;
    tx.event("bot.renamed", "factory", json!({ "old": old, "bot": new }))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};
    use crate::{faces, runs};

    fn plan() -> Pending {
        Pending {
            bot: Slug::new("developer").unwrap(),
            to: Slug::new("backend-developer").unwrap(),
            folder: "bots/developer".into(),
            new_folder: "bots/backend-developer".into(),
            files: vec![],
            local: Identity::default(),
        }
    }

    fn stale_admissions_are_refused(tx: &mut Tx<'_>, bot: &str, current: bool) -> Result<()> {
        use crate::{approvals, proposals, snapshots, workflow_runs};
        use forge_core::approval::{Ask, NewBotAsk, RunStartAsk};
        let check = |error: StoreError| {
            assert!(matches!(error, StoreError::Conflict(_)));
            assert!(
                error.to_string().contains(if current {
                    "now called `backend-developer`"
                } else {
                    "rename is unfinished"
                }),
                "{error}"
            );
        };
        check(faces::settle(tx, &[bot.into()]).unwrap_err());
        let body =
            json!({"workflows": {"build": {"step": [{"kind": "bot", "bot": bot}]}}}).to_string();
        snapshots::put(tx, bot, &body)?;
        check(
            workflow_runs::insert(
                tx,
                workflow_runs::NewWorkflowRun {
                    id: "late-workflow",
                    number: 1,
                    workflow: "build",
                    version: 1,
                    config_snapshot: bot,
                    inputs: &json!({}),
                    channel: "all",
                    project: "shop",
                    card: None,
                    worktree: None,
                    authorization: forge_core::authz::Authorization::Workflow,
                    chain: None,
                    budget_tokens: 100,
                    routine: None,
                },
            )
            .unwrap_err(),
        );
        let file = format!("bots/{bot}/bot.toml");
        check(
            proposals::add(
                tx,
                proposals::NewProposal {
                    approval_id: 999,
                    kind: "bot",
                    target_path: &file,
                    origin_run_id: None,
                    tainted: false,
                    base_sha256: "",
                    content: "",
                },
            )
            .unwrap_err(),
        );
        let new = forge_core::new_bot::NewBot {
            id: Slug::new(bot).unwrap(),
            name: "A bot".into(),
            job: "Work".into(),
            instructions: "Work".into(),
            like: Slug::new("backend-developer").unwrap(),
            bot_toml: String::new(),
        };
        for ask in [
            Ask::NewBot(Box::new(NewBotAsk {
                by: "lead".into(),
                bot: new,
            })),
            Ask::RunStart(RunStartAsk::new(bot, "lead", "all", 1, "said", "Work")),
        ] {
            check(
                approvals::ask(
                    tx,
                    approvals::NewApproval {
                        ask: &ask,
                        run_id: None,
                        call_key: None,
                        requested_by: "lead",
                        channel: Some("all"),
                    },
                )
                .unwrap_err(),
            );
        }
        assert!(workflow_runs::get(tx.conn(), "late-workflow")?.is_none());
        assert_eq!(
            tx.conn()
                .query_row("SELECT count(*) FROM approvals", [], |r| r.get::<_, i64>(0))?,
            0
        );
        Ok(())
    }

    #[tokio::test]
    async fn reservations_cover_stale_workflows_creation_proposals_and_asks() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                let p = plan();
                begin(tx, &p)?;
                stale_admissions_are_refused(tx, p.bot.as_str(), false)?;
                stale_admissions_are_refused(tx, p.to.as_str(), false)?;
                finish(tx, &p)?;
                stale_admissions_are_refused(tx, p.bot.as_str(), true)?;
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn identity_moves_without_losing_memories_face_cards_projects_or_run_grants() {
        let (_dir, store) = store().await;
        store.write(10, |tx| {
            let faces = faces::settle(tx, &["developer".into()])?;
            insert_run(tx, "r")?;
            tx.conn().execute("UPDATE runs SET status = 'completed'", [])?;
            tx.conn().execute("INSERT INTO memories (bot_id, body, created_by, created_at, updated_at) VALUES ('developer', 'keep me', 'bot', 1, 1)", [])?;
            tx.conn().execute("INSERT INTO run_grants (run_id, rule_json, created_at) VALUES ('r', 'unchanged', 1)", [])?;
            let p = plan();
            begin(tx, &p)?;
            assert!(must_stay(tx.conn(), "developer").is_err());
            assert!(must_stay(tx.conn(), "backend-developer").is_err());
            finish(tx, &p)?;
            assert_eq!(runs::get(tx.conn(), "r")?.unwrap().bot, "backend-developer");
            let face = faces::settle(tx, &["backend-developer".into()])?;
            assert_eq!(face["backend-developer"], faces["developer"]);
            let memory: String = tx.conn().query_row("SELECT bot_id FROM memories WHERE body = 'keep me'", [], |r| r.get(0))?;
            assert_eq!(memory, "backend-developer");
            let grant: String = tx.conn().query_row("SELECT rule_json FROM run_grants", [], |r| r.get(0))?;
            assert_eq!(grant, "unchanged");
            assert!(must_stay(tx.conn(), "developer").unwrap_err().to_string().contains("now called"));
            must_stay(tx.conn(), "backend-developer")?;
            assert!(insert_run(tx, "late").is_err(), "a stale planned start stays refused after finishing");
            assert!(available(tx.conn(), &p.bot).is_err());
            assert!(available(tx.conn(), &p.to).is_err());
            Ok(())
        }).await.unwrap();
    }

    #[tokio::test]
    async fn every_nonterminal_run_and_an_open_ask_prevent_a_rename() {
        use forge_core::run::RunStatus;
        let (_dir, store) = store().await;
        store.write(10, |tx| {
            insert_run(tx, "r")?;
            for status in RunStatus::ALL.iter().filter(|s| !s.is_terminal()) {
                tx.conn().execute("UPDATE runs SET status = ?1", [status.as_str()])?;
                assert!(begin(tx, &plan()).is_err(), "{status:?}");
                assert!(pending(tx.conn())?.is_none());
            }
            tx.conn().execute("UPDATE runs SET status = 'completed'", [])?;
            tx.conn().execute("INSERT INTO approvals (kind, status, requested_by, payload, created_at) VALUES ('mention', 'pending', 'developer', '{}', 1)", [])?;
            assert!(begin(tx, &plan()).is_err());
            assert!(pending(tx.conn())?.is_none());
            tx.conn().execute("UPDATE approvals SET status = 'rejected'", [])?;
            let body = json!({"workflows":{"build":{"steps":[{"does":{"Bot":{"bot":"developer", "attempts":1}}}]}}});
            crate::snapshots::put(tx, "began", &body.to_string())?;
            tx.conn().execute("INSERT INTO workflow_runs (id, number, workflow, version, config_snapshot, inputs, status, channel, project, authorization, root_id, depth, budget_tokens, started_at, updated_at) VALUES ('w', 1, 'build', 1, 'began', '{}', 'paused', 'all', 'shop', 'workflow', 'w', 0, 1, 1, 1)", [])?;
            for status in forge_core::workflow::WorkflowStatus::ALL.iter().filter(|s| !s.is_over()) {
                tx.conn().execute("UPDATE workflow_runs SET status = ?1", [status.as_str()])?;
                assert!(begin(tx, &plan()).is_err(), "{status:?}");
                assert!(pending(tx.conn())?.is_none());
            }
            tx.conn().execute("UPDATE workflow_runs SET status = 'completed'", [])?;
            begin(tx, &plan())?;
            assert!(insert_run(tx, "late").is_err(), "a stale planned start is refused by the writer");
            assert!(begin(tx, &plan()).is_err(), "another rename cannot replace the journal");
            Ok(())
        }).await.unwrap();
    }

    #[tokio::test]
    async fn a_busy_bot_and_a_taken_name_are_refused_without_a_pending_change() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                insert_run(tx, "r")?;
                assert!(begin(tx, &plan()).is_err());
                assert!(pending(tx.conn())?.is_none());
                tx.conn()
                    .execute("UPDATE runs SET status = 'completed'", [])?;
                faces::settle(tx, &["backend-developer".into()])?;
                assert!(begin(tx, &plan()).is_err());
                assert!(pending(tx.conn())?.is_none());
                Ok(())
            })
            .await
            .unwrap();
    }
}
