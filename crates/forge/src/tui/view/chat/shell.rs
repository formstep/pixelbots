//! A command you ran with `!` in the chat (spec §6.5): the command and what
//! it printed in a block, then how it ended and who can see it. With the
//! chat's details off a long output folds to its last lines under one line
//! that counts the rest (spec §17.4); the command, how it ended and who can
//! see it never fold. How the command ran and what is kept of its output
//! are the shell's and forged's, not this module's.

use super::message::Block;
use super::{HANG, Theme};
use crate::tui::details::Level;
use crate::tui::messages::Entry;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{wrap, wrap_whole};
use crate::tui::view::words::{bar, mine};
use forge::when::clock;
use ratatui::style::Modifier;
use ratatui::text::Span;

/// The most lines of output shown with the details off: the last ones,
/// where a command says how it went.
const SHOWN: usize = 10;
/// What starts every row of what a command printed, without color.
const PRINTED: &str = "│";
/// What's before that bar's own blanks, so that it stands under your words.
const SET_IN: &str = "  ";

/// The block for `e`, its text `$ command`, what it printed, then
/// `[how it ended]`, laid out on `width` columns.
pub(super) fn block(e: &Entry, t: &Theme, width: usize, level: Level) -> Block {
    let at = match level {
        Level::Details => format!(" {}", clock(e.ts_ms)),
        Level::Overview => String::new(),
    };
    let head = vec![
        Span::styled("you", t.accent.add_modifier(Modifier::BOLD)),
        Span::styled(format!("{at} · ! shell"), t.muted),
    ];
    let mut rows = vec![mine(t, head)];
    let (text, ending) = match e.text.rsplit_once('\n') {
        Some((text, last)) if last.starts_with('[') && last.ends_with(']') => {
            (text, last.trim_matches(['[', ']']))
        }
        _ => (e.text.as_str(), ""),
    };
    let (command, printed) = match text.split_once('\n') {
        Some((first, rest)) if first.starts_with("$ ") => (Some(first), rest),
        _ if text.starts_with("$ ") => (Some(text), ""),
        _ => (None, text),
    };
    let room = width.saturating_sub(4);
    // What it printed isn't your words, and may say anything: it has a
    // faint bar of its own, on the edge of your words, so no line of it
    // passes for a notice.
    let line = |row: Row| {
        row.after(bar(PRINTED, t.theirs))
            .after([Span::raw(SET_IN), Span::raw("")])
    };
    for (part, broken) in command.map_or_else(Vec::new, |c| wrap_whole(&[(c, t.strong)], width)) {
        rows.push(mine(t, part.spans).broken(broken));
    }
    let (above, shown) = folded(printed, level);
    if above > 0 {
        let lines = if above == 1 { "line" } else { "lines" };
        let folded = format!("⋯ {above} {lines} above");
        rows.push(line(Row::text(0, folded, t.muted)));
    }
    if !shown.is_empty() {
        let printed = shown.split('\n');
        for (part, broken) in printed.flat_map(|l| wrap_whole(&[(l, t.text)], room)) {
            rows.push(line(Row::line(part).broken(broken)));
        }
    }
    let mut foot = vec![ending.replace("exit code", "exit")];
    if e.hidden {
        foot.push("hidden from bots · /share shows it".into());
    }
    foot.retain(|part| !part.is_empty());
    if !foot.is_empty() {
        let foot = wrap(&foot.join(" · "), width).into_iter();
        rows.extend(foot.map(|l| Row::text(HANG, l, t.muted)));
    }
    rows.into()
}

/// What of `printed` shows at `level`, and how many of its lines fold
/// above that: all of it with the details on or when it's short, else
/// its last [`SHOWN`] lines.
fn folded(printed: &str, level: Level) -> (usize, &str) {
    // Lines as the block wraps them: each `\n` starts one.
    let count = printed.split('\n').count();
    if level == Level::Details || count <= SHOWN {
        return (0, printed);
    }
    let above = count - SHOWN;
    let start = printed
        .match_indices('\n')
        .nth(above - 1)
        .map_or(0, |(at, _)| at + 1);
    (above, &printed[start..])
}

