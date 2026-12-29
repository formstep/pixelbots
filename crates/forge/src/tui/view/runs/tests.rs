use super::super::tests::{app, buffer, detail, flat, screen, step};
use super::{Theme, Window};
use crate::tui::app::{Msg, Part};
use crate::tui::keys::tests::{hint_line, press, run};
use crate::tui::stands;
use crate::tui::view::tests::{beside, first_row};
use forge_proto::{RunStatus, StepKind, StepStatus, WaitReason};
use ratatui::buffer::Cell;
use ratatui::crossterm::event::KeyCode;

#[test]
fn runs_screen_lists_runs_by_day_with_the_selected_runs_steps() {
    let mut app = app();
    app.open_part(Part::Runs);
    let mut interrupted = run(7, "@developer", RunStatus::Interrupted);
    interrupted.tokens_in = 2_449;
    interrupted.project = "shop".into();
    interrupted.tainted = true;
    interrupted.taint_sources = vec!["shell output in the factory's chat".into()];
    let mut asking = run(5, "all", RunStatus::Waiting);
    stands::now(&mut asking, RunStatus::Waiting, Some(WaitReason::Question));
    let effects = app.update(Msg::Runs(vec![
        interrupted.clone(),
        run(6, "all", RunStatus::Completed),
        asking,
    ]));
    assert_eq!(effects.len(), 1, "the selected run's steps are asked for");
    for (width, height) in [(164, 40), (90, 28)] {
        app.update(Msg::Resized { width, height });
        let text = screen(&app, width, height);
        // The sidebar counts it where that shows, else the header.
        let counted = if width < 110 {
            "◆ 1 waiting"
        } else {
            "◆ waiting               1"
        };
        let first = text.lines().nth(first_row(height)).unwrap();
        assert!(first.contains(counted), "{text}");
        assert!(text.contains("   activity · runs"), "{text}");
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
        assert!(text.contains("from the factory's chat"), "{text}");
        assert!(
            text.contains("run #5    developer       ● waiting"),
            "a run waiting for a bot's answer is at work: {text}"
        );
        if height == 40 {
            // Under 30 rows the list keeps a third: run #5's second line
            // is below it there.
            let waits = "from the factory's chat · waits: question";
            assert!(text.contains(waits), "its project is left out: {text}");
        }
        let asks = "Write to lead about run #7";
        let said = text.matches("run #7").count() - text.matches(asks).count();
        assert_eq!(said, 1, "its line says it: {text}");
        assert!(
            text.contains("! it read shell output in the factory's chat: it can't"),
            "{text}"
        );
        assert!(text.contains("loading its steps…"), "{text}");
    }
    app.update(Msg::Run(Box::new(detail(&interrupted))));
    for (width, height) in [(164, 40), (90, 28)] {
        let text = screen(&app, width, height);
        assert!(
            !text.contains("started "),
            "its line in the list says: {text}"
        );
        assert!(
            text.contains("in /code/shop · tokens: 2.4k in, 0 out"),
            "{text}"
        );
        assert!(text.contains("steps, saved as they ran"), "{text}");
        assert!(
            !text.contains("step 2 failed"),
            "the steps all show and say it: {text}"
        );
        assert!(!text.contains("v shows"), "{text}");
        assert!(
            text.contains("3   write    src/lib.rs · outcome unknown"),
            "the newest: {text}"
        );
        assert!(text.contains("1   model    Claude Code (sonnet)"), "{text}");
        assert!(text.contains("2   run      cargo test · failed"), "{text}");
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
    app.open_part(Part::Runs);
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

/// The runs' page always shows each step: `v` changes nothing there.
/// Over the steps a line names every step that failed or whose outcome is
/// unknown, however many there are; pgup and pgdn scroll them a page at a
/// time, and a line says what's cut at either end.
#[test]
fn steps_scroll_under_a_line_naming_each_failed_and_unknown_step() {
    let mut app = app();
    app.open_part(Part::Runs);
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
        assert!(flat(&text).contains("steps, saved as they ran"), "{text}");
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
        first.contains("… 31 later steps · 1 outcome unknown"),
        "what went wrong under the cut: {first}"
    );

    // A click on what's cut brings a page of it, as the wheel there does.
    crate::tui::mouse::tests::click_on(&mut app, "later steps");
    let on = app.steps_from.expect("not at the newest yet");
    assert!(on > 0);
    screen(&app, 80, 24);
    crate::tui::mouse::tests::click_on(&mut app, "earlier steps");
    assert!(app.steps_from < Some(on), "and back");
    press(&mut app, KeyCode::PageUp);
    assert_eq!(app.steps_from, Some(0));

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
    assert!(more.contains("steps, saved as they ran"), "{more}");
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
    assert!(flat(&text).contains("steps, saved as they ran"), "{text}");
    assert!(!text.contains("failed"), "nothing went wrong: {text}");
    assert!(!hint_line(&app).contains("pgup"), "{}", hint_line(&app));
}

/// Under 30 rows, with the detail under the list, the list keeps a third
/// of the body and no blank row stands over the steps' heading; from 30
/// rows up the list keeps half, and the blank row is there.
#[test]
fn a_short_terminal_gives_the_steps_more_rows() {
    let mut app = app();
    app.open_part(Part::Runs);
    let selected = run(9, "all", RunStatus::Completed);
    let mut runs = vec![selected.clone()];
    runs.extend((1..=8).rev().map(|n| run(n, "all", RunStatus::Completed)));
    app.update(Msg::Runs(runs));
    let mut d = detail(&selected);
    d.steps = steps(&[]);
    app.update(Msg::Run(Box::new(d)));
    let lines_of = |width, height| {
        let text = screen(&app, width, height);
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        (text, lines)
    };

    let (text, lines) = lines_of(80, 24);
    // The header and its rule, where you are in the factory, then the list.
    let rule = lines
        .iter()
        .skip(3)
        .position(|l| l.starts_with('─'))
        .unwrap();
    assert_eq!(rule, 5, "a third of the page's 17 rows: {text}");
    let heading = lines
        .iter()
        .position(|l| l.contains("steps, saved as they ran"))
        .unwrap();
    assert!(!lines[heading - 1].trim().is_empty(), "no blank: {text}");
    let shown = lines.iter().filter(|l| l.contains("read     a")).count();
    // 11 rows: how long it took, the heading, a cut line and 8 steps.
    assert_eq!(shown, 8, "{text}");

    let (text, lines) = lines_of(80, 40);
    let rule = lines
        .iter()
        .skip(6)
        .position(|l| l.starts_with('─'))
        .unwrap();
    assert_eq!(rule, 14, "half of the page's 28 rows: {text}");
    let heading = lines
        .iter()
        .position(|l| l.contains("steps, saved as they ran"))
        .unwrap();
    assert!(lines[heading - 1].trim().is_empty(), "a blank: {text}");
}

/// The runs' list never takes more than its third, however
/// few rows a third of the body is.
#[test]
fn the_runs_list_keeps_to_its_third_in_a_tiny_window() {
    let mut app = app();
    app.open_part(Part::Runs);
    let rule_at = |app: &_, height| {
        let text = screen(app, 80, height);
        text.lines().skip(3).position(|l| l.starts_with('─'))
    };
    assert_eq!(rule_at(&app, 9), Some(0), "none of 2 rows, with no runs");
    app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
    assert_eq!(rule_at(&app, 9), Some(0), "none of 2 rows");
    assert_eq!(rule_at(&app, 10), Some(1), "one of 3");
}

#[test]
fn a_window_cuts_a_side_with_a_line() {
    let all = Window::new(5, 5, None);
    assert_eq!((all.from, all.to), (0, 5), "they fit");
    assert!(all.fits());
    assert_eq!(all.paged(false), None, "nothing to scroll");

    // 10 steps in 5 rows: the newest 4 under the line for the earlier.
    let newest = Window::new(10, 5, None);
    assert_eq!((newest.from, newest.to), (6, 10));
    // Both sides cut: 3 steps between two lines.
    let middle = Window::new(10, 5, Some(4));
    assert_eq!((middle.from, middle.to), (4, 7));
    // The first: 4 steps over the line for the later.
    let first = Window::new(10, 5, Some(0));
    assert_eq!((first.from, first.to), (0, 4));
    // From the newest's first step, a page back is cut below.
    let back = Window::new(10, 5, Some(9));
    assert_eq!((back.from, back.to), (6, 9), "past it starts there");

    // No room: a step shows anyway.
    let tight = Window::new(10, 0, None);
    assert_eq!((tight.from, tight.to), (9, 10));
}

/// The window a page back (`down` false) or on from `w`.
fn paged(w: Window, down: bool) -> Option<Window> {
    w.paged(down).map(|at| Window::new(w.len, w.room, Some(at)))
}

/// pgup makes the top step the bottom one and pgdn the bottom step the top
/// one, from the newest, the middle and the first, though the windows on
/// either side show a different number of steps.
#[test]
fn a_page_keeps_the_step_at_its_edge() {
    let newest = Window::new(10, 5, None);
    assert_eq!(newest.paged(true), None, "already at the newest");
    let middle = paged(newest, false).unwrap();
    assert_eq!((middle.from, middle.to), (4, 7), "step 7 carried over");
    let lower = paged(middle, false).unwrap();
    assert_eq!((lower.from, lower.to), (2, 5), "step 5 carried over");
    let first = paged(lower, false).unwrap();
    assert_eq!((first.from, first.to), (0, 4), "the first page, whole");
    assert_eq!(first.paged(false), Some(0), "pgup stops there");

    let on = paged(first, true).unwrap();
    assert_eq!((on.from, on.to), (3, 6), "step 4 carried over");
    let on = paged(on, true).unwrap();
    assert_eq!((on.from, on.to), (5, 8), "step 6 carried over");
    assert_eq!(on.paged(true), None, "the newest again, followed");
    assert_eq!(middle.paged(true), None, "step 7 shows at the newest");

    // 107 steps in 38 rows, as at 130×50: 71–107, then 36–71.
    let newest = Window::new(107, 38, None);
    assert_eq!((newest.from, newest.to), (70, 107));
    let back = paged(newest, false).unwrap();
    assert_eq!((back.from, back.to), (35, 71));
    // In 5 rows, as at 80×24: 104–107, then 102–104.
    let newest = Window::new(107, 5, None);
    assert_eq!((newest.from, newest.to), (103, 107));
    let back = paged(newest, false).unwrap();
    assert_eq!((back.from, back.to), (101, 104));

    // Room for one step between the lines: from the newest 106–107, step
    // 106 alone; then a page is a step.
    let newest = Window::new(107, 3, None);
    assert_eq!((newest.from, newest.to), (105, 107));
    let back = paged(newest, false).unwrap();
    assert_eq!((back.from, back.to), (105, 106), "step 106 carried over");
    let back = paged(back, false).unwrap();
    assert_eq!((back.from, back.to), (104, 105));
    assert_eq!(back.paged(true), None, "the newest again: 106–107");
    let on = Window::new(107, 3, Some(105)).paged(true);
    assert_eq!(on, None, "the newest again");
    // Room for one step under the line: pgup still moves.
    let newest = Window::new(10, 2, None);
    assert_eq!((newest.from, newest.to), (9, 10));
    let back = paged(newest, false).unwrap();
    assert_eq!((back.from, back.to), (8, 9));
}

#[test]
fn the_number_column_fits_the_largest_step_number() {
    let t = super::Theme::plain();
    let numbered = |n| {
        step(
            n,
            StepKind::ToolCall,
            Some("read_file"),
            "read_file a",
            StepStatus::Finished,
        )
    };
    let few: Vec<_> = (1..=40).map(numbered).collect();
    assert_eq!(super::number_width(&few), 4, "at least 4");
    let many = vec![numbered(999), numbered(1000)];
    assert_eq!(super::number_width(&many), 5);
    let text = |s, number| {
        super::step(s, &t, number, 40)
            .line
            .spans
            .iter()
            .map(|s| s.content.to_string())
            .collect::<String>()
    };
    assert_eq!(text(&many[0], 5), "999  read     a");
    assert_eq!(text(&many[1], 5), "1000 read     a");
}

/// A run's bot, chat, project and folder are names from a factory's
/// files and from forged: none is drawn with the letters of an escape in
/// it, in the list or beside it.
#[test]
fn what_a_run_names_is_drawn_clean() {
    let odd = |word: &str| format!("{word}\u{1b}[2J");
    let mut app = app();
    app.open_part(Part::Runs);
    let mut named = run(7, &odd("all"), RunStatus::Completed);
    named.bot = odd("dev");
    named.project = odd("shop");
    app.update(Msg::Runs(vec![named.clone()]));
    let mut d = detail(&named);
    d.workspace = Some(odd("/work/shop"));
    app.update(Msg::Run(Box::new(d)));
    for (width, height) in [(164, 40), (90, 28)] {
        let text = screen(&app, width, height);
        assert!(text.contains("run #7    dev "), "{text}");
        assert!(text.contains("from the factory's chat · shop"), "{text}");
        assert!(text.contains("in /work/shop"), "{text}");
        assert!(!text.contains("[2J"), "{text}");
    }
}

/// The detail leaves out what the run's lines in the list say, but not what
/// they cut.
#[test]
fn what_the_list_cuts_of_a_run_its_detail_says() {
    let mut app = app();
    app.open_part(Part::Runs);
    let mut short = run(5, "all", RunStatus::Waiting);
    short.wait_reason = Some(WaitReason::Question);
    let mut long = run(6, "release-notes-for-all", RunStatus::Waiting);
    long.bot = "documentation-writer".into();
    long.project = "storefront".into();
    long.wait_reason = Some(WaitReason::Question);
    app.update(Msg::Runs(vec![long, short]));
    app.update(Msg::Resized {
        width: 164,
        height: 40,
    });
    // Its line says only what it waits for: the rest didn't fit whole.
    let whole = "documentation-writer · from release-notes-for-all's chat · storefront";
    let text = screen(&app, 164, 40);
    assert!(flat(&text).contains(whole), "{text}");
    assert_eq!(text.matches("waits: question").count(), 2, "each: {text}");
    press(&mut app, KeyCode::Down);
    let text = screen(&app, 164, 40);
    assert_eq!(text.matches("waits: question").count(), 2, "each: {text}");
    assert_eq!(
        text.matches("waiting ").count(),
        3,
        "header and lines: {text}"
    );
}

/// The list leaves out whole parts of a run's second line, never the end of
/// one: its project first, then where it came from.
#[test]
fn a_run_whose_second_line_is_too_long_leaves_out_whole_parts() {
    let line = |channel: &str, project: &str, tainted: bool| {
        let mut app = app();
        app.open_part(Part::Runs);
        let mut waits = run(5, channel, RunStatus::Waiting);
        waits.wait_reason = Some(WaitReason::Question);
        waits.project = project.into();
        waits.tainted = tainted;
        app.update(Msg::Runs(vec![waits]));
        let text = screen(&app, 60, 24);
        let rows: Vec<&str> = text.lines().collect();
        let at = rows.iter().position(|row| row.contains("run #5 "));
        rows[at.expect("its line") + 1].trim().to_owned()
    };
    for (channel, project, tainted, says) in [
        (
            "ops",
            "shop",
            false,
            "from ops's chat · shop · waits: question",
        ),
        (
            "all",
            "shop",
            false,
            "from the factory's chat · waits: question",
        ),
        ("all", "shop", true, "waits: question · ! tainted"),
        (
            "ops",
            "customer-portal",
            false,
            "from ops's chat · waits: question",
        ),
        (
            "x",
            "shop",
            true,
            "from x's chat · waits: question · ! tainted",
        ),
    ] {
        assert_eq!(line(channel, project, tainted), says);
    }
}

/// However long a run's second line is, what it waits for is said whole, and
/// so is why it failed, each once. With `…` right after it, it looks cut.
#[test]
fn a_run_says_what_it_waits_for_and_why_it_failed_whole_and_once() {
    // The words of the list and of the detail beside it, however they wrap.
    let words = |text: &str| {
        let rows = text
            .lines()
            .map(beside)
            .map(|row| row.split_once('│').unwrap_or((row, "")));
        let (list, detail): (Vec<&str>, Vec<&str>) = rows.unzip();
        let words = [list, detail].concat().join(" ");
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let said = |text: &str, what: &str| {
        let cut = text.matches(&format!("{what}…")).count();
        text.matches(what).count() - cut
    };
    let mut app = app();
    app.open_part(Part::Runs);
    for (width, height) in [(164, 40), (80, 30), (60, 24)] {
        app.update(Msg::Resized { width, height });
        for length in 1..60 {
            let mut waits = run(5, &"c".repeat(length), RunStatus::Waiting);
            waits.wait_reason = Some(WaitReason::Question);
            waits.tainted = true;
            waits.taint_sources = vec!["a web page".into()];
            app.update(Msg::Runs(vec![waits]));
            let text = words(&screen(&app, width, height));
            let times = said(&text, "waits: question");
            assert_eq!(times, 1, "{length} at {width}: {text}");
            let mut failed = run(6, &"c".repeat(length), RunStatus::Failed);
            failed.error = Some("cargo test exited 101".into());
            app.update(Msg::Runs(vec![failed]));
            let text = words(&screen(&app, width, height));
            let times = said(&text, "cargo test exited 101");
            assert_eq!(times, 1, "{length} at {width}: {text}");
        }
    }
}

/// Each of many runs has its two lines in view when it's picked, or its
/// detail says what's cut of them.
#[test]
fn a_run_far_down_the_list_says_why_it_failed_too() {
    for (width, height) in [(164, 40), (80, 24), (60, 24), (60, 20)] {
        let mut app = app();
        app.open_part(Part::Runs);
        app.update(Msg::Resized { width, height });
        let runs = (1..=8).rev().map(|n| {
            let mut failed = run(n, "all", RunStatus::Failed);
            failed.error = Some(format!("test {n} exited 101"));
            failed
        });
        app.update(Msg::Runs(runs.collect()));
        for n in (1..=8).rev() {
            let text = screen(&app, width, height);
            let picked = text
                .lines()
                .any(|l| beside(l).starts_with(&format!(" › run #{n} ")));
            assert!(picked, "{n} at {width}: {text}");
            let times = text.matches(&format!("test {n} exited 101")).count();
            assert_eq!(times, 1, "{n} at {width}: {text}");
            press(&mut app, KeyCode::Down);
        }
    }
}

/// A run stands under the day it was asked for; one that ended on another day
/// says which.
#[test]
fn a_run_that_ended_another_day_says_which() {
    const DAY: i64 = 86_400_000;
    let mut app = app();
    let now = app.now_ms;
    app.open_part(Part::Runs);
    let mut long = run(5, "all", RunStatus::Completed);
    long.created_at_ms = now - DAY;
    long.updated_at_ms = now;
    app.update(Msg::Runs(vec![long]));
    let text = screen(&app, 80, 40);
    let rows: Vec<String> = text.lines().map(flat).collect();
    let day = rows.iter().position(|row| row == "yesterday");
    let line = &rows[day.unwrap_or_else(|| panic!("under its day: {text}")) + 1];
    assert!(line.contains("✓ completed today "), "{line}");
}

/// One that stands still says since when, unless that's when it was asked.
#[test]
fn a_run_that_waits_says_since_when_once() {
    let mut app = app();
    let now = app.now_ms;
    app.open_part(Part::Runs);
    let mut waits = run(5, "all", RunStatus::Waiting);
    waits.wait_reason = Some(WaitReason::Question);
    (waits.created_at_ms, waits.updated_at_ms) = (now, now);
    app.update(Msg::Runs(vec![waits.clone()]));
    let text = screen(&app, 80, 40);
    assert!(!text.contains("since "), "{text}");
    waits.created_at_ms = now - 7_200_000;
    app.update(Msg::Runs(vec![waits]));
    let since = format!("since {}", forge::when::near(now, now));
    let text = screen(&app, 80, 40);
    assert!(text.contains(&since), "{since}: {text}");
}

/// It asks you nothing, so it has no mark, and its status stays in its column.
#[test]
fn a_run_that_waits_for_claude_has_no_mark() {
    let mut app = app();
    app.open_part(Part::Runs);
    let mut limited = run(5, "all", RunStatus::Waiting);
    stands::now(&mut limited, RunStatus::Waiting, Some(WaitReason::Provider));
    app.update(Msg::Runs(vec![limited]));
    let text = screen(&app, 80, 40);
    let row = "run #5    developer         waiting";
    assert!(text.contains(row), "{text}");
    let t = Theme::color();
    let drawn = buffer(&app, &t, 80, 40);
    let words = |line: &[Cell]| line.iter().map(Cell::symbol).collect::<String>();
    let mut lines = drawn.content().chunks(80);
    let line = lines.find(|line| words(line).contains(row));
    let line = line.expect("its line");
    let at = words(line).find("waiting").expect("its status");
    assert_eq!(Some(line[at].fg), t.muted.fg);
}

/// A project's chat has its name, which is said once.
#[test]
fn a_run_in_its_projects_chat_names_it_once() {
    let mut app = app();
    app.open_part(Part::Runs);
    let mut own = run(6, "shop", RunStatus::Completed);
    own.project = "shop".into();
    let mut other = run(5, "all", RunStatus::Completed);
    other.project = "shop".into();
    app.update(Msg::Runs(vec![own, other]));
    let text = screen(&app, 80, 40);
    assert!(text.contains("from shop's chat"), "{text}");
    assert!(!text.contains("shop's chat · shop"), "{text}");
    assert!(text.contains("from the factory's chat · shop"), "{text}");
}

/// With nothing to say of a run but its steps, they start beside its line's
/// first row, not a blank one under it.
#[test]
fn a_run_without_facts_starts_with_its_steps() {
    let mut app = app();
    app.open_part(Part::Runs);
    app.update(Msg::Runs(vec![run(5, "all", RunStatus::Running)]));
    let text = screen(&app, 164, 44);
    let detail_of = |row: &str| {
        beside(row)
            .split_once('│')
            .map(|(_, detail)| detail.trim().to_owned())
    };
    let detail: Vec<String> = text.lines().filter_map(detail_of).collect();
    let first = detail.iter().position(|row| !row.is_empty());
    assert_eq!(first, Some(1), "under the pane's own blank row: {text}");
    assert_eq!(detail[1], "loading its steps…", "{text}");
}
