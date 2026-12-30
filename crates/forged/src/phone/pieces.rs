//! What bots are writing, as a phone is sent it (docs/spec-relay.md §5.6):
//! the pieces of one reply joined, and at most four lines a second for a run.
//! Each line is a message the relay is paid for.

use forge_proto::RunDelta;
use std::collections::VecDeque;
use std::time::Duration;
use tokio::time::Instant;

/// Between two lines of one run.
const APART: Duration = Duration::from_millis(250);
/// The bytes of text that may wait here. No more is taken in until some has
/// gone: what's written meanwhile is skipped, as for a client on this Mac.
const MOST: usize = 1 << 20;

#[derive(Default)]
pub(super) struct Pieces {
    /// Those with something to send, or whose last line isn't long ago.
    runs: Vec<Run>,
}

struct Run {
    id: String,
    /// One for each of its replies.
    waiting: VecDeque<RunDelta>,
    /// When its next line may go.
    next: Instant,
}

impl Pieces {
    pub(super) fn add(&mut self, piece: RunDelta, now: Instant) {
        let at = self.runs.iter().position(|run| run.id == piece.run_id);
        let at = at.unwrap_or_else(|| {
            self.runs.push(Run {
                id: piece.run_id.clone(),
                waiting: VecDeque::new(),
                next: now,
            });
            self.runs.len() - 1
        });
        let waiting = &mut self.runs[at].waiting;
        match waiting.back_mut() {
            Some(last) if last.reply == piece.reply => last.text.push_str(&piece.text),
            _ => waiting.push_back(piece),
        }
    }

    pub(super) fn has_room(&self) -> bool {
        let waiting = self.runs.iter().flat_map(|run| &run.waiting);
        waiting.map(|piece| piece.text.len()).sum::<usize>() < MOST
    }

    /// When the next line may go, if there's one.
    pub(super) fn due(&self) -> Option<Instant> {
        let waiting = self.runs.iter().filter(|run| !run.waiting.is_empty());
        waiting.map(|run| run.next).min()
    }

    /// The next line that may go now. Say when it [`went`](Self::went).
    pub(super) fn take(&mut self, now: Instant) -> Option<RunDelta> {
        self.runs
            .retain(|run| !run.waiting.is_empty() || run.next > now);
        let runs = self.runs.iter_mut();
        let due = runs.filter(|run| !run.waiting.is_empty() && run.next <= now);
        due.min_by_key(|run| run.next)?.waiting.pop_front()
    }

    /// A line of the run with this id went at `now`.
    pub(super) fn went(&mut self, id: &str, now: Instant) {
        if let Some(run) = self.runs.iter_mut().find(|run| run.id == id) {
            run.next = now + APART;
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::phone) fn piece(run: &str, reply: u32, text: &str) -> RunDelta {
        RunDelta {
            factory: "test-factory".into(),
            run: 1,
            run_id: run.into(),
            reply,
            bot: "developer".into(),
            channel: "all".into(),
            text: text.into(),
        }
    }

    /// What goes at `now`.
    fn goes(pieces: &mut Pieces, now: Instant) -> Vec<(String, u32, String)> {
        let mut gone = Vec::new();
        while let Some(piece) = pieces.take(now) {
            pieces.went(&piece.run_id, now);
            gone.push((piece.run_id, piece.reply, piece.text));
        }
        gone
    }

    fn said(run: &str, reply: u32, text: &str) -> (String, u32, String) {
        (run.into(), reply, text.into())
    }

    #[test]
    fn a_run_has_four_lines_a_second_and_no_word_is_lost() {
        let start = Instant::now();
        let mut pieces = Pieces::default();
        let (mut gone, mut wrote) = (Vec::new(), String::new());
        // A word every 10 milliseconds, for 2 seconds.
        for n in 0..200 {
            let now = start + Duration::from_millis(n * 10);
            let word = format!("{n} ");
            pieces.add(piece("r1", 0, &word), now);
            wrote.push_str(&word);
            gone.extend(goes(&mut pieces, now).into_iter().map(|line| (now, line.2)));
        }
        assert_eq!(gone.len(), 8);
        for five in gone.windows(5) {
            assert!(five[4].0 - five[0].0 >= Duration::from_secs(1));
        }
        let rest = goes(&mut pieces, start + Duration::from_secs(3));
        let texts = gone.into_iter().map(|line| line.1);
        let texts = texts.chain(rest.into_iter().map(|line| line.2));
        assert_eq!(texts.collect::<String>(), wrote);
    }

    #[test]
    fn replies_arent_joined_and_runs_dont_wait_for_each_other() {
        let start = Instant::now();
        let mut pieces = Pieces::default();
        for (run, reply, text) in [
            ("r1", 0, "a"),
            ("r1", 0, "b"),
            ("r1", 1, "c"),
            ("r2", 0, "d"),
        ] {
            pieces.add(piece(run, reply, text), start);
        }
        let first = goes(&mut pieces, start);
        assert_eq!(first, [said("r1", 0, "ab"), said("r2", 0, "d")]);
        assert_eq!(pieces.due(), Some(start + APART));
        assert_eq!(goes(&mut pieces, start + APART / 2), []);
        assert_eq!(goes(&mut pieces, start + APART), [said("r1", 1, "c")]);
        assert_eq!(pieces.due(), None);
        // A run that's done isn't kept.
        assert_eq!(goes(&mut pieces, start + 3 * APART), []);
        assert!(pieces.runs.is_empty());
    }

    #[test]
    fn only_so_much_waits() {
        let now = Instant::now();
        let mut pieces = Pieces::default();
        pieces.add(piece("r1", 0, &"x".repeat(MOST - 1)), now);
        assert!(pieces.has_room());
        pieces.add(piece("r2", 0, "x"), now);
        assert!(!pieces.has_room());
        pieces.take(now).unwrap();
        assert!(pieces.has_room());
    }
}
