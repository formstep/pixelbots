//! What the printer prints for pieces and stored replies in every order
//! they come in. The sequences named by a letter are review 10's.

use super::*;
use crate::replies::tests::Got::{self, Note, Piece, Stored};
use crate::replies::tests::{piece, reply, review_10};

fn take(p: &mut Printer<Vec<u8>>, got: Got<'_>) {
    match got {
        Piece(run, number, text) => p.delta(piece(run, number, text)).unwrap(),
        Stored(run, number, text) => p.message(&reply(run, Some(number), text)).unwrap(),
        Note(text) => p.note(text).unwrap(),
    }
}

/// What's printed for `got`, in order, and the end of the command.
fn printed(got: &[Got<'_>]) -> String {
    let mut p = Printer::to(Vec::new());
    for g in got {
        take(&mut p, *g);
    }
    p.finish().unwrap();
    String::from_utf8(p.out).unwrap()
}

fn on_screen(p: &Printer<Vec<u8>>) -> &str {
    std::str::from_utf8(&p.out).unwrap()
}

#[test]
fn a_streamed_reply_is_one_line_under_one_name() {
    let got = [
        Piece("r1", 0, "Hi, I'm "),
        Piece("r1", 0, "Developer."),
        Stored("r1", 0, "Hi, I'm Developer."),
    ];
    assert_eq!(printed(&got), "developer › Hi, I'm Developer.\n");
}

/// The stored reply can come before its last pieces: it's printed
/// whole, once, and the pieces after it aren't.
#[test]
fn a_reply_stored_before_its_last_pieces_is_printed_whole_once() {
    let got = [
        Piece("r1", 0, "Hi, I'm "),
        Stored("r1", 0, "Hi, I'm Developer (fake)."),
        Piece("r1", 0, "Developer (fake)."),
    ];
    assert_eq!(printed(&got), "developer › Hi, I'm Developer (fake).\n");
}

/// A stored reply before any of its pieces: printed, and its pieces
/// aren't printed again.
#[test]
fn a_reply_stored_before_any_piece_is_printed_once() {
    let got = [
        Stored("r1", 0, "whole"),
        Piece("r1", 0, "who"),
        Piece("r1", 0, "le"),
    ];
    assert_eq!(printed(&got), "developer › whole\n");
}

/// A run posts reply after reply: each streams on a line of its own as
/// its pieces come, late pieces of the one before dropped.
#[test]
fn every_reply_of_a_run_streams_on_its_own_line() {
    let mut p = Printer::to(Vec::new());
    for got in [
        Piece("r1", 0, "a"),
        Stored("r1", 0, "a"),
        Piece("r1", 1, "b"),
    ] {
        take(&mut p, got);
    }
    assert!(on_screen(&p).ends_with("\ndeveloper › b"), "streamed");
    for got in [
        Stored("r1", 1, "b"),
        Piece("r1", 2, "Hi "),
        Stored("r1", 2, "Hi there"),
        Piece("r1", 2, "there"),
        Piece("r1", 3, "Next"),
    ] {
        take(&mut p, got);
    }
    assert!(on_screen(&p).ends_with("\ndeveloper › Next"), "streamed");
    take(&mut p, Stored("r1", 3, "Next"));
    p.finish().unwrap();
    assert_eq!(
        on_screen(&p),
        "developer › a\ndeveloper › b\ndeveloper › Hi there\ndeveloper › Next\n"
    );
}

#[test]
fn the_last_line_ends_even_if_the_reply_never_came() {
    assert_eq!(printed(&[Piece("r1", 0, "cut")]), "developer › cut\n");
}

/// Review 10's sequences: each reply is printed once, on its own line,
/// however its pieces and its message come.
#[test]
fn a_stream_that_runs_into_the_next_reply_prints_nothing_twice() {
    assert_eq!(
        printed(review_10("A")),
        "developer › one\ndeveloper › two!\n"
    );
}

#[test]
fn replies_stored_before_their_pieces_are_printed_once_each() {
    assert_eq!(
        printed(review_10("B")),
        "developer › one\ndeveloper › two\n"
    );
    assert_eq!(
        printed(review_10("I")),
        "developer › aa\ndeveloper › bb\n",
        "two runs'"
    );
}

#[test]
fn a_reply_stored_ahead_of_the_one_still_streaming_waits_its_turn() {
    let expected = "developer › Hi there\ndeveloper › Next\n";
    assert_eq!(printed(review_10("B2")), expected);
    assert_eq!(
        printed(review_10("O")),
        expected,
        "the next one's last piece late"
    );
}

/// forged stores a reply trimmed, and doesn't store one that is only
/// whitespace.
#[test]
fn whitespace_forged_trims_is_never_printed() {
    let expected = "developer › Hello\ndeveloper › Next\n";
    assert_eq!(printed(review_10("C")), expected);
    assert_eq!(printed(review_10("C2")), "developer › Hello\n");
    assert_eq!(printed(review_10("C3")), expected);
}

#[test]
fn a_whitespace_reply_that_isnt_stored_prints_nothing() {
    let got = [
        Piece("r1", 0, "\n"),
        Piece("r1", 0, " \n"),
        Piece("r1", 1, "Done."),
        Stored("r1", 1, "Done."),
        Piece("r1", 0, "\n"),
    ];
    assert_eq!(printed(&got), "developer › Done.\n");
}

#[test]
fn an_escape_sequence_split_across_pieces_goes_whole() {
    assert_eq!(printed(review_10("D")), "developer › ab\n");
    assert_eq!(
        printed(review_10("D2")),
        "developer › ab\ndeveloper › next\n"
    );
}

/// Pieces a slow client never got (forged skips them).
#[test]
fn pieces_lost_after_their_reply_is_stored_lose_nothing() {
    assert_eq!(
        printed(review_10("E")),
        "developer › Hi there\ndeveloper › Next\n"
    );
    assert_eq!(
        printed(review_10("H")),
        "developer › there\ndeveloper › there we go\n"
    );
}

#[test]
fn the_lost_end_of_a_reply_is_printed_from_its_stored_text() {
    let got = [Piece("r1", 0, "Hi "), Stored("r1", 0, "Hi there.")];
    assert_eq!(printed(&got), "developer › Hi there.\n");
}

/// What streamed doesn't lead into the stored text: what's missing can't
/// be told, so the stored reply is printed whole, and none of it is lost.
#[test]
fn a_reply_missing_pieces_before_its_last_is_printed_whole() {
    assert_eq!(
        printed(review_10("K")),
        "developer › of it\ndeveloper › Start of it\n"
    );
    let gap = [
        Piece("r1", 0, "Hi "),
        // "the" was lost.
        Piece("r1", 0, "re"),
        Stored("r1", 0, "Hi there"),
        Piece("r1", 1, "Next"),
    ];
    assert_eq!(
        printed(&gap),
        "developer › Hi re\ndeveloper › Hi there\ndeveloper › Next\n"
    );
}

#[test]
fn another_runs_line_leaves_each_reply_whole() {
    assert_eq!(
        printed(review_10("F")),
        "developer › one\ndeveloper › two\ndeveloper › xy\n"
    );
}

#[test]
fn empty_pieces_print_nothing() {
    assert_eq!(printed(review_10("G")), "developer › a\n");
}

/// A reply cut off by another line gets only its rest, after `…` on a
/// line of its own, whether its rest streams or comes stored.
#[test]
fn a_reply_cut_off_by_another_gets_only_its_rest_on_a_line_of_its_own() {
    let cut = "developer › one\ndeveloper › two\ndeveloper › … done\n";
    assert_eq!(printed(review_10("J")), cut);
    assert_eq!(printed(review_10("L")), cut, "the same, streamed");
    assert_eq!(
        printed(review_10("W")),
        "developer › Hi\n[5] run.x run:1\ndeveloper › … there\n",
        "cut off by another event"
    );
}

#[test]
fn replies_of_two_runs_written_at_once_take_turns_on_the_screen() {
    let got = [
        Piece("r1", 0, "Hel"),
        Piece("r2", 0, "Wor"),
        Piece("r1", 0, "lo"),
        Stored("r1", 0, "Hello"),
        Stored("r2", 0, "World"),
    ];
    assert_eq!(
        printed(&got),
        "developer › Hel\ndeveloper › Wor\ndeveloper › …lo\ndeveloper › …ld\n"
    );
}

#[test]
fn replies_streamed_before_their_messages_each_have_a_line() {
    assert_eq!(
        printed(review_10("N")),
        "developer › ab\ndeveloper › cd\ndeveloper › ef\n"
    );
}

/// A forged from before replies were numbered streams every piece as
/// reply 0: its message ends the run's stream, and the next pieces start
/// the next.
#[test]
fn a_reply_without_a_number_ends_its_runs_stream() {
    let mut p = Printer::to(Vec::new());
    p.delta(piece("r1", 0, "Hel")).unwrap();
    p.message(&reply("r1", None, "Hello")).unwrap();
    p.delta(piece("r1", 0, "Next")).unwrap();
    p.finish().unwrap();
    assert_eq!(on_screen(&p), "developer › Hello\ndeveloper › Next\n");
}

/// What `pixelbots say` and `pixelbots watch` print for notifications as they
/// come: stored messages, pieces, and a run that stops writing.
#[test]
fn notifications_print_what_they_carry() {
    let event = |seq: i64, kind: &str, data: serde_json::Value| {
        let e = serde_json::json!({ "seq": seq, "factory": "acme", "ts_ms": 0,
            "kind": kind, "subject": "run:1", "data": data });
        Notification::new(notify::EVENT, e)
    };
    let delta = Notification::new(notify::RUN_DELTA, piece("r1", 0, "Hi"));
    let failed = serde_json::json!({ "run": 1, "id": "r1", "bot": "developer",
        "channel": "all", "status": "failed", "authorization": "you_confirmed" });
    let mut p = Printer::to(Vec::new());
    assert!(matches!(p.notification(delta.clone()), Ok(Seen::Delta)));
    let seen = p.notification(event(2, "run.failed", failed)).unwrap();
    assert!(matches!(seen, Seen::Event(e) if e.kind == "run.failed"));
    p.note("[2] run.failed run:1").unwrap();
    p.notification(delta).unwrap();
    let posted = serde_json::to_value(reply("r1", Some(1), "Late")).unwrap();
    p.notification(event(3, "message.posted", posted)).unwrap();
    p.finish().unwrap();
    assert_eq!(
        on_screen(&p),
        "developer › Hi\n[2] run.failed run:1\ndeveloper › Late\n",
        "the failed run's stream ended, and its piece after shows nothing"
    );
}

/// Run #1 (`r1`) becomes `status`, for `reason`.
fn run_event(status: &str, reason: Option<&str>) -> Notification {
    let e = serde_json::json!({ "seq": 2, "factory": "acme", "ts_ms": 0,
        "kind": format!("run.{status}"), "subject": "run:1", "data": { "run": 1, "id": "r1",
        "bot": "developer", "channel": "all", "status": status,
        "wait_reason": reason, "authorization": "you_confirmed" } });
    Notification::new(notify::EVENT, e)
}

/// A run that stops writing in the middle of a reply (here it waits for
/// the subscription's limit) and is driven again later writes the reply
/// it didn't store again, under the same number: on a line of its own.
/// forged writes that it runs again before it streams.
#[test]
fn a_reply_written_again_after_its_run_waited_starts_a_line() {
    let mut p = Printer::to(Vec::new());
    p.delta(piece("r1", 0, "Hel")).unwrap();
    p.notification(run_event("waiting", Some("provider")))
        .unwrap();
    p.notification(run_event("running", None)).unwrap();
    p.delta(piece("r1", 0, "Hello")).unwrap();
    p.message(&reply("r1", Some(0), "Hello")).unwrap();
    p.finish().unwrap();
    assert_eq!(on_screen(&p), "developer › Hel\ndeveloper › Hello\n");
}

/// forged may send a piece after the event that stopped its run (review
/// 11's T3 and T4): it shows nothing, and the reply the run writes once
/// it runs again isn't run onto it.
#[test]
fn a_piece_that_comes_after_its_run_stopped_shows_nothing() {
    for late in [&["Hel", "lo"][..], &["Hel"][..]] {
        let mut p = Printer::to(Vec::new());
        let (first, after) = late.split_at(late.len() - 1);
        for text in first {
            p.delta(piece("r1", 0, text)).unwrap();
        }
        p.notification(run_event("waiting", Some("provider")))
            .unwrap();
        p.delta(piece("r1", 0, after[0])).unwrap();
        p.notification(run_event("queued", None)).unwrap();
        p.notification(run_event("running", None)).unwrap();
        p.delta(piece("r1", 0, "Hello")).unwrap();
        p.message(&reply("r1", Some(0), "Hello")).unwrap();
        p.finish().unwrap();
        let shown = if first.is_empty() {
            ""
        } else {
            "developer › Hel\n"
        };
        assert_eq!(
            on_screen(&p),
            format!("{shown}developer › Hello\n"),
            "{late:?}"
        );
    }
}

/// A pipe closed on the other end (`pixelbots watch | head`): every write
/// says so, for the command to end.
#[test]
fn a_closed_pipe_is_an_error_for_the_command() {
    #[derive(Debug)]
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }
    let closed = |e: io::Error| e.kind() == io::ErrorKind::BrokenPipe;
    let mut p = Printer::to(Closed);
    assert!(p.delta(piece("r1", 0, "Hi")).is_err_and(closed));
    assert!(p.message(&reply("r2", Some(0), "Hi")).is_err_and(closed));
    assert!(p.note("note").is_err_and(closed));
    assert!(p.finish().is_err_and(closed));
}

/// A name is forged's to give, and a note's words may hold what it sent:
/// no escape in either reaches the terminal (spec §16.8).
#[test]
fn a_name_or_a_note_with_an_escape_in_it_is_printed_clean() {
    let named = "dev\u{1b}[2Jeloper";
    let mut p = Printer::to(Vec::new());
    let mut streamed = piece("r1", 0, "Hi");
    streamed.bot = named.into();
    p.delta(streamed).unwrap();
    let mut stored = reply("r2", Some(0), "Done.");
    stored.author = named.into();
    p.message(&stored).unwrap();
    let mut yours = reply("r3", None, "Thanks.");
    (yours.author, yours.author_kind) = ("er\u{1b}]0;pwned\u{7}ik".into(), "you".into());
    p.message(&yours).unwrap();
    p.note("[4] run.\u{1b}[31mqueued run:\u{1b}[2J4").unwrap();
    assert_eq!(
        on_screen(&p),
        "developer › Hi\ndeveloper › Done.\nerik › Thanks.\n[4] run.queued run:4\n"
    );
}
