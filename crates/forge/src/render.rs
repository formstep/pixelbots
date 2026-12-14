//! Chat in a plain terminal: one line per message, bot replies streamed as
//! they're written. Everything from outside is cleaned before printing.

use forge::text::clean;
use forge_proto::{EventRecord, MessageInfo, Notification, RunDelta, notify};
use std::collections::HashSet;
use std::io::Write;

#[derive(Debug, Default)]
pub struct Printer {
    /// The run whose reply is being streamed on the current line.
    streaming: Option<String>,
    /// Runs whose reply was (at least partly) streamed already.
    streamed: HashSet<String>,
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

impl Printer {
    pub fn for_channel(channel: &str) -> Self {
        Self {
            channel: Some(channel.to_string()),
            ..Self::default()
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
        if let Some(run) = &m.run_id
            && m.author_kind == "bot"
            && self.streamed.remove(run)
        {
            // Already on screen, streamed; finish its line.
            if self.streaming.as_deref() == Some(run.as_str()) {
                self.streaming = None;
                println!();
            }
            return;
        }
        self.end_stream();
        println!("{} › {}", m.author, clean(&m.text));
    }

    pub fn delta(&mut self, d: &RunDelta) {
        if !self.wants(&d.channel) {
            return;
        }
        if self.streaming.as_deref() != Some(d.run_id.as_str()) {
            self.end_stream();
            print!("{} › ", d.bot);
            self.streaming = Some(d.run_id.clone());
            self.streamed.insert(d.run_id.clone());
        }
        print!("{}", clean(&d.text));
        let _ = std::io::stdout().flush();
    }

    /// Print a line from the client itself.
    pub fn note(&mut self, text: &str) {
        self.end_stream();
        println!("{text}");
    }

    fn end_stream(&mut self) {
        if self.streaming.take().is_some() {
            println!();
        }
    }

    fn wants(&self, channel: &str) -> bool {
        self.channel.as_deref().is_none_or(|c| c == channel)
    }
}
