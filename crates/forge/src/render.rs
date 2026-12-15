//! Chat in a plain terminal: one line per message, bot replies streamed as
//! they're written. Everything from outside is cleaned before printing.

use forge::text::clean;
use forge_proto::{EventRecord, MessageInfo, Notification, RunDelta, notify};
use std::collections::HashMap;
use std::io::{Stdout, Write};

#[derive(Debug)]
pub struct Printer<W: Write = Stdout> {
    out: W,
    /// The run whose reply is being streamed on the current line.
    streaming: Option<String>,
    /// What has been streamed of each run's current reply, as printed.
    streamed: HashMap<String, String>,
    /// The end of a run's reply printed whole from its stored message,
    /// whose streamed pieces may still be on the way: they aren't printed.
    owed: HashMap<String, String>,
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
            owed: HashMap::new(),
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
    /// is printed, and pieces of it that come after aren't. A run posts
    /// many replies, one after another; the pieces after one are the next.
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
        let so_far = self.streamed.remove(run).unwrap_or_default();
        let on_this_line = self.streaming.as_deref() == Some(run.as_str());
        let Some(rest) = text.strip_prefix(so_far.as_str()) else {
            // The stream ran on into the run's next reply: it keeps that.
            if let Some(next) = so_far.strip_prefix(text.as_str()) {
                self.end_stream();
                self.streamed.insert(run.clone(), next.to_string());
            } else {
                self.line(&format!("{} › {text}", m.author));
            }
            return;
        };
        if on_this_line {
            self.streaming = None;
            let _ = writeln!(self.out, "{rest}");
        } else if so_far.is_empty() || !rest.is_empty() {
            self.line(&format!("{} › {text}", m.author));
        }
        if !rest.is_empty() {
            self.owed.insert(run.clone(), rest.to_string());
        }
    }

    pub fn delta(&mut self, d: &RunDelta) {
        if !self.wants(&d.channel) {
            return;
        }
        let text = self.not_yet_printed(&d.run_id, clean(&d.text));
        if text.is_empty() {
            return;
        }
        if self.streaming.as_deref() != Some(d.run_id.as_str()) {
            self.end_stream();
            let _ = write!(self.out, "{} › ", d.bot);
            self.streaming = Some(d.run_id.clone());
        }
        let _ = write!(self.out, "{text}");
        let _ = self.out.flush();
        self.streamed
            .entry(d.run_id.clone())
            .or_default()
            .push_str(&text);
    }

    /// What of a run's streamed piece isn't on screen yet: a piece of a
    /// reply already printed whole isn't, and a piece that ends it and
    /// starts the next one is only the start of the next.
    fn not_yet_printed(&mut self, run: &str, text: String) -> String {
        let Some(owed) = self.owed.remove(run) else {
            return text;
        };
        if let Some(left) = owed.strip_prefix(text.as_str()) {
            if !left.is_empty() {
                self.owed.insert(run.to_string(), left.to_string());
            }
            return String::new();
        }
        match text.strip_prefix(owed.as_str()) {
            Some(next) => next.to_string(),
            None => text,
        }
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

    fn on_screen(p: &Printer<Vec<u8>>) -> &str {
        std::str::from_utf8(&p.out).unwrap()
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

    /// A run posts reply after reply: each streams on a line of its own as
    /// its pieces come, late pieces of the one before included.
    #[test]
    fn every_reply_of_a_run_streams_on_its_own_line() {
        let mut p = Printer::to(Vec::new());
        p.delta(&delta("r1", "a"));
        p.message(&reply("r1", "a"));
        p.delta(&delta("r1", "b"));
        assert!(on_screen(&p).ends_with("developer › b"), "streamed");
        p.message(&reply("r1", "b"));
        p.delta(&delta("r1", "Hi "));
        p.message(&reply("r1", "Hi there"));
        p.delta(&delta("r1", "there"));
        p.delta(&delta("r1", "Next"));
        assert!(on_screen(&p).ends_with("\ndeveloper › Next"), "streamed");
        p.message(&reply("r1", "Next"));
        p.delta(&delta("r1", "Last "));
        p.message(&reply("r1", "Last one"));
        p.delta(&delta("r1", "oneAfter"));
        assert!(on_screen(&p).ends_with("\ndeveloper › After"), "streamed");
        p.message(&reply("r1", "After"));
        p.finish();
        assert_eq!(
            printed(p),
            "developer › a\ndeveloper › b\ndeveloper › Hi there\ndeveloper › Next\n\
             developer › Last one\ndeveloper › After\n"
        );
    }

    /// A stored reply before any of its pieces: printed, and its pieces
    /// aren't printed again.
    #[test]
    fn a_reply_stored_before_any_piece_is_printed_once() {
        let mut p = Printer::to(Vec::new());
        p.message(&reply("r1", "whole"));
        p.delta(&delta("r1", "who"));
        p.delta(&delta("r1", "le"));
        p.finish();
        assert_eq!(printed(p), "developer › whole\n");
    }

    /// The next reply's first piece before the previous one's stored
    /// message: it stays on that line, and nothing is printed twice.
    #[test]
    fn a_stream_that_runs_into_the_next_reply_prints_nothing_twice() {
        let mut p = Printer::to(Vec::new());
        p.delta(&delta("r1", "one"));
        p.delta(&delta("r1", "two"));
        p.message(&reply("r1", "one"));
        p.delta(&delta("r1", "!"));
        p.message(&reply("r1", "two!"));
        p.finish();
        assert_eq!(printed(p), "developer › onetwo\ndeveloper › !\n");
    }

    #[test]
    fn the_last_line_ends_even_if_the_reply_never_came() {
        let mut p = Printer::to(Vec::new());
        p.delta(&delta("r1", "cut"));
        p.finish();
        assert_eq!(printed(p), "developer › cut\n");
    }
}
