//! The migrations themselves, in order: a new one goes at the end, and one
//! that's here never changes, for some database has run it.

pub(super) const MIGRATIONS: &[&str] = &[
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
    // 39: automations are called routines (spec §9.1, ADR 40): their tables
    // and columns, and the word in what's stored as JSON and in the log, so
    // that one name is read everywhere. Only keys and kinds Forge wrote:
    // what people and bots wrote stays as written.
    r"
    ALTER TABLE automation_state RENAME TO routine_state;
    ALTER TABLE routine_state RENAME COLUMN automation TO routine;
    ALTER TABLE automation_fires RENAME TO routine_fires;
    ALTER TABLE routine_fires RENAME COLUMN automation TO routine;
    ALTER TABLE automations_paused RENAME TO routines_paused;
    DROP INDEX runs_by_automation;
    ALTER TABLE runs RENAME COLUMN automation TO routine;
    CREATE INDEX runs_by_routine ON runs(routine, created_at)
        WHERE routine IS NOT NULL;
    DROP INDEX workflow_runs_by_automation;
    ALTER TABLE workflow_runs RENAME COLUMN automation TO routine;
    CREATE INDEX workflow_runs_by_routine ON workflow_runs(routine);

    UPDATE workflow_runs SET inputs = json_remove(
            json_set(inputs, '$.told.routine', json_extract(inputs, '$.told.automation')),
            '$.told.automation')
        WHERE json_type(inputs, '$.told.automation') IS NOT NULL;
    -- json(): out of a subquery the array is only its text.
    UPDATE approvals SET payload = json_set(payload, '$.moving.sets_off',
            json((SELECT json_group_array(json_object(
                 'routine', json_extract(value, '$.automation'),
                 'starts', json_extract(value, '$.starts')))
             FROM json_each(approvals.payload, '$.moving.sets_off'))))
        WHERE kind = 'permission' AND json_type(payload, '$.moving.sets_off') = 'array';

    UPDATE events SET data = json_remove(
            json_set(data, '$.routine', json_extract(data, '$.automation')),
            '$.automation')
        WHERE (kind LIKE 'automation.%' OR kind LIKE 'run.%')
            AND json_type(data, '$.automation') IS NOT NULL;
    UPDATE events SET subject = 'routine' || substr(subject, length('automation') + 1)
        WHERE kind LIKE 'automation.%';
    UPDATE events SET kind = 'routine' || substr(kind, length('automation') + 1)
        WHERE kind LIKE 'automation.%';
    UPDATE consumer_offsets SET consumer = 'routines' WHERE consumer = 'automations';

    -- A version you trusted in the old folder is in force nowhere: it's
    -- read no more, so its file going is no change to ask you about.
    DELETE FROM factory_files
        WHERE path GLOB 'automations/*' OR path GLOB 'templates/*/automations/*';
    ",
    // 40: a card is a place to write in (ADR 46), so each has its row in
    // `channels`, and what was a comment on it is a message there. The log's
    // `card.commented` goes with the table: the message says the same. A
    // mention of you names its message, in the channel it's asked in; for
    // one in a comment, which it was isn't known, so it's only on the card.
    r"
    INSERT INTO channels (name, source, created_at)
        SELECT '#' || number, 'card', created_at FROM cards;
    INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at, tainted)
        SELECT 'comment-' || id, '#' || card,
            CASE WHEN author LIKE 'bot:%' THEN substr(author, 5) ELSE author END,
            CASE WHEN author LIKE 'bot:%' THEN 'bot' ELSE author END,
            trust, body, created_at, tainted
        FROM card_comments ORDER BY id;
    DROP TABLE card_comments;
    DELETE FROM events WHERE kind = 'card.commented';

    UPDATE approvals SET
            channel = '#' || json_extract(payload, '$.written.card'),
            payload = json_set(payload,
                '$.channel', '#' || json_extract(payload, '$.written.card'),
                '$.text', replace(json_extract(payload, '$.text'),
                    'On card #' || json_extract(payload, '$.written.card') || ': ', ''))
        WHERE kind = 'mention' AND json_type(payload, '$.written.card') = 'integer';
    UPDATE approvals SET payload = json_remove(
            json_set(payload, '$.message', json_extract(payload, '$.written.message')),
            '$.written')
        WHERE kind = 'mention' AND json_type(payload, '$.written') IS NOT NULL;
    ",
    // 41: projects are kept here (spec §4.4, ADR 46). Which there were, and
    // which was the default, was only partly known here: `local.toml` had
    // the rest, so `projects::settle` makes them as the factory opens. What
    // was seen of a repository is its folder's, whose name the project had.
    // `boards.toml` is read no more, so its file going is no change to ask
    // you about.
    r"
    CREATE TABLE projects (
        name       TEXT PRIMARY KEY,
        about      TEXT NOT NULL,
        folder     TEXT,             -- its name in local.toml
        columns    TEXT,             -- JSON; NULL: the five
        bots       TEXT NOT NULL,    -- JSON
        main       INTEGER NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX one_main_project ON projects(main) WHERE main;
    ALTER TABLE watched_refs RENAME COLUMN project TO folder;
    DELETE FROM factory_files WHERE path = 'boards.toml';
    ",
    // 42: a file a run edited as it's shown, from the run's folder, with
    // its lines in and out, for the ask whether a card is done (spec §8.4).
    // Of an edit from before, and of a file that's no text, no lines are
    // known.
    r"
    ALTER TABLE file_changes ADD COLUMN shown TEXT;
    ALTER TABLE file_changes ADD COLUMN added INTEGER;
    ALTER TABLE file_changes ADD COLUMN removed INTEGER;
    ",
    // 43: a project has the chat (ADR 46), so each has its row in
    // `channels`. One made under a channel's name has that one's.
    // `channels.toml` is read no more, so its file going is no change to
    // ask you about.
    r"
    INSERT OR IGNORE INTO channels (name, source, created_at)
        SELECT name, 'project', created_at FROM projects;
    DELETE FROM factory_files
        WHERE path = 'channels.toml' OR path GLOB 'templates/*/channels.toml';
    ",
    // 44: a card works in its own copy of the repository (spec §7.1), or in
    // your checkout and why. One whose work began in the checkout before
    // there were copies left it there, so it goes on there; so does a
    // workflow run, in the worktree it has.
    r"
    CREATE TABLE card_copies (
        card       INTEGER PRIMARY KEY REFERENCES cards(number),
        repository TEXT NOT NULL,    -- the folder it's a copy of
        path       TEXT NOT NULL UNIQUE,
        branch     TEXT NOT NULL,
        base_sha   TEXT NOT NULL,
        onto       TEXT NOT NULL,    -- the branch its work goes back to
        there      INTEGER NOT NULL, -- 0 before it's made and once it's removed
        tip        TEXT NOT NULL,
        unlanded   TEXT,             -- JSON: a commit the branch is to take
        changed    TEXT,             -- JSON
        left_out   TEXT NOT NULL,    -- JSON
        problem    TEXT,
        used_at    INTEGER NOT NULL
    );
    CREATE TABLE card_checkouts (
        card INTEGER PRIMARY KEY REFERENCES cards(number),
        why  TEXT NOT NULL
    );
    INSERT INTO card_checkouts (card, why)
        SELECT number, 'its work began there before cards had copies' FROM cards
        WHERE column_key != 'done' AND number IN
            (SELECT card FROM runs WHERE workspace = 'checkout' AND status != 'queued');
    ",
    // 45: your yes brings a card's work in (spec §10.1), and Forge says on
    // the card what came of it.
    r"
    CREATE TABLE card_arrivals (
        card       INTEGER PRIMARY KEY REFERENCES cards(number),
        repository TEXT NOT NULL,    -- the folder it comes into
        tip        TEXT NOT NULL,    -- the commit you said yes to
        agreed_at  INTEGER NOT NULL,
        approval   INTEGER NOT NULL,
        turn       INTEGER,          -- NULL if it doesn't come in now
        step       TEXT NOT NULL,    -- JSON
        missed     TEXT,             -- JSON: the last time it didn't come in
        unclean    INTEGER NOT NULL DEFAULT 0 -- its copy has a merge's files
    );
    ALTER TABLE messages ADD COLUMN news TEXT; -- JSON
    -- Cards in Ready that start once your checkout is on a branch.
    CREATE TABLE cards_held (card INTEGER PRIMARY KEY REFERENCES cards(number));
    ",
    // 46: a tool's result is kept once, as the message that gave it to the
    // model; its step names that message by its number. A step's copy goes
    // only where a result after its call has the very same text. The call's
    // message is the number in its key, `<run>/<message>/<place>`, and its
    // result is one of the next few, so few are read: they can be large. In
    // one UPDATE, as each would write the copies anew.
    r"
    ALTER TABLE run_steps ADD COLUMN result INTEGER; -- a run_messages.seq
    UPDATE run_steps SET result = told.seq, output = NULL
        FROM (SELECT s.run_id, s.n,
                (SELECT m.seq FROM run_messages m
                 WHERE m.run_id = s.run_id
                    AND m.seq > CAST(substr(s.idempotency_key, length(s.run_id) + 2) AS INTEGER)
                    AND m.role = 'tool' AND m.content = s.output
                 ORDER BY m.seq LIMIT 1) AS seq
            FROM run_steps s
            WHERE s.kind = 'tool_call' AND s.output IS NOT NULL) AS told
        WHERE told.seq IS NOT NULL
            AND run_steps.run_id = told.run_id AND run_steps.n = told.n;
    ",
    // 47: a project's files and their versions (ADR 55). A number is never
    // given again: one said of a file that's gone names no other. A project
    // that has files can't go without them. A version's text is its last
    // column, so a sum of `bytes` reads none of it. And which runs are part
    // of a setup, for good: of those from before, each setup's latest and
    // those forged started, as it starts no others by its own word. A run
    // your answer started isn't known for one once a later answer's took its
    // place, so each that you talk to and that can still go on counts, if its
    // bot's setup was ever started.
    r"
    ALTER TABLE runs ADD COLUMN setup INTEGER NOT NULL DEFAULT 0; -- 1: part of its bot's setup
    UPDATE runs SET setup = 1
        WHERE authorization = 'system'
            OR id IN (SELECT run_id FROM setups)
            OR (authorization = 'you_confirmed' AND mode = 'interactive'
                AND card IS NULL AND routine IS NULL
                AND status NOT IN ('completed', 'failed', 'cancelled', 'rejected')
                AND bot IN (SELECT bot FROM setups WHERE run_id IS NOT NULL));
    CREATE TABLE project_files (
        number     INTEGER PRIMARY KEY AUTOINCREMENT,
        project    TEXT NOT NULL REFERENCES projects(name),
        name       TEXT NOT NULL,
        yours      INTEGER NOT NULL DEFAULT 0, -- 1: you sent it
        removed_at INTEGER,                    -- NULL while it's there
        UNIQUE (project, name)
    );
    CREATE TABLE project_file_versions (
        file       INTEGER NOT NULL REFERENCES project_files(number) ON DELETE CASCADE,
        version    INTEGER NOT NULL,
        run_id     TEXT REFERENCES runs(id),   -- NULL: you
        tainted    INTEGER NOT NULL,
        bytes      INTEGER NOT NULL,
        created_at INTEGER NOT NULL,
        text       TEXT NOT NULL,
        PRIMARY KEY (file, version)
    );
    ",
    // 48: a run at your Claude limit waits across a restart (spec §7.2): when
    // it's over is kept with it, and when the limit resets with Forge's
    // notice of it.
    r"
    ALTER TABLE runs ADD COLUMN limit_over_at INTEGER;       -- NULL unless it waits for that
    ALTER TABLE messages ADD COLUMN limit_resets_at INTEGER; -- for that notice
    ",
    // 49: a bot keeps its face (spec §17.4). The bots there are get theirs
    // as the factory loads, which knows them.
    r"
    CREATE TABLE bot_faces (
        bot   TEXT PRIMARY KEY,
        shape INTEGER NOT NULL, -- 0 to 11
        hue   INTEGER NOT NULL  -- 0 to 11
    );
    ",
    // 50: chats with single bots are over, and setups with them (ADR 51). A
    // run of a setup that isn't over goes on, and still only reads its
    // project's files (ADR 55): its mode says so now. It's each that was part
    // of one, and each that may be while its bot's is open: one you talk to
    // where the setup is.
    //
    // What's still open in a bot's chat goes to the factory's, where it can
    // be answered and is answered: each run that isn't over, with what it
    // said and the message that asked it; each ask that waits, with the
    // message that shows it and the one it names; and each workflow run. The
    // rest of a chat stays where it was written.
    r"
    UPDATE runs SET mode = 'setup'
        WHERE status NOT IN ('completed', 'failed', 'cancelled', 'rejected')
            AND mode NOT IN ('question', 'roll_call')
            AND (setup = 1 OR (card IS NULL AND routine IS NULL
                AND authorization IN ('system', 'you_confirmed')
                AND EXISTS (SELECT 1 FROM setups JOIN runs AS latest ON latest.id = setups.run_id
                    WHERE setups.state = 'started' AND setups.bot = runs.bot
                        AND latest.channel = runs.channel)));
    ALTER TABLE runs DROP COLUMN setup;
    DROP TABLE setups;

    INSERT OR IGNORE INTO channels (name, source, created_at)
        SELECT 'all', 'factory', created_at FROM channels
        WHERE name GLOB '@*' ORDER BY created_at LIMIT 1;
    UPDATE messages SET channel = 'all'
        WHERE channel GLOB '@*' AND (
            run_id IN (SELECT id FROM runs WHERE channel GLOB '@*'
                AND status NOT IN ('completed', 'failed', 'cancelled', 'rejected'))
            OR id IN (SELECT trigger_message FROM runs WHERE channel GLOB '@*'
                AND status NOT IN ('completed', 'failed', 'cancelled', 'rejected'))
            OR id IN (SELECT json_extract(payload, '$.message') FROM approvals
                WHERE status = 'pending' AND channel GLOB '@*'
                    AND kind IN ('mention', 'run_start'))
            OR json_extract(approval, '$.asks.id') IN (SELECT id FROM approvals
                WHERE status = 'pending' AND channel GLOB '@*'));
    UPDATE approvals SET payload = json_set(payload, '$.channel', 'all')
        WHERE status = 'pending' AND kind IN ('mention', 'run_start')
            AND json_extract(payload, '$.channel') GLOB '@*';
    UPDATE approvals SET channel = 'all' WHERE status = 'pending' AND channel GLOB '@*';
    UPDATE runs SET channel = 'all' WHERE channel GLOB '@*'
        AND status NOT IN ('completed', 'failed', 'cancelled', 'rejected');
    UPDATE workflow_runs SET channel = 'all' WHERE channel GLOB '@*'
        AND status NOT IN ('completed', 'failed', 'cancelled');
    ",
    // 51: distinguish Claude Code's reset from Forge's retry even when
    // both happen to be exactly an hour away. NULL for older notices,
    // whose provenance cannot be recovered from the time alone.
    r"
    ALTER TABLE messages ADD COLUMN limit_reset_said INTEGER
        CHECK (limit_reset_said IN (0, 1));
    ",
    // 52: optional lead reports (ADR 62). Pending batches survive a restart;
    // consumed card rounds and report starts prevent repeated updates. What
    // each card's work came to last is its first round's outcome, so that a
    // card finished before this upgrade still has one to tell when done:
    // its bot's run, or its workflow run, whichever began later. A workflow
    // run that still goes, waits at a gate or is held up by you has none.
    r"
    CREATE TABLE report_batches (
        id         INTEGER PRIMARY KEY,
        place      TEXT NOT NULL,
        opened_at  INTEGER NOT NULL,
        ready_at   INTEGER NOT NULL,
        run_id     TEXT UNIQUE,
        started_at INTEGER,
        closed_at  INTEGER
    );
    CREATE INDEX report_batches_pending ON report_batches(closed_at, ready_at);
    CREATE TABLE report_cards (
        card     INTEGER PRIMARY KEY REFERENCES cards(number),
        round    INTEGER NOT NULL DEFAULT 0,
        consumed INTEGER NOT NULL DEFAULT 0 CHECK (consumed IN (0, 1)),
        outcome  TEXT
    );
    INSERT INTO report_cards (card, outcome)
        SELECT card, 'run:' || id FROM runs
            WHERE status IN ('completed', 'failed') AND card IN (SELECT number FROM cards)
                AND number IN (SELECT MAX(number) FROM runs
                    WHERE mode <> 'workflow_step' GROUP BY card)
                AND NOT EXISTS (SELECT 1 FROM workflow_runs AS later
                    WHERE later.card = runs.card AND later.started_at > runs.created_at);
    INSERT INTO report_cards (card, outcome)
        SELECT card, 'workflow:' || id FROM workflow_runs
            WHERE (status IN ('completed', 'failed') OR (status = 'paused'
                    AND error <> 'you paused it' AND error NOT LIKE 'you stopped %'))
                AND card IN (SELECT number FROM cards)
                AND number IN (SELECT MAX(number) FROM workflow_runs GROUP BY card)
                AND NOT EXISTS (SELECT 1 FROM runs AS later
                    WHERE later.card = workflow_runs.card AND later.mode <> 'workflow_step'
                        AND later.created_at >= workflow_runs.started_at);
    CREATE TABLE report_items (
        key          TEXT PRIMARY KEY,
        batch        INTEGER NOT NULL REFERENCES report_batches(id),
        kind         TEXT NOT NULL CHECK (kind IN ('finished', 'failed', 'needs_you', 'project_done')),
        source       TEXT NOT NULL,
        card         INTEGER REFERENCES cards(number),
        round        INTEGER,
        include_card INTEGER NOT NULL CHECK (include_card IN (0, 1)),
        created_at   INTEGER NOT NULL
    );
    CREATE INDEX report_items_batch ON report_items(batch);
    ",
    // 53: a memory says which project it's from (ADR 52). NULL for yours, and
    // for each from before: projects were set up after many of those runs, so
    // the name their run has now may not be what they were about.
    r"
    ALTER TABLE memories ADD COLUMN project TEXT;
    ",
    // 54: a note a card's run left the lead waits for a run of the lead's own
    // that passes it on (ADR 52). Those from before are given to the lead's
    // next run as they were to be, so an upgrade starts nothing.
    r"
    ALTER TABLE notes ADD COLUMN finding INTEGER NOT NULL DEFAULT 0;
    ",
    // 55: the cards you're to be asked about once nobody works on them (ADR
    // 65). `answered_run` is the newest run when you last said that the card
    // isn't done: what's asked is about those after it. A card you're asked
    // about now is due, so that its ask comes back if work takes it away. Of
    // one you answered before, the runs that hadn't ended by your last no
    // count, and all of one you never said no to.
    r"
    CREATE TABLE finished_cards (
        card         INTEGER PRIMARY KEY REFERENCES cards(number),
        due          INTEGER NOT NULL DEFAULT 0 CHECK (due IN (0, 1)),
        workflow     TEXT,
        answered_run INTEGER NOT NULL DEFAULT 0
    );
    INSERT INTO finished_cards (card, due, workflow, answered_run)
        SELECT asked.card, asked.due, asked.workflow, COALESCE(
            (SELECT MIN(number) - 1 FROM runs
                WHERE (card = asked.card OR channel = '#' || asked.card)
                    AND (finished_at IS NULL OR finished_at > asked.said_no)),
            (SELECT MAX(number) FROM runs), 0)
        FROM (SELECT json_extract(payload, '$.card') AS card,
                MAX(status = 'pending') AS due,
                MAX(CASE WHEN status = 'pending'
                    THEN json_extract(payload, '$.workflow') END) AS workflow,
                COALESCE(MAX(CASE WHEN status = 'rejected' THEN resolved_at END), 0) AS said_no
            FROM approvals WHERE kind = 'done' GROUP BY 1) AS asked
        WHERE asked.card IN (SELECT number FROM cards);
    ",
];

/// The schema version this build writes: one per entry in `MIGRATIONS`.
pub const SCHEMA_VERSION: u32 = 55;
const _: () = assert!(MIGRATIONS.len() == SCHEMA_VERSION as usize);
