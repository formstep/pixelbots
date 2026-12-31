//! The log, a page the factory page opens (spec §10.4): one searchable timeline of
//! every event, read with `event.query` and kept current from the
//! subscription.

use forge::text::{at_place, clean};
use forge_proto::{EventRecord, LEAD_CHAT, ToolCalled, WaitReason};
use serde::Deserialize;
use serde_json::Value;

/// The most events the page holds; older ones fall off the top.
const KEEP: usize = 2000;

/// What the log shows.
#[derive(Debug, Default)]
pub struct EventLog {
    /// Oldest first.
    pub events: Vec<EventRecord>,
    /// The search in force; empty for everything.
    pub search: String,
    /// The search being typed after `f`, until ⏎ or esc.
    pub typing: Option<String>,
    /// The selected event, counted from the newest.
    pub from_newest: usize,
    pub loaded: bool,
}

impl EventLog {
    /// A page from `event.query` for `search`; one for an older search is
    /// dropped.
    pub fn loaded(&mut self, search: &str, events: Vec<EventRecord>) {
        if search != self.search {
            return;
        }
        self.events = events;
        self.from_newest = 0;
        self.loaded = true;
    }

    /// An event as it happens, if the search lets it in.
    pub fn take(&mut self, e: &EventRecord) {
        if !self.loaded || !matches(e, &self.search) {
            return;
        }
        if self.events.last().is_some_and(|last| last.seq >= e.seq) {
            return;
        }
        self.events.push(e.clone());
        if self.events.len() > KEEP {
            self.events.remove(0);
        }
        // Keep the selection on the same event unless it's on the newest.
        if self.from_newest > 0 {
            self.from_newest += 1;
        }
    }

    /// Move `by` events on, or back when it's less than 0, stopping at the
    /// ends.
    pub fn step(&mut self, by: isize) {
        let last = self.events.len().saturating_sub(1);
        let back = by.saturating_neg();
        self.from_newest = self.from_newest.saturating_add_signed(back).min(last);
    }

    /// Select the event numbered `seq`, if it's still kept.
    pub fn pick(&mut self, seq: i64) {
        if let Some(from_newest) = self.events.iter().rev().position(|e| e.seq == seq) {
            self.from_newest = from_newest;
        }
    }

    /// The selected event's index in `events`.
    pub fn selected(&self) -> Option<usize> {
        self.events.len().checked_sub(1 + self.from_newest)
    }
}

/// The same test `event.query` applies: kind, subject or data contain the
/// search, ignoring case.
fn matches(e: &EventRecord, search: &str) -> bool {
    let search = search.trim().to_lowercase();
    search.is_empty()
        || format!("{} {} {}", e.kind, e.subject, e.data)
            .to_lowercase()
            .contains(&search)
}

/// One line about an event: what happened to what, in words.
pub fn describe(e: &EventRecord) -> String {
    let d = &e.data;
    let s = |key: &str| d[key].as_str().unwrap_or_default();
    let text = match e.kind.as_str() {
        "message.posted" | "message.shared" => {
            let first = s("text").lines().next().unwrap_or_default();
            format!("{}: {first}", s("author"))
        }
        ToolCalled::KIND => {
            let (verb, target) = super::activity::words(s("tool"), s("summary"));
            let did = format!("{verb} {target}");
            match s("status") {
                "finished" => did.trim().to_string(),
                status => format!("{} · {status}", did.trim()),
            }
        }
        "permission.decided" => {
            let outcome = match s("outcome") {
                "allow" => "allowed",
                "deny" => "denied",
                "ask" => "asks you about",
                other => other,
            };
            format!("{outcome} {} `{}`", s("capability"), s("target"))
        }
        "run.granted" => granted(s("grant")),
        "run.tainted" if s("source").is_empty() => format!("{} read untrusted content", s("bot")),
        "run.tainted" => format!("{} read untrusted content: {}", s("bot"), s("source")),
        "file.written" | "file.deleted" => s("path").to_string(),
        "git.snapshot" => format!("{} saved before `{}`", s("git_ref"), s("command")),
        "git.restored" => format!("snapshot {} put back", d["id"]),
        "factory.trusted" if d["deleted"] == true => format!("{} is gone", s("path")),
        "factory.trusted" => format!("{} is trusted", s("path")),
        kind if kind.starts_with("run.") => {
            let error = d["error"]
                .as_str()
                .map(|e| format!(": {e}"))
                .unwrap_or_default();
            let waits = WaitReason::deserialize(&d["wait_reason"])
                .map(|why| format!(" · {}", forge::runs::waits(why)))
                .unwrap_or_default();
            let place = at_place(s("channel"));
            format!("{} {place}{waits}{error}", s("bot"))
        }
        // Forge asks it, after the last run of the card's bot.
        "approval.requested" if s("kind") == "done" => {
            format!("{} is finished: done?", s("channel"))
        }
        "approval.requested" => format!("{} asks: {}", s("requested_by"), s("kind")),
        "approval.edited" => format!("you edited {}'s {}", s("requested_by"), s("kind")),
        "memory.saved" | "memory.updated" | "memory.deleted" => memory_line(e),
        "note.sent" | "note.delivered" | "note.applied" | "note.returned" => note_line(e),
        kind if kind.starts_with("approval.") => {
            format!(
                "{}'s {} ask is {}",
                s("requested_by"),
                s("kind"),
                s("status")
            )
        }
        _ => plain(d),
    };
    clean(&text).replace('\n', " ")
}

