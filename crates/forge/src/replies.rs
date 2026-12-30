//! Bots' replies as a client shows them: streamed as `run.delta` pieces,
//! then stored as a `message.posted` message.
//!
//! forged numbers a run's replies (0 for the first, one more for each next)
//! and puts the number on every piece and on the stored message, so a
//! reply here is its run and its number, never a guess from its text. A
//! reply's pieces and its message come in either order: the message ends
//! the reply's stream, and pieces that come after it are dropped. Messages
//! come in the order they were stored, so a run's stored reply also ends
//! the streams of its earlier replies (one that was only whitespace is
//! never stored). What shows of a reply is its pieces joined, cleaned and
//! trimmed, as forged trims what it stores: an escape sequence split across
//! pieces goes whole, and whitespace shows once text follows it. A run
//! that stops running (it ends or waits) ends its streams, and its pieces
//! that come after show nothing until it runs again: forged may send a
//! piece after the event that stopped its run, and a run driven again
//! gives a reply it didn't store the same number again.
//!
//! How a reply is drawn or printed is each client's own.

use forge::text::clean;
use forge_proto::{RunChanged, RunDelta, RunStatus};
use std::collections::HashMap;

/// One reply: its run and its number in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub run_id: String,
    pub number: u32,
}

/// A reply being written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub reply: Reply,
    /// The run's number, as in `run #3`.
    pub run: u64,
    pub bot: String,
    pub channel: String,
    /// Its pieces as they came, joined.
    raw: String,
    /// What shows of it: `raw`, cleaned and trimmed.
    text: String,
}

impl Stream {
    /// What shows of it so far.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// What a piece adds to what shows of its reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub reply: Reply,
    pub bot: String,
    /// The text it adds after what showed.
    pub added: String,
    /// Whether some of the reply showed before it.
    pub continues: bool,
}

/// The replies being written, and what's known of each run.
#[derive(Debug, Default)]
pub struct Replies {
    /// In the order their first piece came.
    writing: Vec<Stream>,
    /// By run id.
    runs: HashMap<String, Run>,
}

/// What decides whether a run's piece is late.
#[derive(Debug, Default)]
struct Run {
    /// Its last stored reply: its pieces, and earlier replies', are late.
    stored: Option<u32>,
    /// It ended or waits: its pieces are late until it runs again.
    stopped: bool,
}

impl Run {
    fn late(&self, reply: u32) -> bool {
        self.stopped || self.stored.is_some_and(|n| reply <= n)
    }
}

impl Replies {
    /// A piece of a reply came: what it shows, if anything. A piece of a
    /// stored reply, or of a run that stopped, shows nothing, nor does one
    /// that adds only whitespace so far.
    pub fn piece(&mut self, d: RunDelta) -> Option<Piece> {
        if self.runs.get(&d.run_id).is_some_and(|r| r.late(d.reply)) {
            return None;
        }
        let reply = Reply {
            run_id: d.run_id,
            number: d.reply,
        };
        let at = self
            .writing
            .iter()
            .position(|s| s.reply == reply)
            .unwrap_or_else(|| {
                self.writing.push(Stream {
                    reply,
                    run: d.run,
                    bot: d.bot,
                    channel: d.channel,
                    raw: String::new(),
                    text: String::new(),
                });
                self.writing.len() - 1
            });
        let stream = &mut self.writing[at];
        stream.raw.push_str(&d.text);
        let text = clean(&stream.raw).trim().to_string();
        // Cleaning and trimming only add to the end as the text grows, so
        // what showed leads into what shows now. If it ever didn't, the
        // reply shows again whole rather than with its middle missing.
        let (added, continues) = match text.strip_prefix(stream.text.as_str()) {
            Some(rest) => (rest.to_string(), !stream.text.is_empty()),
            None => (text.clone(), false),
        };
        stream.text = text;
        if added.is_empty() {
            return None;
        }
        Some(Piece {
            reply: stream.reply.clone(),
            bot: stream.bot.clone(),
            added,
            continues,
        })
    }

