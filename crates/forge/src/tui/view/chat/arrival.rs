//! A finished card's work on its way into your branch, as Forge says it
//! under the run whose work it is (spec §10.1): that it comes in, that it's
//! in, or why it isn't, or isn't even committed (§7.1). What isn't Forge's,
//! the files in conflict and what a program printed, stands under that behind
//! an edge of its own. The words are [`forge::arrivals`]'s.

use super::{HANG, Theme, card};
use crate::tui::app::App;
use crate::tui::details::Level;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{wrap, wrap_styled, wrap_whole};
use crate::tui::view::words::{EDGE, bar};
use forge::arrivals::{self, Beside, CAME_IN, DIDNT_COME_IN, NOT_COMMITTED};
use forge::text::one_line;
use forge::when::clock;
use forge_proto::{CardComing, CardNews};
use ratatui::style::Style;
use ratatui::text::Span;

/// The most files that are named, and how many rows of what a program
/// printed are shown, with the details off.
const FILES: usize = 5;
const PRINTED: usize = 3;

/// How much shows of what isn't Forge's about the work of card `number`, and
/// what shows the rest: `v` on its page, and in Waiting the page itself.
pub(in crate::tui::view) fn shows_whole(app: &App, number: u64) -> (Level, String) {
    if app.card_page() == Some(number) {
        (app.level_here(), " · v".into())
    } else {
        (Level::Overview, format!(": o opens card #{number}"))
    }
}

/// What Forge does with a card's work now, and that nothing of yours has
/// changed meanwhile, in rows `width` wide after the marks' columns.
pub(super) fn coming(app: &App, coming: &CardComing, t: &Theme, width: usize) -> Vec<Row> {
    let (state, rest) = arrivals::coming(coming, |bot| app.shown_as(bot));
    let mut rows = stated((state, t.good), &rest, t, width);
    let untouched = wrap(&arrivals::untouched(coming), set_in(width)).into_iter();
    rows.extend(untouched.map(|line| Row::text(HANG * 2, line, t.muted)));
    rows
}

/// Forge's line under a run: a `state` in its style, then the `rest`, in
/// rows `width` wide after the marks' columns, those after its first set in
/// under it.
pub(super) fn stated(state: (&str, Style), rest: &str, t: &Theme, width: usize) -> Vec<Row> {
    let lines = wrap_styled(&[state, (rest, t.muted)], set_in(width)).into_iter();
    lines
        .enumerate()
        .map(|(i, line)| Row::new(indent(i), line.spans))
        .collect()
}

/// What came of it at `ts_ms`; `rest` says what shows what's left out.
pub(in crate::tui::view) fn news(
    news: &CardNews,
    ts_ms: i64,
    t: &Theme,
    width: usize,
    (level, rest): (Level, &str),
) -> Vec<Row> {
    let (state, style, facts) = match news {
        CardNews::CameIn(came) => (CAME_IN, t.good, arrivals::came_in(came)),
        CardNews::DidntComeIn(missed) => (DIDNT_COME_IN, t.bad, arrivals::didnt_come_in(missed)),
        // One sentence, which breaks where it has to.
        CardNews::NotCommitted { why } => {
            let rest = format!(" {} · {}", clock(ts_ms), one_line(why));
            return stated((NOT_COMMITTED, t.bad), &rest, t, width);
        }
    };
    let at = Span::styled(format!(" {}", clock(ts_ms)), t.muted);
    let first = vec![Span::styled(state, style), at];
    let facts = facts
        .into_iter()
        .map(|fact| vec![Span::styled(fact, t.muted)]);
    let facts = std::iter::once(first).chain(facts).collect();
    let lines = card::laid_out(facts, t, set_in(width)).into_iter();
    let mut rows: Vec<Row> = lines
        .enumerate()
        .map(|(i, row)| row.after([Span::raw(" ".repeat(indent(i).into()))]))
        .collect();
    if let Some(what) = arrivals::beside_news(news) {
        rows.extend(aside(&what, t, width, (level, rest)));
    }
    rows
}

/// The columns before row `i` of what Forge says.
const fn indent(i: usize) -> u16 {
    if i == 0 { HANG } else { HANG * 2 }
}

fn set_in(width: usize) -> usize {
    width.saturating_sub(usize::from(HANG)).max(1)
}

/// What isn't Forge's, each row behind the edge that such words have, so
/// none of it passes for Forge's.
pub(in crate::tui::view) fn aside(
    what: &Beside,
    t: &Theme,
    width: usize,
    (level, rest): (Level, &str),
) -> Vec<Row> {
    let whole = level == Level::Details;
    let more = |says: String| {
        let lines = wrap(&format!("⋯ {says}{rest}"), width.max(1)).into_iter();
        lines.map(|line| Row::text(HANG, line, t.muted))
    };
    match what {
        Beside::Files(files) => {
            let shown = if whole { files.len() } else { FILES };
            let mut rows = edged(files.iter().take(shown), t, width);
            let left = files.len().saturating_sub(shown);
            let s = if left == 1 { "" } else { "s" };
            rows.extend(
                (left > 0)
                    .then(|| more(format!("{left} more file{s}")))
                    .into_iter()
                    .flatten(),
            );
            rows
        }
        Beside::Printed(lines) => {
            let said = |line: &&String| !line.trim().is_empty();
            let from = if whole { 0 } else { last_rows(lines) };
            let s = if from == 1 { "" } else { "s" };
            let above = (from > 0).then(|| more(format!("{from} line{s} before these")));
            let mut rows: Vec<Row> = above.into_iter().flatten().collect();
            let shown = lines[from..].iter().filter(|line| whole || said(line));
            rows.extend(edged(shown, t, width));
            rows
        }
    }
}

