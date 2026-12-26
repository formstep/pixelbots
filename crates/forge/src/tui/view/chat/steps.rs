//! What a bot did with its tools under its message (mockups `Main` and
//! `QaChat`): with the chat's details on, each call on a line of its own;
//! with them off, one line that counts them and the ones that failed, since
//! a fold never hides what went wrong (spec §17.1). Which calls belong under
//! which message is the chat's to decide, not this module's.

use super::{HANG, Theme};
use crate::tui::activity::ToolCall;
use crate::tui::view::rows::Row;
use crate::tui::view::text::tail_cut;
use forge::columns::wide;
use forge_proto::StepStatus;
use ratatui::text::Span;

/// The column of what a tool did, after the tool's verb.
const VERB: usize = 9;

/// Each call on its line, `indent` columns in: its verb, what it acted on
/// cut to `width`, and `· failed` when it did. Only one that failed is as
/// bright as the words.
pub(super) fn each(calls: &[&ToolCall], t: &Theme, indent: u16, width: usize) -> Vec<Row> {
    let set_in = usize::from(indent.saturating_sub(HANG));
    let room = width.saturating_sub(VERB + set_in);
    calls
        .iter()
        .map(|call| {
            let failed = call.status == StepStatus::Failed;
            let target = if failed { t.text } else { t.muted };
            let mut spans = vec![
                Span::styled(format!("{:<VERB$}", call.verb), t.muted),
                Span::styled(tail_cut(&call.target, room.saturating_sub(9)), target),
            ];
            if failed {
                spans.push(Span::styled(" · failed", t.bad));
            }
            Row::new(indent, spans)
        })
        .collect()
}

/// What calls with one of `verbs` are counted as.
struct Kind {
    verbs: &'static [&'static str],
    one: &'static str,
    many: &'static str,
}

/// What a run's calls are counted as, in the order they're said.
const KINDS: [Kind; 3] = [
    Kind {
        verbs: &["write", "edit", "delete"],
        one: "edit",
        many: "edits",
    },
    Kind {
        verbs: &["run"],
        one: "command",
        many: "commands",
    },
    Kind {
        verbs: &["read", "list", "search"],
        one: "read",
        many: "reads",
    },
];

/// What stands folded in one muted line: the `earlier` messages of its run,
/// then the calls, `· 2 edits · 3 commands · 1 failed`, or only how many
/// there were where that's wider than `width`; nothing when there's none of
/// either.
pub(super) fn told(calls: &[&ToolCall], earlier: usize, t: &Theme, width: usize) -> Option<Row> {
    let count = |n: usize, one: &str, many: &str| match n {
        1 => format!("· 1 {one}"),
        n => format!("· {n} {many}"),
    };
    let earlier = (earlier > 0).then(|| count(earlier, "earlier message", "earlier messages"));
    if calls.is_empty() {
        return earlier.map(|said| Row::text(HANG, said, t.muted));
    }
    let mut said = Vec::new();
    let mut rest = calls.len();
    for kind in &KINDS {
        let of = |call: &&&ToolCall| kind.verbs.contains(&call.verb.as_str());
        let n = calls.iter().filter(of).count();
        rest -= n;
        if n > 0 {
            said.push(count(n, kind.one, kind.many));
        }
    }
    let all = count(calls.len(), "step", "steps");
    if said.is_empty() {
        said.push(all.clone());
    } else if rest > 0 {
        said.push(count(rest, "other step", "other steps"));
    }
    let failures = calls.iter().filter(|c| c.status == StepStatus::Failed);
    let failed = match failures.count() {
        0 => String::new(),
        n => format!(" · {n} failed"),
    };
    let with_earlier = |said: String| match &earlier {
        Some(earlier) => format!("{earlier} {said}"),
        None => said,
    };
    let said = with_earlier(said.join(" "));
    let said = if wide(&said) + wide(&failed) > width {
        with_earlier(all)
    } else {
        said
    };
    let mut spans = vec![Span::styled(said, t.muted)];
    if !failed.is_empty() {
        spans.push(Span::styled(failed, t.bad));
    }
    Some(Row::new(HANG, spans))
}

#[cfg(test)]
mod tests {
    use super::{Theme, ToolCall, told, wide};
    use crate::tui::activity::Activity;
    use crate::tui::activity::tests::{call, called, event};
    use crate::tui::app::tests::{message, posted};
    use crate::tui::app::{App, Msg};
    use crate::tui::keys::tests::run;
    use crate::tui::view::tests::{in_shop, screen};
    use forge_proto::{RunStatus, StepStatus};

    /// A chat with developer's message in run #1 and, after it, the calls
    /// of `tools`, each `(tool, target, failed)`.
    fn did(tools: &[(&str, &str, bool)]) -> App {
        let mut app = in_shop();
        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
        let mut said = message(10, "shop", "developer", "bot", "I'll run the tests.");
        said.run_id = Some("r1".into());
        app.update(posted(10, &said));
        let events = tools
            .iter()
            .zip(1..)
            .map(|((tool, target, failed), seq)| {
                let mut c = call("r1", tool, target);
                if *failed {
                    c.status = StepStatus::Failed;
                }
                event(seq, 20 + seq, &c)
            })
            .collect();
        app.update(Msg::Activity(events));
        app
    }