    /// Run `run_id`'s reply `number` is stored: its stream ends, with the
    /// streams of the run's earlier replies. Returns what showed of it, if
    /// anything did. A reply without a number (from an older forged, which
    /// streams every piece as reply 0) ends all the run's streams.
    pub fn stored(&mut self, run_id: &str, number: Option<u32>) -> Option<Stream> {
        let this =
            |s: &Stream| s.reply.run_id == run_id && number.is_none_or(|n| s.reply.number == n);
        let shown = self
            .writing
            .iter()
            .position(this)
            .map(|at| self.writing.remove(at))
            .filter(|s| !s.text.is_empty());
        self.writing
            .retain(|s| s.reply.run_id != run_id || number.is_some_and(|n| s.reply.number > n));
        if let Some(n) = number {
            let run = self.runs.entry(run_id.to_string()).or_default();
            run.stored = Some(run.stored.map_or(n, |last| last.max(n)));
        }
        shown
    }

    /// A run's state changed: one that ended or waits isn't writing
    /// anymore, its streams end, and its pieces that come after show
    /// nothing until it runs again. They must not outlive it: driven
    /// again, the run numbers on from its last stored reply, so a reply it
    /// didn't store (cut off, or only whitespace) gives its number to the
    /// next. forged writes that the run runs again before it streams. Its
    /// stored replies stay known, so their late pieces still show nothing.
    pub fn run_changed(&mut self, run: &RunChanged) {
        let stopped = !matches!(run.status, RunStatus::Queued | RunStatus::Running);
        if stopped {
            self.writing.retain(|s| s.reply.run_id != run.id);
        }
        self.runs.entry(run.id.clone()).or_default().stopped = stopped;
    }

    /// forged was reached again: what was being written was cut off, and
    /// what came while away is unknown, so a run that stopped may run
    /// again. Stored replies stay known.
    pub fn reconnected(&mut self) {
        self.writing.clear();
        for run in self.runs.values_mut() {
            run.stopped = false;
        }
    }

