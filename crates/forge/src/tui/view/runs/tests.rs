use super::super::tests::{app, detail, flat, screen, step};
use super::Window;
use crate::tui::app::{Focus, Msg, Screen};
use crate::tui::keys::tests::{hint_line, press, run};
use forge_proto::{RunStatus, StepKind, StepStatus, WaitReason};
use ratatui::crossterm::event::KeyCode;

#[test]
fn runs_screen_lists_runs_by_day_with_the_selected_runs_steps() {
    let mut app = app();
    app.screen = Screen::Runs;
    let mut interrupted = run(7, "@developer", RunStatus::Interrupted);
    interrupted.tokens_in = 2_449;
    interrupted.project = Some("shop".into());
    interrupted.tainted = true;
    interrupted.taint_sources = vec!["shell output in #all".into()];
    let mut asking = run(5, "all", RunStatus::Waiting);
    asking.wait_reason = Some(WaitReason::Question);
    let effects = app.update(Msg::Runs(vec![
        interrupted.clone(),
        run(6, "all", RunStatus::Completed),
        asking,
    ]));
    assert_eq!(effects.len(), 1, "the selected run's steps are asked for");
    for (width, height) in [(164, 40), (90, 26)] {
        let text = screen(&app, width, height);
        assert!(
            text.lines().next().unwrap().contains("◆ 1 waiting"),
            "{text}"
        );
        assert!(text.contains("  runs  automations  log"), "{text}");
        assert!(
            text.contains("  ━━━━"),
            "the open tab is underlined: {text}"
        );
        assert!(
            text.contains("run #7    developer       ■ interrupted"),
            "{text}"
        );
        assert!(
            text.contains("from developer chat · shop · ! tainted"),
            "{text}"
        );
        assert!(
            text.contains("run #6    developer       ✓ completed"),
            "{text}"
        );
        assert!(text.contains("from #all"), "{text}");
        assert!(
            text.contains("run #5    developer       ● waiting"),
            "a run waiting for a bot's answer is at work: {text}"
        );
        assert!(text.contains("from #all · waits: question"), "{text}");
        assert!(text.contains("run #7 was interrupted"), "{text}");
        assert!(
            text.contains("! it read shell output in #all: it can't widen"),
            "{text}"
        );
        assert!(text.contains("loading its steps…"), "{text}");
    }
    app.update(Msg::Run(Box::new(detail(&interrupted))));
    for (width, height) in [(164, 40), (90, 26)] {
        let text = screen(&app, width, height);
        assert!(text.contains("developer · started "), "{text}");
        assert!(
            text.contains("in /code/shop · tokens: 2.4k in, 0 out"),
            "{text}"
        );
        assert!(text.contains("3 steps, saved as they ran"), "{text}");
        assert!(
            text.contains("step 2 failed · step 3 outcome unknown"),
            "what went wrong, over the steps: {text}"
        );
        assert!(!text.contains("v shows"), "{text}");
        assert!(
            text.contains("3   write    src/lib.rs · outcome unknown"),
            "the newest: {text}"
        );
        if height == 40 {
            assert!(text.contains("1   model    Claude Code (sonnet)"), "{text}");
            assert!(text.contains("2   run      cargo test · failed"), "{text}");
        } else {
            assert!(text.contains("… 2 earlier steps · 1 failed"), "{text}");
        }
        assert!(
            text.contains("r resume from the last saved step · d discard"),
            "{text}"
        );
        assert!(
            !text.contains('\u{1b}'),
            "escapes from a bot never reach the terminal"
        );
    }
}

/// 40 read steps, the ones `wrong` names with its status.
fn steps(wrong: &[(u32, StepStatus)]) -> Vec<forge_proto::StepInfo> {
    (1..=40)
        .map(|n| {
            let status = wrong
                .iter()
                .find(|(at, _)| *at == n)
                .map_or(StepStatus::Finished, |(_, s)| *s);
            step(
                n,
                StepKind::ToolCall,
                Some("read_file"),
                "read_file a",
                status,
            )
        })
        .collect()
}

/// A run resumed after a crash goes on past the step it lost: that step's
/// unknown outcome is still said when it no longer fits (spec §20, 9).
#[test]
fn an_unknown_outcome_is_shown_among_steps_that_dont_fit() {
    let mut app = app();
    app.screen = Screen::Runs;
    let resumed = run(7, "@developer", RunStatus::Completed);
    app.update(Msg::Runs(vec![resumed.clone()]));
    let mut d = detail(&resumed);
    d.steps = steps(&[(2, StepStatus::Unknown)]);
    app.update(Msg::Run(Box::new(d.clone())));
    for (width, height) in [(80, 24), (164, 40)] {
        let text = screen(&app, width, height);
        assert!(
            flat(&text).contains("earlier steps · 1 outcome unknown"),
            "{text}"
        );
        assert!(
            text.contains("40  read     a"),
            "the newest step shows: {text}"
        );
    }
    // Once none of the hidden ones is unknown, the line says only how many.
    d.steps[1].status = StepStatus::Finished;
    app.update(Msg::Run(Box::new(d)));
    let text = screen(&app, 80, 24);
    assert!(text.contains("earlier steps"), "{text}");
    assert!(!text.contains("unknown"), "{text}");
}