/// Where the last [`PRINTED`] of `lines` that say something start.
fn last_rows(lines: &[String]) -> usize {
    let says = lines.iter().enumerate().rev();
    let says = says.filter(|(_, line)| !line.trim().is_empty());
    says.take(PRINTED).last().map_or(0, |(at, _)| at)
}

fn edged<'a>(lines: impl Iterator<Item = &'a String>, t: &Theme, width: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    for line in lines {
        let line = line.replace('\t', "    ");
        let mut parts = wrap_whole(&[(&line, t.muted)], width.max(1));
        if parts.is_empty() {
            parts.push((ratatui::text::Line::default(), None));
        }
        let parts = parts.into_iter();
        rows.extend(parts.map(|(part, broken)| {
            let row = Row::new(0, part.spans).broken(broken);
            row.after(bar(EDGE, t.theirs))
        }));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{CameIn, ComingNow, DidntComeIn, NotInWhy, YourFiles};

    fn words(rows: &[Row]) -> Vec<String> {
        let row = |row: &Row| row.line.to_string().trim_end().to_string();
        rows.iter().map(row).collect()
    }

    fn missed(why: NotInWhy) -> CardNews {
        CardNews::DidntComeIn(DidntComeIn {
            onto: "main".into(),
            why,
            at_ms: 0,
            again: false,
        })
    }

    fn drawn(it: &CardNews, width: usize, level: Level) -> Vec<String> {
        words(&news(it, 0, &Theme::color(), width, (level, " · v")))
    }

    #[test]
    fn work_that_comes_in_says_so_and_that_yours_is_as_it_was() {
        let t = Theme::color();
        let on_its_way = CardComing {
            onto: "main".into(),
            folder: "/code/shop".into(),
            files: YourFiles::Along,
            now: ComingNow::Checking("cargo test".into()),
        };
        let rows = coming(&App::default(), &on_its_way, &t, 72);
        assert_eq!(
            words(&rows),
            [
                "  ● comes in… · `cargo test` runs on it and main together",
                "    main and your files in /code/shop are as they were",
            ]
        );
        assert_eq!(rows[0].line.spans[1].style, t.good);
    }

    /// What Forge says wraps between its facts, and what a check printed is
    /// cut to its last rows with words, each behind the edge.
    #[test]
    fn work_that_didnt_come_in_says_why_and_shows_the_end_of_what_was_printed() {
        let mut printed: Vec<String> = (1..=9).map(|n| format!("line {n}")).collect();
        printed.insert(8, " ".into());
        printed.push("✓ done 14:12".into());
        let failed = missed(NotInWhy::Check {
            command: "cargo test".into(),
            ran_out_ms: None,
            printed: printed.join("\n"),
        });
        let at = clock(0);
        let says = [
            format!("  ! didn't come in {at} · `cargo test` failed ·"),
            "    nothing of yours has changed".into(),
        ];
        let cut = drawn(&failed, 60, Level::Overview);
        assert_eq!(cut[..2], says);
        assert_eq!(
            cut[2..],
            [
                "  ⋯ 7 lines before these · v",
                "│ line 8",
                "│ line 9",
                "│ ✓ done 14:12",
            ]
        );
        let whole = drawn(&failed, 60, Level::Details);
        assert_eq!((whole.len(), whole[2].as_str()), (2 + 11, "│ line 1"));
    }

    /// It's the only sign that something is wrong, as nothing asks "done?"
    /// then: its state stands out, and none of the reason is cut.
    #[test]
    fn work_that_isnt_committed_says_why_to_the_last_word() {
        let t = Theme::color();
        let why = "both sides are still marked in src/a.rs; ".repeat(12);
        let not = CardNews::NotCommitted { why: why.clone() };
        for width in [16, 40, 72] {
            let rows = news(&not, 0, &t, width, (Level::Overview, " · v"));
            let said = words(&rows);
            assert!(said.iter().skip(1).all(|row| row.starts_with("    ")));
            let said: Vec<&str> = said.iter().map(|row| row.trim()).collect();
            let whole = format!("! not committed {} · {}", clock(0), why.trim_end());
            assert_eq!(said.join(" "), whole, "{width}");
            assert_eq!(rows[0].line.spans[1].style, t.bad);
            let muted = rows.last().and_then(|row| row.line.spans.last());
            assert_eq!(muted.map(|span| span.style), Some(t.muted));
        }
    }

    #[test]
    fn files_in_conflict_are_named_up_to_five() {
        let files = |n: usize| {
            missed(NotInWhy::Conflicts {
                files: (1..=n).map(|n| format!("{n}.rs")).collect(),
            })
        };
        let five = drawn(&files(5), 90, Level::Overview);
        assert_eq!(five.last().map(String::as_str), Some("│ 5.rs"));
        let more = drawn(&files(9), 90, Level::Overview);
        assert_eq!(more[6..], ["  ⋯ 4 more files · v"]);
        let all = drawn(&files(9), 90, Level::Details);
        assert_eq!((all.len(), all[9].as_str()), (10, "│ 9.rs"));
    }

    #[test]
    fn work_thats_in_says_what_it_passed() {
        let came = CardNews::CameIn(CameIn {
            onto: "main".into(),
            merge: Some("3f6f845".into()),
            checks: vec!["cargo test".into()],
            folder: "/code/shop".into(),
            files: YourFiles::Along,
        });
        let says = "`cargo test` passed · your files in /code/shop have it";
        let says = format!("  ✓ done {} · {says}", clock(0));
        assert_eq!(drawn(&came, 90, Level::Overview), [says]);
    }
}