    /// The replies being written that show something, in the order they
    /// started.
    pub fn writing(&self) -> impl Iterator<Item = &Stream> {
        self.writing.iter().filter(|s| !s.text.is_empty())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use forge_proto::MessageInfo;

    /// Something that reaches a client, in the order it comes.
    #[derive(Debug, Clone, Copy)]
    pub enum Got<'a> {
        /// A piece of `run`'s reply `number`.
        Piece(&'a str, u32, &'a str),
        /// `run`'s reply `number`, stored.
        Stored(&'a str, u32, &'a str),
        /// A line from the client itself, as `forge watch` prints for an
        /// event that isn't a message.
        Note(&'a str),
    }

    use Got::{Note, Piece, Stored};

    /// Review 10's arrival orders, by its names for them: pieces and stored
    /// replies of the runs `r1` and `r2` as a client may get them. A piece
    /// a slow client never got (forged skips them) is left out.
    const REVIEW_10: &[(&str, &[Got<'static>])] = &[
        // The next reply's pieces before the previous reply's message.
        (
            "A",
            &[
                Piece("r1", 0, "one"),
                Piece("r1", 1, "two"),
                Stored("r1", 0, "one"),
                Stored("r1", 1, "two!"),
                Piece("r1", 1, "!"),
            ],
        ),
        // Two replies stored before any of their pieces.
        (
            "B",
            &[
                Stored("r1", 0, "one"),
                Stored("r1", 1, "two"),
                Piece("r1", 0, "one"),
                Piece("r1", 1, "two"),
            ],
        ),
        // The next reply stored while the one before still streams.
        (
            "B2",
            &[
                Piece("r1", 0, "Hi "),
                Stored("r1", 0, "Hi there"),
                Stored("r1", 1, "Next"),
                Piece("r1", 0, "there"),
                Piece("r1", 1, "Next"),
            ],
        ),
        // forged stores replies trimmed.
        (
            "C",
            &[
                Piece("r1", 0, "Hello\n"),
                Stored("r1", 0, "Hello"),
                Piece("r1", 1, "Next"),
                Stored("r1", 1, "Next"),
            ],
        ),
        (
            "C2",
            &[Piece("r1", 0, "\n\nHello"), Stored("r1", 0, "Hello")],
        ),
        (
            "C3",
            &[
                Piece("r1", 0, "Hello"),
                Stored("r1", 0, "Hello"),
                Piece("r1", 1, "\n\n"),
                Piece("r1", 1, "Next"),
                Stored("r1", 1, "Next"),
            ],
        ),
        // An escape sequence split across pieces.
        (
            "D",
            &[
                Piece("r1", 0, "a\u{1b}[3"),
                Piece("r1", 0, "1mb"),
                Stored("r1", 0, "a\u{1b}[31mb"),
            ],
        ),
        (
            "D2",
            &[
                Stored("r1", 0, "a\u{1b}[31mb"),
                Piece("r1", 0, "a\u{1b}[3"),
                Piece("r1", 0, "1mb"),
                Piece("r1", 1, "next"),
                Stored("r1", 1, "next"),
            ],
        ),
        // "the" was lost, after its reply was stored.
        (
            "E",
            &[
                Piece("r1", 0, "Hi "),
                Stored("r1", 0, "Hi there"),
                Piece("r1", 0, "re"),
                Piece("r1", 1, "Next"),
                Stored("r1", 1, "Next"),
            ],
        ),
        // Another run's line between a reply's pieces and its message.
        (
            "F",
            &[
                Piece("r1", 0, "one"),
                Piece("r1", 1, "two"),
                Piece("r2", 0, "x"),
                Stored("r1", 0, "one"),
                Piece("r2", 0, "y"),
                Stored("r2", 0, "xy"),
                Stored("r1", 1, "two"),
            ],
        ),
        // Empty pieces.
        (
            "G",
            &[
                Piece("r1", 0, ""),
                Stored("r1", 0, "a"),
                Piece("r1", 0, ""),
                Piece("r1", 0, "a"),
                Piece("r1", 0, ""),
            ],
        ),
        // Every piece of the first reply was lost.
        (
            "H",
            &[
                Stored("r1", 0, "there"),
                Piece("r1", 1, "the"),
                Piece("r1", 1, "re we go"),
                Stored("r1", 1, "there we go"),
            ],
        ),
        // Two runs' replies stored before their pieces.
        (
            "I",
            &[
                Stored("r1", 0, "aa"),
                Stored("r2", 0, "bb"),
                Piece("r1", 0, "a"),
                Piece("r1", 0, "a"),
                Piece("r2", 0, "b"),
                Piece("r2", 0, "b"),
            ],
        ),
        // A reply cut off by another run's line, its rest stored.
        (
            "J",
            &[
                Piece("r1", 0, "one "),
                Piece("r2", 0, "two"),
                Stored("r1", 0, "one done"),
                Stored("r2", 0, "two"),
            ],
        ),
        // Subscribed in the middle of a reply.
        (
            "K",
            &[Piece("r1", 0, "of it"), Stored("r1", 0, "Start of it")],
        ),
        // A reply cut off by another run's line, its rest streamed.
        (
            "L",
            &[
                Piece("r1", 0, "one "),
                Piece("r2", 0, "two"),
                Piece("r1", 0, "done"),
                Stored("r1", 0, "one done"),
                Stored("r2", 0, "two"),
            ],
        ),
        // Three replies streamed before their messages.
        (
            "N",
            &[
                Piece("r1", 0, "ab"),
                Piece("r1", 1, "cd"),
                Piece("r1", 2, "ef"),
                Stored("r1", 0, "ab"),
                Stored("r1", 1, "cd"),
                Stored("r1", 2, "ef"),
            ],
        ),
        // The next reply stored before its last piece.
        (
            "O",
            &[
                Piece("r1", 0, "Hi "),
                Stored("r1", 0, "Hi there"),
                Piece("r1", 0, "there"),
                Piece("r1", 1, "Ne"),
                Stored("r1", 1, "Next"),
                Piece("r1", 1, "xt"),
            ],
        ),
        // `forge watch` prints another event in between.
        (
            "W",
            &[
                Piece("r1", 0, "Hi "),
                Note("[5] run.x run:1"),
                Stored("r1", 0, "Hi there"),
                Piece("r1", 0, "there"),
            ],
        ),
    ];

    /// Review 10's sequence `name`.
    pub fn review_10(name: &str) -> &'static [Got<'static>] {
        REVIEW_10
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, got)| *got)
            .expect("a sequence of review 10")
    }

