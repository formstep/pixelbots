//! Chat in a plain terminal: one line per message, bot replies streamed as
//! they're written. Everything from outside is cleaned before printing.
//!
//! A reply streams on the current line under its bot's name, and its stored
//! message ends the line with what the stored text has beyond what streamed
//! ([`crate::replies`] says which reply a piece or a message is). A reply
//! cut off by another line goes on, with its next pieces or the rest its
//! stored text adds, on a new line under the bot's name after `…`: nothing
//! of a reply is printed twice. A reply nothing of which streamed is
//! printed whole when it's stored. If what streamed doesn't lead into the
//! stored text (pieces were lost, or this client joined mid-reply), the
//! stored reply is printed whole on a line of its own: some of it twice
//! rather than any of it missing.

use crate::replies::{Replies, Reply};
use forge::text::clean;
use forge_proto::{EventRecord, MessageInfo, Notification, RunChanged, RunDelta, notify};
use serde::Deserialize;
use std::io::{self, Stdout, Write};

/// Put before the rest of a reply that another line cut off.
const CONTINUED: &str = "…";

#[derive(Debug)]
pub struct Printer<W: Write = Stdout> {
    out: W,
    replies: Replies,
    /// The reply streaming on the current line, while one is.
    line: Option<Reply>,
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
        Self::to(io::stdout())
    }
}

impl Printer {
    pub fn for_channel(channel: &str) -> Self {
        Self::default().only(channel)
    }
}

impl<W: Write> Printer<W> {
    pub fn to(out: W) -> Self {
        Self {
            out,
            replies: Replies::default(),
            line: None,
            own: Vec::new(),
            channel: None,
        }
    }

    /// Print only what's said in `channel`.
    pub fn only(mut self, channel: &str) -> Self {
        self.channel = Some(channel.to_string());
        self
    }

    /// Don't echo the next `you` message with this text.
    pub fn posted(&mut self, text: &str) {
        self.own.push(text.to_string());
    }

    pub fn notification(&mut self, n: Notification) -> io::Result<Seen> {
        match n.method.as_str() {
            notify::RUN_DELTA => match serde_json::from_value::<RunDelta>(n.params) {
                Ok(d) => self.delta(d).map(|()| Seen::Delta),
                Err(_) => Ok(Seen::Other),
            },
            notify::EVENT => match serde_json::from_value::<EventRecord>(n.params) {
                Ok(e) => self.event(&e).map(|()| Seen::Event(e)),
                Err(_) => Ok(Seen::Other),
            },
            _ => Ok(Seen::Other),
        }
    }

    /// A stored message is printed; a run that stops writing ends its
    /// streams.
    fn event(&mut self, e: &EventRecord) -> io::Result<()> {
        if e.kind == "message.posted"
            && let Ok(m) = MessageInfo::deserialize(&e.data)
        {
            return self.message(&m);
        }
        if e.kind.starts_with("run.")
            && let Ok(run) = RunChanged::deserialize(&e.data)
        {
            self.replies.run_changed(&run);
        }
        Ok(())
    }

    /// A stored message. A bot's reply ends its stream: the rest of it
    /// that didn't stream is printed, and only that.
    pub fn message(&mut self, m: &MessageInfo) -> io::Result<()> {
        if !self.wants(&m.channel) {
            return Ok(());
        }
        if m.author_kind == "you"
            && let Some(i) = self.own.iter().position(|t| *t == m.text)
        {
            self.own.remove(i);
            return Ok(());
        }
        let (author, text) = (clean(&m.author), clean(&m.text));
        let Some(run) = m.run_id.as_deref().filter(|_| m.author_kind == "bot") else {
            return self.line(&format!("{author} › {text}"));
        };
        let text = text.trim();
        let Some(shown) = self.replies.stored(run, m.reply) else {
            return self.line(&format!("{author} › {text}"));
        };
        let Some(rest) = text.strip_prefix(shown.text()) else {
            return self.line(&format!("{author} › {text}"));
        };
        if self.line.as_ref() == Some(&shown.reply) {
            self.line = None;
            writeln!(self.out, "{rest}")
        } else if rest.is_empty() {
            Ok(())
        } else {
            self.line(&format!("{author} › {CONTINUED}{rest}"))
        }
    }

    pub fn delta(&mut self, d: RunDelta) -> io::Result<()> {
        if !self.wants(&d.channel) {
            return Ok(());
        }
        let Some(piece) = self.replies.piece(d) else {
            return Ok(());
        };
        // A piece that starts what shows of its reply starts a line, also
        // when the reply on the line had its number: a run driven again
        // may give the number of a reply it didn't store to its next one.
        if !piece.continues || self.line.as_ref() != Some(&piece.reply) {
            self.end_line()?;
            let mark = if piece.continues { CONTINUED } else { "" };
            write!(self.out, "{} › {mark}", clean(&piece.bot))?;
            self.line = Some(piece.reply);
        }
        write!(self.out, "{}", piece.added)?;
        self.out.flush()
    }

    /// Print a line from the client itself. It may name what forged sent,
    /// an event's kind for one, so it's cleaned as a message is.
    pub fn note(&mut self, text: &str) -> io::Result<()> {
        self.line(&clean(text))
    }

    /// End the last line, if a reply was being streamed on it.
    pub fn finish(&mut self) -> io::Result<()> {
        self.end_line()?;
        self.out.flush()
    }

    fn line(&mut self, text: &str) -> io::Result<()> {
        self.end_line()?;
        writeln!(self.out, "{text}")
    }

    fn end_line(&mut self) -> io::Result<()> {
        if self.line.take().is_some() {
            writeln!(self.out)?;
        }
        Ok(())
    }

    fn wants(&self, channel: &str) -> bool {
        self.channel.as_deref().is_none_or(|c| c == channel)
    }
}

#[cfg(test)]
mod tests;