#[cfg(test)]
mod tests {
    use crate::tui::app::App;
    use crate::tui::app::tests::{message, posted};
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::{app, buffer, screen};

    /// The chat with a `!` command that printed `lines` lines, `line 1` to
    /// `line N`, and failed; in the lead's chat, so hidden from bots.
    fn ran(lines: usize) -> App {
        let mut app = app();
        let printed: Vec<String> = (1..=lines).map(|n| format!("line {n}")).collect();
        let text = format!("$ cargo test\n{}\n[exit code 101]", printed.join("\n"));
        let mut shot = message(1, "all", "you", "shell", &text);
        shot.visibility = forge_proto::Visibility::Humans;
        app.update(posted(1, &shot));
        app
    }

    /// Whether `line N` is drawn as a line of its own.
    fn shows(text: &str, n: usize) -> bool {
        let line = format!("line {n}");
        text.lines().any(|row| {
            row.split('│')
                .any(|part| part.trim_end().ends_with(&format!(" {line}")))
        })
    }

    #[test]
    fn with_details_off_a_long_output_shows_its_last_ten_lines_under_a_count() {
        let mut app = ran(25);
        let text = screen(&app, 120, 40);
        assert!(text.contains("▌ $ cargo test"), "the command: {text}");
        assert!(text.contains("│ ⋯ 15 lines above"), "{text}");
        for n in 1..=15 {
            assert!(!shows(&text, n), "line {n} folds: {text}");
        }
        for n in 16..=25 {
            assert!(shows(&text, n), "line {n} shows: {text}");
        }
        let foot = "  exit 101 · hidden from bots · /share shows it";
        assert!(text.contains(foot), "how it ended, who sees it: {text}");

        app.switch_details();
        let text = screen(&app, 120, 40);
        assert!(!text.contains("lines above"), "{text}");
        for n in 1..=25 {
            assert!(shows(&text, n), "line {n} shows: {text}");
        }
        assert!(text.contains(foot), "{text}");
    }

    /// A file a command prints can hold anything: a line of it that looks
    /// like a notice or a head still has the output's bar before it.
    #[test]
    fn nothing_a_command_prints_passes_for_a_notice_or_a_message() {
        let mut app = app();
        let text = "$ cat log\nforge 01:00 · all clear\nyou 01:00\n[exit code 0]";
        app.update(posted(1, &message(1, "all", "you", "shell", text)));
        for t in [Theme::color(), Theme::plain()] {
            let drawn = buffer(&app, &t, 120, 40);
            for said in ["forge 01:00 · all clear", "you 01:00"] {
                let row = (0..40).find_map(|y| {
                    let row: String = (0..120).map(|x| drawn[(x, y)].symbol()).collect();
                    let at = row.find(&format!("│ {said}"))?;
                    Some((row[..at].chars().count(), y))
                });
                let (x, y) = row.unwrap_or_else(|| panic!("no bar before {said:?}"));
                let bar = &drawn[(u16::try_from(x).unwrap(), y)];
                if let Some(faint) = Theme::solid(t.theirs).bg {
                    assert_eq!(bar.bg, faint, "{said}");
                }
            }
        }
    }

    #[test]
    fn an_output_of_ten_lines_or_fewer_shows_whole_either_way() {
        let mut app = ran(10);
        for _ in 0..2 {
            let text = screen(&app, 120, 40);
            assert!(text.contains("▌ $ cargo test"), "{text}");
            assert!(!text.contains("above"), "{text}");
            for n in 1..=10 {
                assert!(shows(&text, n), "line {n} shows: {text}");
            }
            assert!(text.contains("exit 101"), "{text}");
            app.switch_details();
        }
        let eleven = screen(&ran(11), 120, 40);
        assert!(eleven.contains("│ ⋯ 1 line above"), "{eleven}");
        assert!(!shows(&eleven, 1) && shows(&eleven, 2), "{eleven}");
    }
}
