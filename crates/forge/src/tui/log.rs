//! The log tab of the Runs screen (spec §10.4): one searchable timeline of
//! every event, read with `event.query` and kept current from the
//! subscription.

use forge::text::clean;
use forge_proto::EventRecord;
use serde_json::Value;

/// The most events the tab holds; older ones fall off the top.
const KEEP: usize = 2000;

/// What the log tab shows.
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

    pub fn up(&mut self) {
        self.from_newest = (self.from_newest + 1).min(self.events.len().saturating_sub(1));
    }

    pub fn down(&mut self) {
        self.from_newest = self.from_newest.saturating_sub(1);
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
            format!("#{} {}: {first}", s("channel"), s("author"))
        }
        "tool.called" => format!("{} → {}", s("summary"), s("status")),
        "permission.decided" => format!("{} {} `{}`", s("outcome"), s("capability"), s("target")),
        "run.granted" => format!("granted {}", s("grant")),
        "file.written" | "file.deleted" => s("path").to_string(),
        "git.snapshot" => format!("{} before `{}`", s("git_ref"), s("command")),
        kind if kind.starts_with("run.") => {
            let error = d["error"]
                .as_str()
                .map(|e| format!(": {e}"))
                .unwrap_or_default();
            format!("{} in {}{error}", s("bot"), place(s("channel")))
        }
        kind if kind.starts_with("approval.") => format!("{} by {}", s("kind"), s("requested_by")),
        _ => compact(d),
    };
    clean(&text).replace('\n', " ")
}

fn place(channel: &str) -> String {
    if channel.starts_with('@') {
        channel.to_string()
    } else {
        format!("#{channel}")
    }
}

/// The data itself, for kinds without words of their own.
fn compact(d: &Value) -> String {
    match d {
        Value::Object(map) if map.is_empty() => String::new(),
        Value::Null => String::new(),
        other => other.to_string(),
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
    fn events_read_as_words() {
        let tool = json!({ "summary": "run `cargo test`", "status": "failed" });
        assert_eq!(
            describe(&event(1, "tool.called", tool)),
            "run `cargo test` → failed"
        );
        let decided = json!({ "outcome": "deny", "capability": "command", "target": "rm -rf x" });
        assert_eq!(
            describe(&event(2, "permission.decided", decided)),
            "deny command `rm -rf x`"
        );
        let failed = json!({ "bot": "developer", "channel": "all", "error": "out of tokens" });
        assert_eq!(
            describe(&event(3, "run.failed", failed)),
            "developer in #all: out of tokens"
        );
        let posted = json!({ "channel": "all", "author": "you", "text": "hi\nthere" });
        assert_eq!(
            describe(&event(4, "message.posted", posted)),
            "#all you: hi"
        );
        let odd = json!({ "x": "\u{1b}]0;title\u{7}y" });
        let shown = describe(&event(5, "daemon.odd", odd));
        assert!(!shown.contains('\u{1b}'), "never a raw escape: {shown:?}");
        let quoted = json!({ "summary": "\u{1b}]0;title\u{7}ls", "status": "ok" });
        assert_eq!(describe(&event(6, "tool.called", quoted)), "ls → ok");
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
        log.up();
        assert_eq!(log.selected(), Some(1));
        log.take(&event(4, "x", json!({})));
        assert_eq!(log.selected(), Some(1), "still the same event");
        log.down();
        log.down();
        log.down();
        assert_eq!(log.selected(), Some(3));
    }
}