    #[test]
    fn with_details_off_a_messages_calls_fold_into_one_line_that_counts_the_failed() {
        let mut app = did(&[
            ("run_command", "cargo test", true),
            ("read_file", "src/lib.rs", false),
            ("edit_file", "src/lib.rs", false),
        ]);
        let text = screen(&app, 120, 32);
        assert!(
            text.contains("\n     · 1 edit · 1 command · 1 read · 1 failed"),
            "{text}"
        );
        for each in ["cargo test", "read     src/lib.rs"] {
            assert!(!text.contains(each), "{each:?} folds: {text}");
        }

        app.switch_details();
        let text = screen(&app, 120, 32);
        assert!(
            text.contains("\n     run      cargo test · failed"),
            "{text}"
        );
        assert!(text.contains("\n     read     src/lib.rs"), "{text}");
        assert!(!text.contains("1 command"), "{text}");
    }

    /// A click on the line shows that run's steps above it and no other's,
    /// without the chat's details; the line stays where it is, so a second
    /// click there folds them again. In a chat with room under its last
    /// message too.
    #[test]
    fn a_click_on_the_line_opens_that_runs_steps_and_another_folds_them() {
        use crate::tui::messages::Place;
        use crate::tui::mouse::tests::click_on;
        let mut app = did(&[("run_command", "cargo test", true)]);
        app.update(Msg::Runs(vec![
            run(2, "shop", RunStatus::Completed),
            run(1, "shop", RunStatus::Running),
        ]));
        let mut theirs = message(40, "shop", "qa", "bot", "I'll look too.");
        theirs.run_id = Some("r2".into());
        app.update(posted(40, &theirs));
        let read = |n| called(n, 50, "r2", "read_file", &format!("src/{n}.rs"));
        app.update(Msg::Activity((100..160).map(read).collect()));
        app.update(Msg::Resized {
            width: 120,
            height: 32,
        });
        let kept = app.display();
        let row_of = |app: &App, words: &str| {
            let text = screen(app, 120, 32);
            let row = text.lines().position(|row| row.contains(words));
            row.unwrap_or_else(|| panic!("no {words}:\n{text}"))
        };

        let at = row_of(&app, "· 60 reads");
        assert!(click_on(&mut app, "· 60 reads").is_empty());
        assert_eq!(row_of(&app, "· 60 reads"), at, "it stays");
        assert_eq!(row_of(&app, "read     src/159.rs"), at - 1);
        assert!(!screen(&app, 120, 32).contains("cargo test"), "not theirs");
        assert_eq!(app.display(), kept, "a click changes no setting");

        click_on(&mut app, "· 60 reads");
        assert_eq!(row_of(&app, "· 60 reads"), at);
        assert!(!screen(&app, 120, 32).contains("src/159.rs"));
        assert_eq!(app.place, Place::Newest, "it follows what comes again");
    }

    #[test]
    fn a_fold_says_in_words_what_the_calls_came_to() {
        let with = |earlier: usize, calls: &[(&str, bool)], width: usize| -> Vec<String> {
            let calls: Vec<ToolCall> = calls
                .iter()
                .zip(1..)
                .map(|((tool, failed), seq)| {
                    let mut activity = Activity::default();
                    let mut call = call("r1", tool, "x");
                    if *failed {
                        call.status = StepStatus::Failed;
                    }
                    activity.take(&event(seq, seq, &call));
                    let mut taken = activity.between("r1", i64::MIN, None);
                    taken.next().unwrap().clone()
                })
                .collect();
            let calls: Vec<&ToolCall> = calls.iter().collect();
            let row = told(&calls, earlier, &Theme::plain(), width);
            row.iter().map(|row| row.line.to_string()).collect()
        };
        let folded = |calls: &[(&str, bool)], width| with(0, calls, width);
        for (calls, said) in [
            (vec![("read_file", false)], "  · 1 read"),
            (vec![("save_memory", false)], "  · 1 step"),
            (
                vec![("save_memory", false), ("ask_bot", true)],
                "  · 2 steps · 1 failed",
            ),
            (
                vec![("ask_bot", false), ("run_command", false)],
                "  · 1 command · 1 other step",
            ),
            (
                vec![
                    ("list_files", false),
                    ("search_files", false),
                    ("edit_file", false),
                ],
                "  · 1 edit · 2 reads",
            ),
            (
                vec![
                    ("write_file", true),
                    ("delete_file", true),
                    ("read_skill", false),
                ],
                "  · 2 edits · 1 read · 2 failed",
            ),
        ] {
            assert_eq!(folded(&calls, 80), [said]);
        }
        assert_eq!(folded(&[], 80), [] as [&str; 0], "no calls, no line");
        let many = [("run_command", true), ("read_file", false), ("x", false)];
        let whole = "  · 1 command · 1 read · 1 other step · 1 failed";
        assert_eq!(folded(&many, wide(whole) - 2), [whole]);
        let short = "  · 3 steps · 1 failed";
        assert_eq!(folded(&many, wide(whole) - 3), [short], "a column less");

        let whole = "  · 6 earlier messages · 1 command · 1 read · 1 other step · 1 failed";
        assert_eq!(with(6, &many, wide(whole) - 2), [whole]);
        let short = "  · 6 earlier messages · 3 steps · 1 failed";
        assert_eq!(with(6, &many, wide(whole) - 3), [short]);
        assert_eq!(with(1, &[], 80), ["  · 1 earlier message"], "no steps");
    }

    #[test]
    fn with_details_off_a_messages_head_has_no_run_number() {
        let mut app = did(&[]);
        app.update(Msg::Activity(vec![called(1, 20, "r1", "read_file", "x")]));
        let text = screen(&app, 120, 32);
        let head = text.lines().find(|l| l.contains("✢ developer")).unwrap();
        assert!(!head.contains("run #1"), "{head}");
        app.switch_details();
        let text = screen(&app, 120, 32);
        let head = text.lines().find(|l| l.contains("✢ developer")).unwrap();
        assert!(head.contains(" · run #1"), "{head}");
    }
}