    /// Every sequence of review 10, with its name.
    pub fn every_review_10() -> impl Iterator<Item = (&'static str, &'static [Got<'static>])> {
        REVIEW_10.iter().copied()
    }

    /// A piece of `run`'s reply `number` by `developer` in the lead's chat.
    pub fn piece(run: &str, number: u32, text: &str) -> RunDelta {
        RunDelta {
            factory: "acme".into(),
            run: 1,
            run_id: run.into(),
            reply: number,
            bot: "developer".into(),
            channel: "all".into(),
            text: text.into(),
        }
    }

    /// `run`'s reply as forged stores it; `number` is `None` from a forged
    /// that didn't number replies.
    pub fn reply(run: &str, number: Option<u32>, text: &str) -> MessageInfo {
        MessageInfo {
            seq: 1,
            id: format!("{run}/{number:?}"),
            channel: "all".into(),
            author: "developer".into(),
            author_kind: "bot".into(),
            text: text.into(),
            ts_ms: 0,
            run_id: Some(run.into()),
            reply: number,
            visibility: forge_proto::Visibility::All,
            approval: None,
            ended: None,
            news: None,
            limit_resets_at_ms: None,
        }
    }

    fn added(replies: &mut Replies, run: &str, number: u32, text: &str) -> Option<String> {
        replies.piece(piece(run, number, text)).map(|p| p.added)
    }

    #[test]
    fn a_reply_shows_its_pieces_joined_cleaned_and_trimmed() {
        let mut r = Replies::default();
        assert_eq!(added(&mut r, "r1", 0, "\n\n"), None, "whitespace waits");
        assert_eq!(added(&mut r, "r1", 0, "Hi\u{1b}[3"), Some("Hi".into()));
        assert_eq!(
            added(&mut r, "r1", 0, "1m there \n"),
            Some(" there".into()),
            "the split escape goes whole; the trailing whitespace waits"
        );
        assert_eq!(added(&mut r, "r1", 0, "you"), Some(" \nyou".into()));
        let texts: Vec<_> = r.writing().map(Stream::text).collect();
        assert_eq!(texts, ["Hi there \nyou"]);
    }

    #[test]
    fn a_piece_says_whether_its_reply_showed_before() {
        let mut r = Replies::default();
        let first = r.piece(piece("r1", 0, "Hi")).unwrap();
        assert!(!first.continues);
        assert_eq!(first.reply.number, 0);
        assert!(r.piece(piece("r1", 0, " there")).unwrap().continues);
        let next = r.piece(piece("r1", 1, "Next")).unwrap();
        assert_eq!((next.reply.number, next.continues), (1, false));
    }

    #[test]
    fn a_stored_reply_ends_its_stream_and_its_late_pieces_show_nothing() {
        let mut r = Replies::default();
        r.piece(piece("r1", 0, "Hi "));
        let shown = r.stored("r1", Some(0)).unwrap();
        assert_eq!(shown.text(), "Hi");
        assert_eq!(r.writing().count(), 0);
        assert_eq!(added(&mut r, "r1", 0, "there"), None);
        assert_eq!(added(&mut r, "r1", 1, "Next"), Some("Next".into()));
        assert_eq!(added(&mut r, "r2", 0, "Other"), Some("Other".into()));
    }

    #[test]
    fn a_reply_stored_before_its_pieces_shows_none_of_them() {
        let mut r = Replies::default();
        assert_eq!(r.stored("r1", Some(0)), None, "nothing showed of it");
        assert_eq!(r.stored("r1", Some(1)), None);
        assert_eq!(added(&mut r, "r1", 0, "one"), None);
        assert_eq!(added(&mut r, "r1", 1, "two"), None);
        assert_eq!(added(&mut r, "r1", 2, "three"), Some("three".into()));
    }

    #[test]
    fn a_stored_reply_ends_its_runs_earlier_streams_and_no_later_one() {
        let mut r = Replies::default();
        r.piece(piece("r1", 0, "\n"));
        r.piece(piece("r1", 1, "one"));
        r.piece(piece("r1", 2, "two"));
        r.piece(piece("r2", 0, "other"));
        assert_eq!(r.stored("r1", Some(1)).unwrap().text(), "one");
        let texts: Vec<_> = r.writing().map(Stream::text).collect();
        assert_eq!(texts, ["two", "other"]);
        assert_eq!(
            r.writing.len(),
            2,
            "the whitespace reply, never stored, ended"
        );
    }

    #[test]
    fn a_reply_without_a_number_ends_every_stream_of_its_run() {
        let mut r = Replies::default();
        r.piece(piece("r1", 0, "Hel"));
        r.piece(piece("r2", 0, "Other"));
        assert_eq!(r.stored("r1", None).unwrap().text(), "Hel");
        let texts: Vec<_> = r.writing().map(Stream::text).collect();
        assert_eq!(texts, ["Other"]);
        assert_eq!(
            added(&mut r, "r1", 0, "Next"),
            Some("Next".into()),
            "an older forged streams every reply as 0"
        );
    }

    #[test]
    fn a_run_that_stops_writing_ends_its_streams_but_not_what_it_stored() {
        let changed = |status| RunChanged {
            run: 1,
            id: "r1".into(),
            bot: "developer".into(),
            channel: "all".into(),
            status,
            wait_reason: None,
            authorization: "you_confirmed".into(),
            error: None,
            card: None,
            unknown_steps: Vec::new(),
        };
        let mut r = Replies::default();
        r.piece(piece("r1", 0, "Hi"));
        r.stored("r1", Some(0));
        r.piece(piece("r1", 1, "Next"));
        r.run_changed(&changed(RunStatus::Running));
        assert_eq!(r.writing().count(), 1, "still writing");
        r.run_changed(&changed(RunStatus::Waiting));
        assert_eq!(r.writing().count(), 0);
        assert_eq!(added(&mut r, "r1", 0, " there"), None, "still stored");
        // A piece that comes after the run stopped (review 11's T1, T2).
        assert_eq!(added(&mut r, "r1", 1, "lo"), None, "it stopped");
        for stopped in [RunStatus::Cancelled, RunStatus::Failed] {
            r.run_changed(&changed(stopped));
            assert_eq!(added(&mut r, "r1", 1, "lo"), None, "{stopped:?}");
            assert_eq!(r.writing().count(), 0);
        }
        r.run_changed(&changed(RunStatus::Queued));
        assert_eq!(added(&mut r, "r1", 1, "Next").as_deref(), Some("Next"));
        r.run_changed(&changed(RunStatus::Waiting));
        r.reconnected();
        assert_eq!(r.writing().count(), 0);
        assert_eq!(added(&mut r, "r1", 0, "Hi"), None, "still stored");
        // It may have run again while forged was out of reach.
        assert_eq!(added(&mut r, "r1", 1, "More").as_deref(), Some("More"));
    }
}
