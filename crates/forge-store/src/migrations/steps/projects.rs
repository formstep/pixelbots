//! The migrations since a factory has projects (ADR 46), 40 and on: their
//! chats, files and cards, each card's copy and its way in, and what you're
//! asked and told about those.

pub(super) const STEPS: [&str; 28] = [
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
    // isn't done: what's asked is about those after it. An ask that's open is
    // about its card's last run alone, also where another still goes on: it
    // ends, and its card is due, so that it comes back once the card is
    // quiet, about all that was done. One in Done has nothing to be asked.
    // Of a card you answered before, the runs that hadn't ended by your last
    // no count, and all of one you never said no to.
    r"
    CREATE TABLE finished_cards (
        card         INTEGER PRIMARY KEY REFERENCES cards(number),
        due          INTEGER NOT NULL DEFAULT 0 CHECK (due IN (0, 1)),
        workflow     TEXT,
        answered_run INTEGER NOT NULL DEFAULT 0
    );
    INSERT INTO finished_cards (card, due, workflow, answered_run)
        SELECT asked.card, asked.due AND cards.column_key != 'done', asked.workflow, COALESCE(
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
        JOIN cards ON cards.number = asked.card;
    UPDATE approvals SET status = 'expired', resolved_by = 'forge',
            resolved_at = unixepoch() * 1000
        WHERE kind = 'done' AND status = 'pending';
    -- What mends a check is kept without the end that an ask gives it.
    UPDATE card_arrivals SET missed = json_set(missed, '$.cause.other.to_do',
            replace(missed ->> '$.cause.other.to_do', ', or try again with `y`.', ''))
        WHERE missed ->> '$.cause.other.to_do' IS NOT NULL;
    UPDATE approvals SET payload = json_set(payload, '$.missed.cause.other.to_do',
            replace(payload ->> '$.missed.cause.other.to_do', ', or try again with `y`.', ''))
        WHERE kind = 'done' AND payload ->> '$.missed.cause.other.to_do' IS NOT NULL;
    ",
    // 56: a memory is its project's, or for every project (ADR 67). Those you
    // wrote are for every project, as none names one. One a bot saved before
    // its project was kept is neither: which it was isn't known.
    r"
    ALTER TABLE memories ADD COLUMN general INTEGER NOT NULL DEFAULT 0
        CHECK (general IN (0, 1));
    UPDATE memories SET general = 1 WHERE created_by = 'you' AND tainted = 0;
    ",
    // 57: bots replace and drop their memories (ADR 67). Each says what it
    // was learned from, which it took the place of and which says the same;
    // one that's gone, how, in which run and why. All that went before this
    // was deleted by you.
    r"
    ALTER TABLE memories ADD COLUMN why TEXT;
    ALTER TABLE memories ADD COLUMN replaces INTEGER
        REFERENCES memories(id) ON DELETE SET NULL;
    ALTER TABLE memories ADD COLUMN same_as INTEGER
        REFERENCES memories(id) ON DELETE SET NULL;
    ALTER TABLE memories ADD COLUMN gone TEXT
        CHECK (gone IN ('replaced', 'dropped', 'made_room', 'deleted'));
    ALTER TABLE memories ADD COLUMN gone_run_id TEXT REFERENCES runs(id);
    ALTER TABLE memories ADD COLUMN gone_why TEXT;
    CREATE UNIQUE INDEX memories_replaces ON memories(replaces) WHERE replaces IS NOT NULL;
    UPDATE memories SET gone = 'deleted' WHERE deleted_at IS NOT NULL;
    ",
    // 58: an earlier bot's memories go as a new bot gets its id. A column's
    // CHECK can't be changed, so the column is made anew.
    r"
    ALTER TABLE memories RENAME COLUMN gone TO gone_before;
    ALTER TABLE memories ADD COLUMN gone TEXT
        CHECK (gone IN ('replaced', 'dropped', 'made_room', 'deleted', 'earlier_bot'));
    UPDATE memories SET gone = gone_before;
    ALTER TABLE memories DROP COLUMN gone_before;
    ",
    // 59: what a paired phone wrote (docs/spec-relay.md §5.5): each request
    // once, by the id the phone gave it, with a digest of what it asked and
    // the result it got; without one while it's being done. An answer given
    // on a phone says on which (§5.8).
    r"
    CREATE TABLE phone_requests (
        phone       INTEGER NOT NULL,
        request_id  TEXT NOT NULL,
        digest      TEXT NOT NULL,
        result_json TEXT,
        created_at  INTEGER NOT NULL,
        PRIMARY KEY (phone, request_id)
    ) WITHOUT ROWID;
    ALTER TABLE approvals ADD COLUMN via INTEGER;
    ",
    // 60: what a card's work came to, as its bot shows it (ADR 70).
    r"
    CREATE TABLE results (
        card       INTEGER PRIMARY KEY REFERENCES cards(number),
        run_id     TEXT NOT NULL REFERENCES runs(id),
        words      TEXT NOT NULL,             -- what's different now
        tried      TEXT NOT NULL,             -- JSON array of {words, worked}
        tainted    INTEGER NOT NULL CHECK (tainted IN (0, 1)),
        created_at INTEGER NOT NULL
    );
    CREATE TABLE result_pictures (
        card      INTEGER NOT NULL REFERENCES results(card) ON DELETE CASCADE,
        side      TEXT NOT NULL CHECK (side IN ('before', 'after')),
        mime_type TEXT NOT NULL,
        bytes     BLOB NOT NULL,
        PRIMARY KEY (card, side)
    );
    ",
    // 61: what a phone's answer was signed over, and its signature
    // (docs/spec-relay.md §6.2); neither for an answer that needs none.
    r"
    ALTER TABLE approvals ADD COLUMN via_shown TEXT;
    ALTER TABLE approvals ADD COLUMN via_signature TEXT;
    ",
    // 62: a project you deleted whose folders and older copies of the
    // database aren't gone yet (ADR 71): written as its rows go, so that a
    // forged that's stopped then goes on. The three are kept apart: a folder
    // or an older copy that stays mustn't cost the copies made since.
    r"
    CREATE TABLE deletes_unfinished (
        id      INTEGER PRIMARY KEY,
        erased  INTEGER NOT NULL DEFAULT 0 CHECK (erased IN (0, 1)), -- from the database's file
        copies  TEXT NOT NULL DEFAULT '[]', -- JSON, the older copies left, by name, once it's erased
        folders TEXT NOT NULL -- JSON, those left: its runs' ids, and `card-80` for a card's copy
    );
    ",
    // 63: a memory has a score, in hundredths (ADR 67, point 14). Those from
    // before start as they would now, but that nobody knows which you told a
    // bot for one project; their first week starts here. `memory_judged` is
    // what each run said of one, and the run that saved it counts as one
    // that said it held. Two that say the same become one, `merged_into`. A
    // column's CHECK can't be changed, so `gone` is made anew for `faded`.
    r"
    ALTER TABLE memories ADD COLUMN score INTEGER NOT NULL DEFAULT 50;
    UPDATE memories SET score = CASE WHEN tainted = 1 THEN 40 WHEN general = 1 THEN 70 ELSE 50 END;
    ALTER TABLE memories ADD COLUMN weighed_at INTEGER NOT NULL DEFAULT 0;
    UPDATE memories SET weighed_at = unixepoch() * 1000;
    ALTER TABLE memories ADD COLUMN merged_into INTEGER
        REFERENCES memories(id) ON DELETE SET NULL;
    CREATE TABLE memory_judged (
        memory INTEGER NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
        run_id TEXT NOT NULL REFERENCES runs(id),
        held   INTEGER NOT NULL CHECK (held IN (0, 1)), -- 0: it was wrong
        card   INTEGER,                                 -- the one the run was on, if any
        at     INTEGER NOT NULL,
        PRIMARY KEY (memory, run_id, held)
    ) WITHOUT ROWID;
    INSERT INTO memory_judged (memory, run_id, held, card, at)
        SELECT m.id, r.id, 1, COALESCE(r.card, CASE WHEN r.channel LIKE '#%'
                THEN CAST(substr(r.channel, 2) AS INTEGER) END), m.created_at
            FROM memories m JOIN runs r ON r.id = m.source_run_id;
    ALTER TABLE memories RENAME COLUMN gone TO gone_before;
    ALTER TABLE memories ADD COLUMN gone TEXT
        CHECK (gone IN ('replaced', 'dropped', 'made_room', 'deleted', 'earlier_bot', 'faded'));
    UPDATE memories SET gone = gone_before;
    ALTER TABLE memories DROP COLUMN gone_before;
    ",
    // 64: a bot you deleted (ADR 71) keeps its face on what it said and did.
    // One whose files forged is still to remove is in `bots_leaving`, so one
    // that was killed before it had goes on when it's started.
    r"
    ALTER TABLE bot_faces ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1));
    CREATE TABLE bots_leaving (
        bot    TEXT PRIMARY KEY,
        folder TEXT NOT NULL              -- in the factory: `bots/reviewer`
    ) WITHOUT ROWID;
    ",
    // 65: a person's factory-wide pause survives daemon restarts.
    r"
    CREATE TABLE factory_pause (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        paused_at INTEGER NOT NULL
    );
    ",
    // 66: ownership is kept for new brief proposals only. Older specs stay
    // factory knowledge; deleting a project leaves its disk documents there.
    r"
    ALTER TABLE proposals ADD COLUMN project TEXT REFERENCES projects(name) ON DELETE SET NULL;
    ALTER TABLE artifacts ADD COLUMN project TEXT REFERENCES projects(name) ON DELETE SET NULL;
    ",
    // 67: old bot names stay reserved; a rename's file work survives a crash.
    r"
    CREATE TABLE renamed_bots (old TEXT PRIMARY KEY, bot TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE bot_rename_pending (id INTEGER PRIMARY KEY CHECK (id = 1), plan TEXT NOT NULL);
    ",
];
