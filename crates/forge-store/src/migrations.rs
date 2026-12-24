//! Schema migrations, tracked with `PRAGMA user_version`.
//!
//! Migrations only ever append. Before an existing database is upgraded it is
//! copied with `VACUUM INTO`, so a failed upgrade can be rolled back by hand.

use crate::{Result, backups};
use rusqlite::Connection;
use std::path::Path;

const MIGRATIONS: &[&str] = &[
    // 1: M0 — conversation, runs and their journal, events.
    r"
    CREATE TABLE counters (
        name  TEXT PRIMARY KEY,
        value INTEGER NOT NULL
    );

    CREATE TABLE config_snapshots (
        id         TEXT PRIMARY KEY,          -- sha256 of body
        created_at INTEGER NOT NULL,
        body       TEXT NOT NULL              -- the validated factory config, JSON
    );

    CREATE TABLE channels (
        name       TEXT PRIMARY KEY,
        source     TEXT NOT NULL,             -- factory | custom
        created_at INTEGER NOT NULL
    );

    CREATE TABLE messages (
        seq         INTEGER PRIMARY KEY AUTOINCREMENT,
        id          TEXT NOT NULL UNIQUE,
        channel     TEXT NOT NULL REFERENCES channels(name),
        author      TEXT NOT NULL,            -- 'you' or a bot id
        author_kind TEXT NOT NULL,            -- you | bot | forge | shell
        visibility  TEXT NOT NULL DEFAULT 'all',
        trust       TEXT NOT NULL,            -- you | factory | bot | external
        text        TEXT NOT NULL,
        run_id      TEXT,
        created_at  INTEGER NOT NULL
    );
    CREATE INDEX messages_by_channel ON messages(channel, seq);

    CREATE TABLE runs (
        id              TEXT PRIMARY KEY,     -- uuid v7
        number          INTEGER NOT NULL UNIQUE,
        bot             TEXT NOT NULL,
        channel         TEXT NOT NULL,
        status          TEXT NOT NULL,
        wait_reason     TEXT,
        authorization   TEXT NOT NULL,
        mode            TEXT NOT NULL,
        workspace       TEXT NOT NULL,
        root_id         TEXT NOT NULL,
        parent_id       TEXT,
        depth           INTEGER NOT NULL DEFAULT 0,
        tainted         INTEGER NOT NULL DEFAULT 0,
        trigger_message TEXT,
        config_snapshot TEXT NOT NULL REFERENCES config_snapshots(id),
        budget_tokens   INTEGER NOT NULL,
        tokens_in       INTEGER NOT NULL DEFAULT 0,
        tokens_out      INTEGER NOT NULL DEFAULT 0,
        error           TEXT,
        created_at      INTEGER NOT NULL,
        updated_at      INTEGER NOT NULL,
        finished_at     INTEGER
    );
    CREATE INDEX runs_by_status ON runs(status);

    CREATE TABLE run_steps (
        run_id          TEXT NOT NULL REFERENCES runs(id),
        n               INTEGER NOT NULL,
        kind            TEXT NOT NULL,        -- model_turn | tool_call | ...
        status          TEXT NOT NULL,        -- started | finished | unknown | failed
        side_effect     INTEGER NOT NULL DEFAULT 0,
        idempotency_key TEXT,
        summary         TEXT,
        output          TEXT,
        started_at      INTEGER NOT NULL,
        finished_at     INTEGER,
        PRIMARY KEY (run_id, n)
    );

    CREATE TABLE events (
        seq     INTEGER PRIMARY KEY AUTOINCREMENT,
        ts      INTEGER NOT NULL,
        kind    TEXT NOT NULL,
        subject TEXT NOT NULL,
        data    TEXT NOT NULL
    );

    CREATE TABLE consumer_offsets (
        consumer TEXT PRIMARY KEY,
        seq      INTEGER NOT NULL
    );
    ",
    // 2: M1 — where a run works.
    r"
    ALTER TABLE runs ADD COLUMN project TEXT;
    ALTER TABLE runs ADD COLUMN workspace_path TEXT;
    ",
    // 3: M1 — files a run read, wrote or deleted.
    r"
    CREATE TABLE file_changes (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        run_id      TEXT NOT NULL REFERENCES runs(id),
        project     TEXT,
        path        TEXT NOT NULL,            -- real path
        op          TEXT NOT NULL,            -- read | write | delete
        before_hash TEXT,                     -- sha256 of the bytes before
        after_hash  TEXT,                     -- sha256 of the bytes after (or read)
        at          INTEGER NOT NULL
    );
    CREATE INDEX file_changes_by_run ON file_changes(run_id, path);
    ",
    // 4: M1 — the agent loop: the run's own conversation, and tool steps.
    r"
    CREATE TABLE run_messages (
        run_id       TEXT NOT NULL REFERENCES runs(id),
        seq          INTEGER NOT NULL,
        role         TEXT NOT NULL,           -- system | user | assistant | tool
        content      TEXT NOT NULL,
        tool_calls   TEXT,                    -- JSON, on assistant turns that call tools
        tool_call_id TEXT,                    -- on tool results
        created_at   INTEGER NOT NULL,
        PRIMARY KEY (run_id, seq)
    );
    ALTER TABLE run_steps ADD COLUMN tool TEXT;
    ALTER TABLE run_steps ADD COLUMN args TEXT;
    UPDATE run_steps SET kind = 'model_call' WHERE kind = 'model_turn';
    ALTER TABLE runs ADD COLUMN tokens_cached INTEGER NOT NULL DEFAULT 0;
    ",
    // 5: M1 — permissions given for one run.
    r"
    CREATE TABLE run_grants (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        run_id     TEXT NOT NULL REFERENCES runs(id),
        rule_json  TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX run_grants_by_run ON run_grants(run_id);
    ",
    // 6: M1 — things waiting on you, and every permission decision.
    r"
    CREATE TABLE approvals (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        kind         TEXT NOT NULL,
        status       TEXT NOT NULL,
        run_id       TEXT REFERENCES runs(id),
        call_key     TEXT UNIQUE,              -- the tool call it answers, if any
        requested_by TEXT NOT NULL,            -- a bot id, or 'forge'
        channel      TEXT,
        payload      TEXT NOT NULL,
        resolution   TEXT,
        resolved_by  TEXT,
        resolved_at  INTEGER,
        created_at   INTEGER NOT NULL
    );
    CREATE INDEX approvals_by_status ON approvals(status, id);
    CREATE INDEX approvals_by_run ON approvals(run_id);

    CREATE TABLE permission_decisions (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        run_id       TEXT NOT NULL REFERENCES runs(id),
        call_key     TEXT NOT NULL,
        capability   TEXT NOT NULL,            -- command | files.read | files.write | files.delete
        target       TEXT NOT NULL,
        outcome      TEXT NOT NULL,            -- allow | deny | ask
        matched_rule TEXT,
        source       TEXT,
        approval_id  INTEGER REFERENCES approvals(id),
        at           INTEGER NOT NULL
    );
    CREATE INDEX permission_decisions_by_run ON permission_decisions(run_id, id);
    ",
    // 7: M1 — snapshots saved before destructive git commands.
    r"
    CREATE TABLE git_snapshots (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        git_ref      TEXT NOT NULL,
        repo         TEXT NOT NULL,            -- the repo's top folder on this Mac
        commit_sha   TEXT NOT NULL,
        head_sha     TEXT,
        branch       TEXT,
        kind         TEXT NOT NULL,            -- reset_hard | clean | … | restore
        command      TEXT NOT NULL,
        saved_refs   TEXT NOT NULL,            -- JSON [[ref, sha], …]
        run_id       TEXT REFERENCES runs(id),
        project      TEXT,
        restored_at  INTEGER,
        created_at   INTEGER NOT NULL,
        UNIQUE (repo, git_ref)
    );
    ",
    // 8: M1 — run budgets: the limits in force and the time spent running.
    r"
    ALTER TABLE runs ADD COLUMN budget TEXT;     -- JSON forge_core::budget::Limits
    ALTER TABLE runs ADD COLUMN running_ms INTEGER NOT NULL DEFAULT 0;
    ",
    // 9: M1 — factory-file trust: the version of each guarded file in force.
    r"
    -- Rows are never deleted: a file with no trusted version keeps its row,
    -- so a change you refused isn't asked about again.
    CREATE TABLE factory_files (
        path         TEXT PRIMARY KEY,          -- e.g. bots/developer/bot.toml
        sha256       TEXT,                      -- the version in force; NULL: none
        content      BLOB,
        source       TEXT,                      -- first_load | commit | you
        changed_at   INTEGER NOT NULL,
        refused_sha  TEXT                       -- a change you chose not to apply
    );
    ",
    // 10: M2 — the board: cards in five fixed columns, and their comments.
    r"
    CREATE TABLE cards (
        number       INTEGER PRIMARY KEY,       -- card #61
        project      TEXT,                      -- the project's id; NULL: the factory's
        column_key   TEXT NOT NULL,             -- backlog | ready | in_progress | review | done
        rank         INTEGER NOT NULL,          -- order within the column
        title        TEXT NOT NULL,
        description  TEXT NOT NULL,
        priority     TEXT NOT NULL,             -- low | normal | high | urgent
        labels       TEXT NOT NULL,             -- JSON array of strings
        assignee     TEXT,                      -- you | bot:<id>; NULL: nobody
        blocked_by   TEXT NOT NULL,             -- JSON array of card numbers
        version      INTEGER NOT NULL,          -- +1 on every change
        created_by   TEXT NOT NULL,             -- you | bot:<id>
        created_at   INTEGER NOT NULL,
        updated_at   INTEGER NOT NULL
    );
    CREATE INDEX cards_by_column ON cards(project, column_key, rank);

    CREATE TABLE card_comments (
        id           INTEGER PRIMARY KEY,
        card         INTEGER NOT NULL REFERENCES cards(number),
        author       TEXT NOT NULL,             -- you | bot:<id>
        body         TEXT NOT NULL,
        trust        TEXT NOT NULL,             -- you | factory | bot | external
        created_at   INTEGER NOT NULL
    );
    CREATE INDEX card_comments_by_card ON card_comments(card, id);
    ",
    // 11: a card's due date.
    r"
    ALTER TABLE cards ADD COLUMN due TEXT;     -- YYYY-MM-DD
    ",
    // 12: the activity of one thing, e.g. a card, read by its subject.
    r"
    CREATE INDEX events_by_subject ON events(subject, seq);
    ",
    // 13: whether a snapshot holds the worktree, which a restore puts
    // back; one that holds refs only leaves the files alone. Every
    // snapshot before held it.
    r"
    ALTER TABLE git_snapshots ADD COLUMN files INTEGER NOT NULL DEFAULT 1;
    ",
    // 14: M2 — a card in Ready starts its bot: the card a run works on.
    // Runs from before worked on none.
    r"
    ALTER TABLE runs ADD COLUMN card INTEGER;  -- the card whose Ready started it
    CREATE INDEX runs_by_card ON runs(card, number);
    ",
    // 15: the events of one kind, e.g. every tool call for chat, read by
    // their kind.
    r"
    CREATE INDEX events_by_kind ON events(kind, seq);
    ",
    // 16: what a notice from Forge is about: the approval it asks or
    // answers. Messages from before say none.
    r"
    ALTER TABLE messages ADD COLUMN approval TEXT;  -- JSON forge_core::approval::Notice
    ",
    // 17: a bot's reply's number in its run, as its streamed pieces carry
    // it; a resumed run numbers on from its last. Messages from before have
    // none.
    r"
    ALTER TABLE messages ADD COLUMN reply INTEGER;
    CREATE INDEX messages_by_run ON messages(run_id, reply);
    ",
    // 18: M2 — what a proposal would write (spec Appendix A): a skill's
    // new text, and the version of the file it was made to; its approval
    // says whether it waits, was accepted or was rejected.
    r"
    CREATE TABLE proposals (
        id            INTEGER PRIMARY KEY,
        kind          TEXT NOT NULL,             -- skill
        target_path   TEXT NOT NULL,             -- from the factory folder
        origin_run_id TEXT REFERENCES runs(id),
        tainted       INTEGER NOT NULL DEFAULT 0,
        base_sha256   TEXT NOT NULL,             -- the file it was made to
        content       TEXT NOT NULL,             -- the file's proposed text
        approval_id   INTEGER NOT NULL UNIQUE REFERENCES approvals(id)
    );
    CREATE INDEX proposals_by_run ON proposals(origin_run_id, target_path);
    ",
    // 19: M2 — memories (spec §5.3, Appendix A): a bot's private notes,
    // with the run that saved them and whether it had read untrusted text,
    // found by full-text search. A deleted one is kept out of every list.
    r"
    CREATE TABLE memories (
        id            INTEGER PRIMARY KEY,
        bot_id        TEXT NOT NULL,
        user_actor_id TEXT,                     -- your handle when you last wrote it
        body          TEXT NOT NULL,
        tags          TEXT NOT NULL DEFAULT '', -- space-separated
        source_run_id TEXT REFERENCES runs(id),
        tainted       INTEGER NOT NULL DEFAULT 0,
        created_by    TEXT NOT NULL,            -- bot | you
        created_at    INTEGER NOT NULL,
        updated_at    INTEGER NOT NULL,
        last_used_at  INTEGER,
        use_count     INTEGER NOT NULL DEFAULT 0,
        deleted_at    INTEGER
    );
    CREATE INDEX memories_by_bot ON memories(bot_id, deleted_at, updated_at);
    CREATE VIRTUAL TABLE memories_fts USING fts5(
        body, tags, content = 'memories', content_rowid = 'id',
        tokenize = 'porter unicode61 remove_diacritics 2'
    );
    CREATE TRIGGER memories_fts_insert AFTER INSERT ON memories BEGIN
        INSERT INTO memories_fts(rowid, body, tags) VALUES (new.id, new.body, new.tags);
    END;
    CREATE TRIGGER memories_fts_delete AFTER DELETE ON memories BEGIN
        INSERT INTO memories_fts(memories_fts, rowid, body, tags)
        VALUES ('delete', old.id, old.body, old.tags);
    END;
    CREATE TRIGGER memories_fts_update AFTER UPDATE OF body, tags ON memories BEGIN
        INSERT INTO memories_fts(memories_fts, rowid, body, tags)
        VALUES ('delete', old.id, old.body, old.tags);
        INSERT INTO memories_fts(rowid, body, tags) VALUES (new.id, new.body, new.tags);
    END;
    ",
    // 20: M2 — notes one bot leaves another (spec §5.5, Appendix A):
    // delivered into the other bot's next run, applied when that run
    // completes, sent again if it doesn't.
    r"
    CREATE TABLE notes (
        id               INTEGER PRIMARY KEY,
        from_bot         TEXT NOT NULL,
        to_bot           TEXT NOT NULL,
        body             TEXT NOT NULL,
        origin_run_id    TEXT REFERENCES runs(id),
        tainted          INTEGER NOT NULL DEFAULT 0,
        status           TEXT NOT NULL DEFAULT 'sent', -- sent | delivered | applied | expired
        delivered_run_id TEXT REFERENCES runs(id),
        created_at       INTEGER NOT NULL,
        applied_at       INTEGER
    );
    CREATE INDEX notes_waiting ON notes(to_bot, status, id);
    CREATE INDEX notes_by_run ON notes(delivered_run_id);
    ",
    // 21: M2 — a question's answer-only run (spec §5.5), linked to the
    // call of the run that asked it: one run per call, however often the
    // asking run is driven again.
    r"
    ALTER TABLE runs ADD COLUMN asked_by_call TEXT;
    CREATE UNIQUE INDEX runs_by_question ON runs(parent_id, asked_by_call)
        WHERE asked_by_call IS NOT NULL;
    ",
    // 22: M2 — trust (spec §16.1): what a tainted run read from outside,
    // and the messages and cards such a run wrote, which taint the runs
    // that read them in turn.
    r"
    ALTER TABLE runs ADD COLUMN taint_sources TEXT NOT NULL DEFAULT '[]';
    ALTER TABLE messages ADD COLUMN tainted INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE cards ADD COLUMN tainted INTEGER NOT NULL DEFAULT 0;
    ",
    // 23: M2 — Files (spec §10.2, Appendix A): what there is to read. The
    // factory's knowledge files have a row each, kept in step with the
    // folder, so they can be pinned and asked for by id.
    r"
    CREATE TABLE artifacts (
        id          INTEGER PRIMARY KEY,
        kind        TEXT NOT NULL,     -- glossary | decision | brief | report | design | ...
        title       TEXT NOT NULL,
        blob_ref    TEXT,
        repo_path   TEXT,              -- a factory file, relative to its root
        origin_type TEXT NOT NULL,     -- factory | run | mail | upload
        origin_id   TEXT,              -- the run's id, for a run's
        pinned      INTEGER NOT NULL DEFAULT 0,
        created_at  INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX artifacts_by_path ON artifacts(repo_path)
        WHERE origin_type = 'factory';
    ",
    // 24: a skill change is an ask of its own kind, not a proposal that
    // reads as one only if it isn't the other.
    r"
    UPDATE approvals SET kind = 'skill_change'
        WHERE kind = 'proposal' AND json_extract(payload, '$.skill') IS NOT NULL;
    ",
    // 25: M3 — secrets given to bots' commands (spec §16.2): the names each
    // command step was given, and when each secret was last given.
    r"
    ALTER TABLE run_steps ADD COLUMN secrets TEXT;
    CREATE TABLE secrets_used (
        name          TEXT PRIMARY KEY,
        last_used_at  INTEGER NOT NULL
    );
    ",
    // 26: M3 — MCP servers (spec §11): the version of each server's entry
    // you allowed, and each tool as its server listed it last, with the
    // version of it you allowed.
    r"
    CREATE TABLE mcp_servers (
        server_id     TEXT PRIMARY KEY,
        trusted_hash  TEXT,
        updated_at    INTEGER NOT NULL
    );
    CREATE TABLE mcp_tools (
        server_id     TEXT NOT NULL,
        tool_name     TEXT NOT NULL,
        schema_hash   TEXT NOT NULL,
        schema_json   TEXT NOT NULL,
        trusted_hash  TEXT,
        first_seen    INTEGER NOT NULL,
        changed_at    INTEGER NOT NULL,
        PRIMARY KEY (server_id, tool_name)
    );
    ",
    // 27: asks from before one named each command's own secrets and showed
    // what a write changes. What they said of either doesn't read any more:
    // without it, an answer gives no secret, and a write says it can't be
    // shown.
    r"
    UPDATE approvals SET payload = json_remove(payload, '$.given')
        WHERE kind = 'permission' AND json_type(payload, '$.given[0]') = 'text';
    UPDATE approvals SET payload = json_remove(payload, '$.content')
        WHERE kind = 'permission' AND json_type(payload, '$.content') IS NOT NULL;
    ",
    // 28: M4 — automations (spec §9.1): whether each is on here, how far
    // its schedule was looked at, what started it, the commits the watched
    // refs had when they were looked at last, and what was seen of each
    // pull request.
    r"
    CREATE TABLE automation_state (
        automation    TEXT PRIMARY KEY,  -- its file's name
        switched      TEXT NOT NULL DEFAULT 'on',  -- on | off | tripped
        switched_at   INTEGER,
        looked_until  INTEGER
    );
    CREATE TABLE automation_fires (
        id          INTEGER PRIMARY KEY,
        automation  TEXT NOT NULL,
        event_key   TEXT NOT NULL,
        outcome     TEXT NOT NULL,     -- started | over_budget | factory_over_budget | too_deep | no_project
        run_id      TEXT REFERENCES runs(id),
        fired_at    INTEGER NOT NULL,
        UNIQUE (automation, event_key)
    );
    CREATE TABLE automations_paused (
        id         INTEGER PRIMARY KEY CHECK (id = 1),
        paused_at  INTEGER NOT NULL
    );
    CREATE TABLE watched_refs (
        project  TEXT NOT NULL,
        ref      TEXT NOT NULL,
        sha      TEXT NOT NULL,
        PRIMARY KEY (project, ref)
    );
    CREATE TABLE watched_repos (
        repo    TEXT PRIMARY KEY,  -- owner/name
        etag    TEXT,
        newest  TEXT,
        since   TEXT               -- the first look's newest
    );
    CREATE TABLE watched_pulls (
        repo    TEXT NOT NULL,
        number  INTEGER NOT NULL,
        head    TEXT NOT NULL,
        state   TEXT NOT NULL,     -- open | closed | merged
        review  INTEGER,
        updated TEXT,              -- when GitHub last changed it
        PRIMARY KEY (repo, number)
    );
    ALTER TABLE runs ADD COLUMN automation TEXT;
    ALTER TABLE runs ADD COLUMN at_commit TEXT;
    ALTER TABLE runs ADD COLUMN went_on INTEGER NOT NULL DEFAULT 0;
    CREATE INDEX runs_by_automation ON runs(automation, created_at)
        WHERE automation IS NOT NULL;
    ",
    // 29: M4 — when the last review of each pull request was given: GitHub
    // numbers a review when it's begun, so the number doesn't say which of
    // two is newer.
    r"
    ALTER TABLE watched_pulls ADD COLUMN reviewed TEXT;
    ",
    // 30: M5 — which run left each ref where, so a commit or pull-request
    // event is known to be a run's (ADR 13: forged lists the refs around
    // each command line); and the runs whose moves couldn't be known.
    r"
    CREATE TABLE run_moves (
        ref     TEXT NOT NULL,
        sha     TEXT NOT NULL,
        run_id  TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
        at      INTEGER NOT NULL
    );
    CREATE INDEX run_moves_by_ref ON run_moves(ref, sha);
    CREATE INDEX run_moves_by_sha ON run_moves(sha);
    CREATE INDEX run_moves_by_run ON run_moves(run_id);
    CREATE TABLE unsettled_runs (
        run_id            TEXT PRIMARY KEY REFERENCES runs(id) ON DELETE CASCADE,
        at                INTEGER NOT NULL,
        -- Whether a look at the branches, and at the pull requests, of its
        -- repository has taken what it moved.
        branches_settled  INTEGER NOT NULL DEFAULT 0,
        pulls_settled     INTEGER NOT NULL DEFAULT 0
    );
    ",
    // 31: workflow runs (spec §9.2) and each attempt at each of their steps.
    r"
    CREATE TABLE workflow_runs (
        id              TEXT PRIMARY KEY,     -- uuid v7
        number          INTEGER NOT NULL UNIQUE,
        workflow        TEXT NOT NULL,
        version         INTEGER NOT NULL,
        -- The workflow as it was when the run started.
        config_snapshot TEXT NOT NULL REFERENCES config_snapshots(id),
        inputs          TEXT NOT NULL,        -- JSON
        status          TEXT NOT NULL,        -- running | paused | completed | failed | cancelled
        -- Each time you resume it, its steps get their attempts again.
        round           INTEGER NOT NULL DEFAULT 1,
        channel         TEXT NOT NULL,
        project         TEXT,
        card            INTEGER,
        -- Its worktree and branch, for one that changes code.
        worktree_path   TEXT,
        branch          TEXT,
        base_sha        TEXT,
        authorization   TEXT NOT NULL,
        root_id         TEXT NOT NULL,
        depth           INTEGER NOT NULL,
        budget_tokens   INTEGER NOT NULL,
        error           TEXT,
        started_at      INTEGER NOT NULL,
        updated_at      INTEGER NOT NULL,
        ended_at        INTEGER
    );
    CREATE INDEX workflow_runs_by_status ON workflow_runs(status);
    CREATE TABLE workflow_steps (
        workflow_run_id TEXT NOT NULL REFERENCES workflow_runs(id) ON DELETE CASCADE,
        step            TEXT NOT NULL,
        attempt         INTEGER NOT NULL,
        round           INTEGER NOT NULL,
        status          TEXT NOT NULL,        -- running | passed | failed | stopped
        run_id          TEXT REFERENCES runs(id),
        outputs         TEXT,                 -- JSON
        error           TEXT,
        started_at      INTEGER NOT NULL,
        ended_at        INTEGER,
        PRIMARY KEY (workflow_run_id, step, attempt)
    );
    CREATE INDEX workflow_steps_by_run ON workflow_steps(run_id);
    -- The workflow run a run is a step of, or the run that led to it is.
    ALTER TABLE runs ADD COLUMN workflow_run TEXT REFERENCES workflow_runs(id);
    ",
    // 32: the workflow a card in Ready starts (spec §10.1), and a card's
    // workflow runs.
    r"
    ALTER TABLE cards ADD COLUMN workflow TEXT;
    CREATE INDEX workflow_runs_by_card ON workflow_runs(card);
    ",
    // 33: an automation that starts a workflow (spec §9.1): the workflow
    // run an event started, and the automation that started each.
    r"
    ALTER TABLE workflow_runs ADD COLUMN automation TEXT;
    CREATE INDEX workflow_runs_by_automation ON workflow_runs(automation);
    ALTER TABLE automation_fires ADD COLUMN workflow_run_id TEXT REFERENCES workflow_runs(id);
    ",
    // 34: a workflow gate (ADR 17): the workflow run an ask is for, so a
    // cancelled run closes its ask and a restarted forged finds it.
    r"
    ALTER TABLE approvals ADD COLUMN workflow_run_id TEXT REFERENCES workflow_runs(id);
    CREATE INDEX approvals_by_workflow_run ON approvals(workflow_run_id);
    ",
    // 35: bots waiting for their setup (ADR 23), and the run that set each
    // up.
    r"
    CREATE TABLE setups (
        bot TEXT PRIMARY KEY,
        state TEXT NOT NULL CHECK (state IN ('waiting', 'started', 'done')),
        run_id TEXT REFERENCES runs(id),
        added_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    ",
    // 36: a comment a tainted run wrote taints a run that reads it, as its
    // card or message would (spec §16.1, ADR 25). A bot's comment from
    // before kept no run, so whether its run was tainted is unknown: it
    // counts as tainted.
    r"
    ALTER TABLE card_comments ADD COLUMN tainted INTEGER NOT NULL DEFAULT 0;
    UPDATE card_comments SET tainted = 1 WHERE trust = 'bot';
    ",
    // 37: the Claude Code session a run goes on with, once it got going
    // (spec §7.3). Of a session started before this was kept, how far it
    // got is unknown: it's resumed, by the run's id, which it had.
    r"
    ALTER TABLE runs ADD COLUMN session TEXT;
    UPDATE runs SET session = id WHERE EXISTS
        (SELECT 1 FROM run_steps WHERE run_id = runs.id AND kind = 'model_call');
    ",
    // 38: a board's own columns (spec §4.4, ADR 39). `column_key` stays
    // what a card's column acts as, which is all that a rule reads; the id
    // says which of its board's it is, NULL for one of the five.
    r"
    ALTER TABLE cards ADD COLUMN column_id TEXT;
    ",
];

/// The schema version this build writes: one per entry in `MIGRATIONS`.
pub const SCHEMA_VERSION: u32 = 38;
const _: () = assert!(MIGRATIONS.len() == SCHEMA_VERSION as usize);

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
            .prepare("SELECT author, tainted FROM card_comments ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            tainted,
            [
                ("you".to_string(), false),
                ("bot:qa".to_string(), true),
                ("forge".to_string(), false)
            ]
        );
    }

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
            "INSERT INTO cards (number, column_key, rank, title, description, priority, labels, \
             blocked_by, version, created_by, created_at, updated_at) \
             VALUES (1, 'in_progress', 1, 't', '', 'normal', '[]', '[]', 1, 'you', 1, 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, &dir.path().join("backups")).unwrap();
        let card = crate::cards::get(&conn, 1).unwrap().unwrap();
        assert_eq!(card.place(), forge_core::board::Column::InProgress.into());
    }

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