/// A memory saved, edited or gone (spec §5.3, §10.4).
fn memory_line(e: &EventRecord) -> String {
    let d = &e.data;
    let bot = d["bot"].as_str().unwrap_or("a bot");
    let in_run = |key: &str| {
        let run = d[key].as_i64();
        run.map(|n| format!(" in run #{n}")).unwrap_or_default()
    };
    match e.kind.as_str() {
        "memory.saved" if d["created_by"] == "you" => format!("you wrote a memory for {bot}"),
        "memory.saved" => {
            let run = in_run("run");
            let mark = if d["tainted"] == true {
                ", marked ! (after untrusted content)"
            } else {
                ""
            };
            format!("{bot} saved a memory{run}{mark}")
        }
        "memory.updated" => format!("you edited {bot}'s memory"),
        _ => match d["gone"].as_str() {
            Some("replaced") => format!("{bot} replaced a memory{}", in_run("gone_run")),
            Some("dropped") => format!("{bot} dropped a memory{}", in_run("gone_run")),
            Some("made_room") => {
                format!("{bot}'s memory with the lowest score made room for a new one")
            }
            Some("faded") => format!("a memory of {bot}'s went: not needed for a while"),
            Some("earlier_bot") => format!("a memory of an earlier {bot} went for the new one"),
            _ => format!("you deleted {bot}'s memory"),
        },
    }
}

/// A note's trail (spec §5.5): sent → delivered to run N → applied.
fn note_line(e: &EventRecord) -> String {
    let d = &e.data;
    let (from, to) = (
        d["from"].as_str().unwrap_or("a bot"),
        d["to"].as_str().unwrap_or("a bot"),
    );
    let run = d["run"].as_i64().unwrap_or_default();
    match e.kind.as_str() {
        "note.sent" => {
            let mark = if d["tainted"] == true {
                ", marked ! (after untrusted content)"
            } else {
                ""
            };
            let at = d["from_run"]
                .as_i64()
                .map(|n| format!(" in run #{n}"))
                .unwrap_or_default();
            format!("{from} left {to} a note{at}{mark}")
        }
        "note.delivered" => format!("{from}'s note delivered to {to}'s run #{run}"),
        "note.applied" => format!("{from}'s note applied: {to}'s run #{run} completed"),
        _ => format!("{from}'s note goes to {to}'s next run: run #{run} didn't complete"),
    }
}

/// What an event is about, in a few cells: `run #3`, `ask 7`, and a chat by
/// whose it is alone, `shop` or `factory`, so that its name isn't cut for
/// `'s chat`.
pub fn subject(e: &EventRecord) -> String {
    let text = match e.subject.split_once(':') {
        Some(("run", n)) => format!("run #{n}"),
        Some(("channel", LEAD_CHAT)) => "factory".into(),
        Some(("channel", name)) => name.to_string(),
        Some(("approval", id)) => format!("ask {id}"),
        Some(("git_snapshot", id)) => format!("snapshot {id}"),
        Some(("memory", id)) => format!("memory {id}"),
        Some(("note", id)) => format!("note {id}"),
        Some(("file", path)) => path.to_string(),
        _ => e.subject.clone(),
    };
    clean(&text)
}

