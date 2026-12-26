//! What the footer says in place of `● Forge is on` while your Claude limit
//! is reached (docs/design/terminal-after-review-screens.md, "A reached
//! limit"). Whether it is, `forge::runs` says; how a form is picked, the
//! footer does.

use super::at_work;
use crate::tui::app::{App, Build, Connection};
use crate::tui::view::Theme;
use forge::runs;
use forge::when::near;
use ratatui::text::Span;

/// The forms of the mark, longest first; the last one never goes. None
/// where the footer says how Forge does as always: no run waits for the
/// reset, something is wrong with Forge itself, or the page has the limit's
/// own row.
pub(super) fn forms(app: &App, t: &Theme) -> Option<Vec<Vec<Span<'static>>>> {
    let Connection::Connected {
        build: Build::This, ..
    } = app.connection
    else {
        return None;
    };
    if app.spots.says_limit_reached() {
        return None;
    }
    let limit = runs::at_limit(&app.runs, app.now_ms)?;
    let mark = |text: String| vec![Span::styled(text, t.accent)];
    let until = limit.until_ms.map(|at| near(at, app.now_ms));
    let until = until.map_or_else(String::new, |when| format!(" until {when}"));
    let whole = mark(format!("! at Claude's limit{until}"));
    let mut forms = Vec::new();
    if let Some(work) = at_work(app, t) {
        forms.push([whole.clone(), vec![work]].concat());
    }
    forms.push(whole);
    if !until.is_empty() {
        forms.push(mark(format!("! at a limit{until}")));
    }
    forms.push(mark("! at a limit".into()));
    Some(forms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::run;
    use crate::tui::view::factory::tests::{local, noon};
    use crate::tui::view::tests::{app, buffer, screen};
    use forge_proto::{RunStatus, RunSummary, WaitReason};
    use jiff::ToSpan;

    const MINUTE: i64 = 60_000;

    fn waits(number: u64, resets: Option<i64>) -> RunSummary {
        RunSummary {
            wait_reason: Some(WaitReason::Provider),
            limit_resets_at_ms: resets,
            ..run(number, "all", RunStatus::Waiting)
        }
    }

    /// Travis's chat at noon, with `runs`.
    fn at_noon(runs: Vec<RunSummary>) -> App {
        let mut app = app();
        app.now_ms = noon();
        app.update(Msg::Runs(runs));
        app
    }

    fn footer(app: &App, width: u16) -> String {
        let shown = screen(app, width, 24);
        shown.lines().last().expect("a footer").to_string()
    }

    /// How many work goes first, then the words get shorter, and the keys
    /// only give way to the shortest.
    #[test]
    fn the_mark_gets_shorter_before_a_key_goes() {
        let at = noon() + 125 * MINUTE;
        let mut app = at_noon(vec![waits(1, Some(at))]);
        app.show(Screen::Chat, Focus::Typing);
        let keys = "   ⏎ send   esc screens";
        for (resets, forms) in [
            (
                Some(at),
                &[
                    "! at Claude's limit until 14:05 · no bot working",
                    "! at Claude's limit until 14:05",
                    "! at a limit until 14:05",
                    "! at a limit",
                ][..],
            ),
            (
                None,
                &[
                    "! at Claude's limit · no bot working",
                    "! at Claude's limit",
                    "! at a limit",
                ],
            ),
        ] {
            app.update(Msg::Runs(vec![waits(1, resets)]));
            let mut seen: Vec<String> = Vec::new();
            for width in (60..=164).rev() {
                let footer = footer(&app, width);
                assert!(footer.starts_with(keys), "{width}: {footer}");
                let mark = footer[footer.find('!').expect("a mark")..].to_string();
                if seen.last() != Some(&mark) {
                    seen.push(mark);
                }
            }
            // Beside these few keys there's room for more than the shortest.
            assert_eq!(seen, forms[..seen.len()], "{resets:?}");
            let all = super::forms(&app, &Theme::plain()).expect("at the limit");
            let all = all.iter().map(|form| {
                let words = form.iter().map(|span| span.content.as_ref());
                words.collect::<String>()
            });
            assert_eq!(all.collect::<Vec<_>>(), forms);
        }
    }

    #[test]
    fn the_shortest_mark_stays_where_keys_have_to_go() {
        let mut app = crate::tui::project::tests::forty();
        app.now_ms = noon();
        app.update(Msg::Runs(vec![waits(1, Some(noon() + MINUTE))]));
        let footer = footer(&app, 60);
        assert!(footer.ends_with(" ! at a limit"), "{footer}");
    }

    #[test]
    fn a_reset_on_another_day_says_which() {
        let tomorrow = jiff::Zoned::now().date().checked_add(1.day());
        let at = local(tomorrow.expect("a day").at(1, 0, 0, 0));
        let app = at_noon(vec![waits(1, Some(at))]);
        let footer = footer(&app, 164);
        assert!(footer.contains("limit until tomorrow 01:00"), "{footer}");
    }

    /// It stays while another run works, loses a time that has passed, and
    /// goes with the last run that waits.
    #[test]
    fn the_mark_is_there_for_as_long_as_a_run_waits() {
        let resets = noon() + 5 * MINUTE;
        let works = RunSummary {
            bot: "lead".into(),
            ..run(2, "all", RunStatus::Running)
        };
        let mut app = at_noon(vec![works.clone(), waits(1, Some(resets))]);
        let says = "! at Claude's limit until 12:05 · ";
        assert!(footer(&app, 164).contains(says), "{}", footer(&app, 164));
        app.now_ms = resets;
        let passed = footer(&app, 164);
        assert!(passed.contains("! at Claude's limit · "), "{passed}");
        app.update(Msg::Runs(vec![works, run(1, "all", RunStatus::Cancelled)]));
        let gone = footer(&app, 164);
        assert!(gone.contains("● Forge is on"), "{gone}");
    }

    #[test]
    fn whats_wrong_with_forge_comes_before_the_mark() {
        for (msg, says) in [
            (Msg::Disconnected, "× Forge stopped"),
            (Msg::AnotherVersion, "! another version of Forge runs"),
            (Msg::AnotherBuild("why".into()), "! another build of Forge"),
        ] {
            let mut app = at_noon(vec![waits(1, None)]);
            app.update(msg);
            let footer = footer(&app, 164);
            assert!(footer.contains(says), "{footer}");
            assert!(!footer.contains("limit"), "{footer}");
        }
    }

    #[test]
    fn the_mark_is_in_the_accent_and_who_works_muted() {
        let app = at_noon(vec![waits(1, None)]);
        let t = Theme::color();
        let drawn = buffer(&app, &t, 164, 24);
        let color = |symbol: &str| {
            let mut cells = (0..164).rev().map(|x| &drawn[(x, 23)]);
            cells.find(|cell| cell.symbol() == symbol).map(|c| c.fg)
        };
        assert_eq!(color("!"), t.accent.fg);
        assert_eq!(color("g"), t.muted.fg, "working");
    }
}