/// The Runs screen always shows each step: `v` changes nothing there.
/// Over the steps a line names every step that failed or whose outcome is
/// unknown, however many there are; pgup and pgdn scroll them a page at a
/// time, and a line says what's cut at either end.
#[test]
fn steps_scroll_under_a_line_naming_each_failed_and_unknown_step() {
    let mut app = app();
    app.show(Screen::Runs, Focus::Within);
    let resumed = run(7, "@developer", RunStatus::Completed);
    app.update(Msg::Runs(vec![resumed.clone()]));
    let mut d = detail(&resumed);
    d.steps = steps(&[
        (3, StepStatus::Failed),
        (7, StepStatus::Unknown),
        (9, StepStatus::Unknown),
        (38, StepStatus::Unknown),
    ]);
    app.update(Msg::Run(Box::new(d.clone())));
    let named = "step 3 failed · steps 7, 9, 38 outcome unknown";
    for (width, height) in [(80, 24), (164, 40)] {
        let text = screen(&app, width, height);
        assert!(
            flat(&text).contains("40 steps, saved as they ran"),
            "{text}"
        );
        assert!(flat(&text).contains(named), "{text}");
        assert!(text.contains("40  read     a"), "the newest: {text}");
        assert!(!text.contains("v shows"), "{text}");
    }
    let newest = screen(&app, 80, 24);
    assert_eq!(press(&mut app, KeyCode::Char('v')), []);
    assert_eq!(screen(&app, 80, 24), newest, "v changes nothing");

    // The app's terminal is 80×24, as drawn.
    let hints = hint_line(&app);
    assert!(hints.starts_with("↑/↓ run · pgup/pgdn steps · "), "{hints}");
    press(&mut app, KeyCode::PageUp);
    let back = screen(&app, 80, 24);
    assert!(flat(&back).contains(named), "it stays: {back}");
    assert!(back.contains("earlier steps · "), "{back}");
    assert!(back.contains("later steps"), "{back}");
    assert!(!back.contains("40  read"), "{back}");
    for _ in 0..40 {
        press(&mut app, KeyCode::PageUp);
    }
    assert_eq!(app.steps_from, Some(0), "pgup stops at the first");
    let first = screen(&app, 80, 24);
    assert!(first.contains("1   read     a"), "{first}");
    assert!(!first.contains("earlier steps"), "{first}");
    assert!(
        first.contains("… 33 later steps · 2 outcome unknown"),
        "what went wrong under the cut: {first}"
    );

    // Scrolled back, new steps don't move it.
    d.steps.push(step(
        41,
        StepKind::ToolCall,
        Some("read_file"),
        "read_file a",
        StepStatus::Finished,
    ));
    app.update(Msg::Run(Box::new(d.clone())));
    let more = screen(&app, 80, 24);
    assert!(more.contains("41 steps, saved as they ran"), "{more}");
    assert!(more.contains("1   read     a"), "{more}");
    assert!(!more.contains("41  read"), "{more}");
    for _ in 0..41 {
        press(&mut app, KeyCode::PageDown);
    }
    assert_eq!(app.steps_from, None, "pgdn stops at the newest");
    assert!(screen(&app, 80, 24).contains("41  read     a"));

    // A reload of the same run keeps where it is; another run starts at
    // its newest.
    press(&mut app, KeyCode::PageUp);
    let two = vec![resumed.clone(), run(6, "all", RunStatus::Completed)];
    app.update(Msg::Runs(two));
    assert!(app.steps_from.is_some(), "kept");
    press(&mut app, KeyCode::Down);
    assert_eq!(app.steps_from, None);

    // Steps that all fit: no line for a cut, and no keys to scroll them.
    press(&mut app, KeyCode::Up);
    d.steps.truncate(2);
    app.update(Msg::Run(Box::new(d)));
    let text = screen(&app, 80, 24);
    assert!(flat(&text).contains("2 steps, saved as they ran"), "{text}");
    assert!(!text.contains("failed"), "nothing went wrong: {text}");
    assert!(!hint_line(&app).contains("pgup"), "{}", hint_line(&app));
}

#[test]
fn a_window_cuts_a_side_with_a_line_and_pages_with_one_step_carried_over() {
    let all = Window::new(5, 5, None);
    assert_eq!((all.from, all.to), (0, 5), "they fit");
    assert!(all.fits());
    assert_eq!(all.paged(false), None, "nothing to scroll");

    // 10 steps in 5 rows: the newest 4 under the line for the earlier.
    let newest = Window::new(10, 5, None);
    assert_eq!((newest.from, newest.to), (6, 10));
    assert_eq!(newest.paged(true), None, "already at the newest");
    let back = newest.paged(false);
    assert_eq!(back, Some(3), "a page is the steps shown but one");
    // Both sides cut: 3 steps between two lines.
    let middle = Window::new(10, 5, back);
    assert_eq!((middle.from, middle.to), (3, 6));
    assert_eq!(middle.paged(false), Some(1));
    assert_eq!(Window::new(10, 5, Some(1)).paged(false), Some(0));
    // The first: 4 steps over the line for the later.
    let first = Window::new(10, 5, Some(0));
    assert_eq!((first.from, first.to), (0, 4));
    assert_eq!(first.paged(false), Some(0), "pgup stops there");
    assert_eq!(first.paged(true), Some(3));
    assert_eq!(middle.paged(true), Some(5));
    let near = Window::new(10, 5, Some(5));
    assert_eq!(near.paged(true), None, "the newest again, followed");
    assert_eq!(
        Window::new(10, 5, Some(9)),
        newest,
        "past the newest is the newest"
    );

    // No room: a step shows anyway.
    let tight = Window::new(10, 0, None);
    assert_eq!((tight.from, tight.to), (9, 10));
}
