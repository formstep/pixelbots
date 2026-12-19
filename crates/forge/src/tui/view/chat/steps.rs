//! What a bot did with its tools under its message (mockups `Main` and
//! `QaChat`): with the chat's details on, each call on a line of its own;
//! with them off, one line that counts them and the ones that failed, since
//! a fold never hides what went wrong (spec §17.1). Which calls belong under
//! which message is the chat's to decide, not this module's.

use super::{HANG, Theme};
use crate::tui::activity::ToolCall;
use crate::tui::view::rows::Row;
use crate::tui::view::text::tail_cut;
use forge_proto::StepStatus;
use ratatui::text::Span;

/// The column of what a tool did, after the tool's verb.
const VERB: usize = 9;

/// Each call on its line: its verb, what it acted on cut to `width`, and
/// `· failed` when it did.
pub(super) fn each(calls: &[&ToolCall], t: &Theme, width: usize) -> Vec<Row> {
    let room = width.saturating_sub(VERB);
    calls
        .iter()
        .map(|call| {
            let mut spans = vec![
                Span::styled(format!("{:<VERB$}", call.verb), t.muted),
                Span::styled(tail_cut(&call.target, room.saturating_sub(9)), t.text),
            ];
            if call.status == StepStatus::Failed {
                spans.push(Span::styled(" · failed", t.bad));
            }
            Row::new(HANG, spans)
        })
        .collect()
}

/// The calls in one line, `· 4 steps · 1 failed`; nothing when there are
/// none.
pub(super) fn folded(calls: &[&ToolCall], t: &Theme) -> Option<Row> {
    let steps = match calls.len() {
        0 => return None,
        1 => "· 1 step".to_string(),
        n => format!("· {n} steps"),
    };
    let mut spans = vec![Span::styled(steps, t.muted)];
    let failed = calls
        .iter()
        .filter(|c| c.status == StepStatus::Failed)
        .count();
    if failed > 0 {
        spans.push(Span::styled(format!(" · {failed} failed"), t.bad));
    }
    Some(Row::new(HANG, spans))
}

#[cfg(test)]
mod tests {
    use crate::tui::activity::tests::{call, called, event};
    use crate::tui::app::tests::{message, posted};
    use crate::tui::app::{App, Msg};
    use crate::tui::keys::tests::run;
    use crate::tui::view::tests::{app, screen};
    use forge_proto::{RunStatus, StepStatus};

    /// A chat with developer's message in run #1 and, after it, the calls
    /// of `tools`, each `(tool, target, failed)`.
    fn did(tools: &[(&str, &str, bool)]) -> App {
        let mut app = app();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Running)]));
        let mut said = message(10, "all", "developer", "bot", "I'll run the tests.");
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
        assert!(text.contains("│     · 3 steps · 1 failed"), "{text}");
        for each in ["cargo test", "read     src/lib.rs"] {
            assert!(!text.contains(each), "{each:?} folds: {text}");
        }

        app.switch_details();
        let text = screen(&app, 120, 32);
        assert!(
            text.contains("│     run      cargo test · failed"),
            "{text}"
        );
        assert!(text.contains("│     read     src/lib.rs"), "{text}");
        assert!(!text.contains("3 steps"), "{text}");
    }

    #[test]
    fn a_fold_with_nothing_failed_only_counts_and_one_step_is_one() {
        let app = did(&[("read_file", "src/lib.rs", false)]);
        let text = screen(&app, 120, 32);
        assert!(text.contains("│     · 1 step\n"), "{text}");
        assert!(!text.contains("failed"), "{text}");
        let none = did(&[]);
        assert!(
            !screen(&none, 120, 32).contains("step"),
            "no calls, no line"
        );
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
