//! Chat in a plain terminal: one line per message, bot replies streamed as
//! they're written. Everything from outside is cleaned before printing.

use forge::text::clean;
use forge_proto::{EventRecord, MessageInfo, Notification, RunDelta, notify};
use std::collections::{HashMap, HashSet};
use std::io::{Stdout, Write};

#[derive(Debug)]
pub struct Printer<W: Write = Stdout> {
    out: W,
    /// The run whose reply is being streamed on the current line.
    streaming: Option<String>,
    /// What has been streamed of each run's reply, as printed.
    streamed: HashMap<String, String>,
    /// Runs whose stored reply is on screen: their late deltas aren't.
    shown: HashSet<String>,
    /// Messages you posted from this terminal; not echoed again.
    own: Vec<String>,
    /// Only print messages and deltas of this channel, if set.
    channel: Option<String>,
}

/// What a notification turned out to be.
#[derive(Debug)]
pub enum Seen {
    Event(EventRecord),
    Delta,
    Other,
}

impl Default for Printer {
    fn default() -> Self {
        Self::to(std::io::stdout())
    }
}

impl Printer {
    pub fn for_channel(channel: &str) -> Self {
        Self {
            channel: Some(channel.to_string()),
            ..Self::default()
        }
    }
}

impl<W: Write> Printer<W> {
    fn to(out: W) -> Self {
        Self {
            out,
            streaming: None,
            streamed: HashMap::new(),
            shown: HashSet::new(),
            own: Vec::new(),
            channel: None,
        }
    }

    /// Don't echo the next `you` message with this text.
    pub fn posted(&mut self, text: &str) {
        self.own.push(text.to_string());
    }

    pub fn notification(&mut self, n: Notification) -> Seen {
        match n.method.as_str() {
            notify::RUN_DELTA => match serde_json::from_value::<RunDelta>(n.params) {
                Ok(d) => {
                    self.delta(&d);
                    Seen::Delta
                }
                Err(_) => Seen::Other,
            },
            notify::EVENT => match serde_json::from_value::<EventRecord>(n.params) {
                Ok(e) => {
                    if e.kind == "message.posted"
                        && let Ok(m) = serde_json::from_value::<MessageInfo>(e.data.clone())
                    {
                        self.message(&m);
                    }
                    Seen::Event(e)
                }
                Err(_) => Seen::Other,
            },
            _ => Seen::Other,
        }
    }

    /// A stored message. A bot's reply is the whole of it, however much of
    /// it was streamed and in whatever order the pieces came: what's missing
    /// is printed, and pieces that come after it aren't.
    pub fn message(&mut self, m: &MessageInfo) {
        if !self.wants(&m.channel) {
            return;
        }
        if m.author_kind == "you"
            && let Some(i) = self.own.iter().position(|t| *t == m.text)
        {
            self.own.remove(i);
            return;
        }
        let text = clean(&m.text);
        let Some(run) = m.run_id.as_ref().filter(|_| m.author_kind == "bot") else {
            self.line(&format!("{} › {text}", m.author));
            return;
        };
        self.shown.insert(run.clone());
        let so_far = self.streamed.remove(run).unwrap_or_default();
        let on_this_line = self.streaming.as_deref() == Some(run.as_str());
        match text.strip_prefix(so_far.as_str()) {
            Some(rest) if on_this_line => {
                self.streaming = None;
                let _ = writeln!(self.out, "{rest}");
            }
            Some("") if !so_far.is_empty() => {}
            _ => self.line(&format!("{} › {text}", m.author)),
        }
    }

    pub fn delta(&mut self, d: &RunDelta) {
        if !self.wants(&d.channel) || self.shown.contains(&d.run_id) {
            return;
        }
        if self.streaming.as_deref() != Some(d.run_id.as_str()) {
            self.end_stream();
            let _ = write!(self.out, "{} › ", d.bot);
            self.streaming = Some(d.run_id.clone());
        }
        let text = clean(&d.text);
        let _ = write!(self.out, "{text}");
        let _ = self.out.flush();
        self.streamed
            .entry(d.run_id.clone())
            .or_default()
            .push_str(&text);
    }

    /// Print a line from the client itself.
    pub fn note(&mut self, text: &str) {
        self.line(text);
    }

    /// End the last line, if a reply was being streamed on it.
    pub fn finish(&mut self) {
        self.end_stream();
        let _ = self.out.flush();
    }

    fn line(&mut self, text: &str) {
        self.end_stream();
        let _ = writeln!(self.out, "{text}");
    }

    fn end_stream(&mut self) {
        if self.streaming.take().is_some() {
            let _ = writeln!(self.out);
        }
    }

    fn wants(&self, channel: &str) -> bool {
        self.channel.as_deref().is_none_or(|c| c == channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delta(run: &str, text: &str) -> RunDelta {
        serde_json::from_value(serde_json::json!({
            "factory": "acme", "run_id": run, "run": 1, "bot": "developer",
            "channel": "all", "text": text,
        }))
        .unwrap()
    }

    fn reply(run: &str, text: &str) -> MessageInfo {
        serde_json::from_value(serde_json::json!({
            "id": "m1", "seq": 1, "channel": "all", "author": "developer",
            "author_kind": "bot", "text": text, "run_id": run, "ts_ms": 0,
        }))
        .unwrap()
    }

    fn printed(p: Printer<Vec<u8>>) -> String {
        String::from_utf8(p.out).unwrap()
    }

    #[test]
    fn a_streamed_reply_is_one_line_under_one_name() {
        let mut p = Printer::to(Vec::new());
        p.delta(&delta("r1", "Hi, I'm "));
        p.delta(&delta("r1", "Developer."));
        p.message(&reply("r1", "Hi, I'm Developer."));
        p.finish();
        assert_eq!(printed(p), "developer › Hi, I'm Developer.\n");
    }

    /// The stored reply can come before its last pieces: it's printed
    /// whole, once, and the pieces after it aren't.
    #[test]
    fn a_reply_stored_before_its_last_pieces_is_printed_whole_once() {
        let mut p = Printer::to(Vec::new());
        p.delta(&delta("r1", "Hi, I'm "));
        p.message(&reply("r1", "Hi, I'm Developer (fake)."));
        p.delta(&delta("r1", "Developer (fake)."));
        p.finish();
        assert_eq!(printed(p), "developer › Hi, I'm Developer (fake).\n");
    }

    /// Another run's reply cut in: the first one's stored text is printed
    /// on a line of its own, whole.
    #[test]
    fn a_reply_cut_off_by_another_is_printed_whole_on_its_own_line() {
        let mut p = Printer::to(Vec::new());
        p.delta(&delta("r1", "one "));
        p.delta(&delta("r2", "two"));
        p.message(&reply("r1", "one done"));
        p.message(&reply("r2", "two"));
        p.finish();
        assert_eq!(
            printed(p),
            "developer › one \ndeveloper › two\ndeveloper › one done\n"
        );
    }

    #[test]
    fn the_last_line_ends_even_if_the_reply_never_came() {
        let mut p = Printer::to(Vec::new());
        p.delta(&delta("r1", "cut"));
        p.finish();
        assert_eq!(printed(p), "developer › cut\n");
    }
}