/// A grant kept for a run (`run.granted` carries it as JSON) in words.
fn granted(grant: &str) -> String {
    let g: Value = serde_json::from_str(grant).unwrap_or_default();
    let s = |key: &str| g[key].as_str().unwrap_or_default();
    let what = match s("kind") {
        "files" => format!("{} files", s("op")),
        "command" => format!("run `{}`", s("rule")),
        _ => return format!("granted {}", plain(&g)),
    };
    match s("mode") {
        "always" => format!("may {what} for the rest of the run"),
        "never" => format!("may not {what} for the rest of the run"),
        mode => format!("{mode}: {what} for the rest of the run"),
    }
}

/// The data of a kind without words of its own, as `key value` pairs
/// rather than JSON.
fn plain(d: &Value) -> String {
    let scalar = |v: &Value| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    match d {
        Value::Null => String::new(),
        Value::Object(map) => map
            .iter()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| format!("{} {}", k.replace('_', " "), scalar(v)))
            .collect::<Vec<_>>()
            .join(" · "),
        other => scalar(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(seq: i64, kind: &str, data: Value) -> EventRecord {
        EventRecord {
            seq,
            factory: "acme".into(),
            ts_ms: 0,
            kind: kind.into(),
            subject: "run:1".into(),
            data,
        }
    }

    #[test]
    fn memory_saves_edits_and_deletes_read_as_words() {
        let said = |kind: &str, data: Value| describe(&event(1, kind, data));
        let by_bot = json!({ "bot": "qa", "run": 12, "tainted": false, "created_by": "bot" });
        assert_eq!(said("memory.saved", by_bot), "qa saved a memory in run #12");
        let marked = json!({ "bot": "qa", "run": 12, "tainted": true, "created_by": "bot" });
        assert_eq!(
            said("memory.saved", marked),
            "qa saved a memory in run #12, marked ! (after untrusted content)"
        );
        let yours = json!({ "bot": "qa", "run": null, "tainted": false, "created_by": "you" });
        assert_eq!(
            said("memory.saved", yours.clone()),
            "you wrote a memory for qa"
        );
        assert_eq!(
            said("memory.updated", yours.clone()),
            "you edited qa's memory"
        );
        assert_eq!(said("memory.deleted", yours), "you deleted qa's memory");
        for (gone, says) in [
            ("replaced", "qa replaced a memory in run #14"),
            ("dropped", "qa dropped a memory in run #14"),
            (
                "made_room",
                "qa's memory with the lowest score made room for a new one",
            ),
            ("faded", "a memory of qa's went: not needed for a while"),
            ("deleted", "you deleted qa's memory"),
            (
                "earlier_bot",
                "a memory of an earlier qa went for the new one",
            ),
        ] {
            let went = json!({ "bot": "qa", "run": 12, "gone": gone, "gone_run": 14 });
            assert_eq!(said("memory.deleted", went), says);
        }
        assert_eq!(
            said("run.tainted", json!({ "bot": "qa" })),
            "qa read untrusted content"
        );
        let mut e = event(1, "memory.saved", json!({}));
        e.subject = "memory:7".into();
        assert_eq!(subject(&e), "memory 7");
    }

    #[test]
    fn a_notes_trail_reads_as_words() {
        let said = |kind: &str, data: Value| describe(&event(1, kind, data));
        let sent = json!({ "from": "domain-expert", "to": "qa", "from_run": 4, "run": null, "tainted": true });
        assert_eq!(
            said("note.sent", sent),
            "domain-expert left qa a note in run #4, marked ! (after untrusted content)"
        );
        let given = json!({ "from": "domain-expert", "to": "qa", "from_run": 4, "run": 9, "tainted": false });
        assert_eq!(
            said("note.delivered", given.clone()),
            "domain-expert's note delivered to qa's run #9"
        );
        assert_eq!(
            said("note.applied", given.clone()),
            "domain-expert's note applied: qa's run #9 completed"
        );
        assert_eq!(
            said("note.returned", given),
            "domain-expert's note goes to qa's next run: run #9 didn't complete"
        );
        let mut e = event(1, "note.sent", json!({}));
        e.subject = "note:3".into();
        assert_eq!(subject(&e), "note 3");
        let tainted = json!({ "bot": "qa", "source": "shell output in the factory's chat" });
        assert_eq!(
            said("run.tainted", tainted),
            "qa read untrusted content: shell output in the factory's chat"
        );
    }

    #[test]
    fn events_read_as_words() {
        let tool = json!({ "summary": "run `cargo test`", "status": "failed" });
        assert_eq!(
            describe(&event(1, "tool.called", tool)),
            "run `cargo test` · failed"
        );
        let decided = json!({ "outcome": "deny", "capability": "command", "target": "rm -rf x" });
        assert_eq!(
            describe(&event(2, "permission.decided", decided)),
            "denied command `rm -rf x`"
        );
        let failed = json!({ "bot": "developer", "channel": "all", "error": "out of tokens" });
        assert_eq!(
            describe(&event(3, "run.failed", failed)),
            "developer in the factory's chat: out of tokens"
        );
        let mut read = event(3, "message.posted", json!({}));
        for (channel, whose) in [
            ("all", "factory"),
            ("shop", "shop"),
            ("@qa", "@qa"),
            ("#61", "#61"),
        ] {
            read.subject = format!("channel:{channel}");
            assert_eq!(subject(&read), whose);
        }
        let posted = json!({ "channel": "all", "author": "you", "text": "hi\nthere" });
        assert_eq!(describe(&event(4, "message.posted", posted)), "you: hi");
        let odd = json!({ "x": "\u{1b}]0;title\u{7}y" });
        let shown = describe(&event(5, "daemon.odd", odd));
        assert!(!shown.contains('\u{1b}'), "never a raw escape: {shown:?}");
        let quoted = json!({ "summary": "\u{1b}]0;title\u{7}ls", "status": "ok" });
        assert_eq!(describe(&event(6, "tool.called", quoted)), "ls · ok");
    }

    #[test]
    fn no_event_shows_as_json() {
        let files =
            json!({ "run_id": "r1", "grant": r#"{"kind":"files","op":"read","mode":"always"}"# });
        assert_eq!(
            describe(&event(1, "run.granted", files)),
            "may read files for the rest of the run"
        );
        let command =
            json!({ "grant": r#"{"kind":"command","rule":"cargo test","mode":"always"}"# });
        assert_eq!(
            describe(&event(2, "run.granted", command)),
            "may run `cargo test` for the rest of the run"
        );
        let asked = json!({ "id": 2, "kind": "permission", "status": "pending", "requested_by": "developer" });
        assert_eq!(
            describe(&event(3, "approval.requested", asked)),
            "developer asks: permission"
        );
        let done = json!({ "kind": "done", "requested_by": "developer", "channel": "#80" });
        assert_eq!(
            describe(&event(3, "approval.requested", done)),
            "#80 is finished: done?"
        );
        let answered =
            json!({ "kind": "permission", "status": "approved", "requested_by": "developer" });
        assert_eq!(
            describe(&event(4, "approval.resolved", answered)),
            "developer's permission ask is approved"
        );
        let odd =
            json!({ "project": "demo", "path": "/code/demo", "nested": { "a": 1 }, "none": null });
        let shown = describe(&event(5, "project.made", odd));
        assert_eq!(shown, r#"nested {"a":1} · path /code/demo · project demo"#);
        assert_eq!(subject(&event(6, "run.queued", json!({}))), "run #1");
    }

    #[test]
    fn live_events_follow_the_search() {
        let mut log = EventLog::default();
        log.take(&event(1, "run.queued", json!({})));
        assert!(log.events.is_empty(), "nothing before the first page");
        log.search = "tool".into();
        log.loaded("tool", vec![event(2, "tool.called", json!({}))]);
        log.loaded("other", vec![]);
        assert_eq!(log.events.len(), 1, "a page for an older search is dropped");
        log.take(&event(3, "run.completed", json!({})));
        log.take(&event(4, "tool.called", json!({ "summary": "ls" })));
        log.take(&event(4, "tool.called", json!({ "summary": "ls" })));
        let seqs: Vec<i64> = log.events.iter().map(|e| e.seq).collect();
        assert_eq!(seqs, [2, 4]);
    }

    #[test]
    fn the_selection_stays_put_as_events_arrive() {
        let mut log = EventLog::default();
        log.loaded("", (1..=3).map(|n| event(n, "x", json!({}))).collect());
        assert_eq!(log.selected(), Some(2), "the newest");
        log.step(-1);
        assert_eq!(log.selected(), Some(1));
        log.take(&event(4, "x", json!({})));
        assert_eq!(log.selected(), Some(1), "still the same event");
        log.step(1);
        log.step(1);
        log.step(1);
        assert_eq!(log.selected(), Some(3));
    }
}
