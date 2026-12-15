//! Drawing the TUI from its state (spec §17): a header, the screen, a footer
//! with the keys valid right now. Nothing here changes state.

use super::app::{App, Author, Connection, Entry, Focus, RunsTab, Screen, Stream};
use super::keys::hints;
use super::theme::Theme;
use forge::asks::trust_words;
use forge::text::clean;
use forge_proto::{ApprovalInfo, Ask, AskTarget, BotInfo, BotStatus, Keep, RunStatus, RunSummary};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::fmt::Write as _;
use unicode_width::UnicodeWidthStr;

const SIDEBAR_WIDTH: u16 = 30;

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let t = Theme::from_env();
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    frame.render_widget(Paragraph::new(header_line(app, &t)), header);
    match app.screen {
        Screen::Chat => chat(frame, app, &t, body),
        Screen::Runs => runs(frame, app, &t, body),
    }
    frame.render_widget(Paragraph::new(footer_line(app, &t, footer.width)), footer);
}

fn header_line(app: &App, t: &Theme) -> Line<'static> {
    let mut spans = vec![Span::styled(" forge ", t.strong), Span::raw("  ")];
    // The other screens arrive with their milestones; they're shown dimmed.
    for (name, screen) in [
        ("chat", Some(Screen::Chat)),
        ("board", None),
        ("files", None),
        ("git", None),
        ("runs", Some(Screen::Runs)),
    ] {
        let style = match screen {
            Some(s) if s == app.screen => t.accent,
            Some(_) => t.text,
            None => t.muted,
        };
        spans.push(Span::styled(name, style));
        spans.push(Span::styled(" · ", t.muted));
    }
    spans.pop();
    let waiting = app.waiting();
    spans.push(Span::raw("   "));
    spans.push(if waiting > 0 {
        Span::styled(format!("◆ {waiting} waiting"), t.accent)
    } else {
        Span::styled("◆ 0 waiting", t.muted)
    });
    if let Connection::Connected { factory, .. } = &app.connection {
        spans.push(Span::styled(format!("   {factory}"), t.muted));
    }
    Line::from(spans)
}

fn footer_line(app: &App, t: &Theme, width: u16) -> Line<'static> {
    let (state, style) = match &app.connection {
        Connection::Connected { daemon, .. } => (format!("● forged {daemon}"), t.good),
        Connection::Connecting => ("○ connecting".to_string(), t.muted),
        Connection::Lost => ("× forged down · retrying".to_string(), t.bad),
    };
    // The daemon state always shows; key hints lose their last items first.
    let room = usize::from(width).saturating_sub(state.width() + 2);
    let keys = fit_hints(&hints(app), room);
    let gap = usize::from(width)
        .saturating_sub(keys.width() + state.width())
        .max(1);
    Line::from(vec![
        Span::styled(keys, t.muted),
        Span::raw(" ".repeat(gap)),
        Span::styled(state, style),
    ])
}

/// The hints (` · `-separated) that fit in `room` columns, from the left.
fn fit_hints(hints: &str, room: usize) -> String {
    let mut out = String::from(" ");
    for (i, hint) in hints.split(" · ").enumerate() {
        let next = if i == 0 {
            hint.to_string()
        } else {
            format!(" · {hint}")
        };
        if out.width() + next.width() > room {
            break;
        }
        out.push_str(&next);
    }
    out
}

// ---------------------------------------------------------------- chat

fn chat(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, _, main] = Layout::horizontal([
        Constraint::Length(SIDEBAR_WIDTH),
        Constraint::Length(1),
        Constraint::Min(20),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(sidebar(app, t)), side);

    let card = app
        .card()
        .map(|a| card_lines(app, a, t, main.width))
        .unwrap_or_default();
    let card_height = u16::try_from(card.len()).unwrap_or(0);
    let confirm_height = u16::from(app.composer.runs().is_some());
    let [messages, card_area, confirm, composer] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(card_height),
        Constraint::Length(confirm_height),
        Constraint::Length(1),
    ])
    .areas(main);
    if !card.is_empty() {
        frame.render_widget(Paragraph::new(card), card_area);
    }
    let lines = message_lines(app, t, messages.width);
    let height = usize::from(messages.height);
    let end = lines
        .len()
        .saturating_sub(app.scroll.min(lines.len().saturating_sub(height)));
    let start = end.saturating_sub(height);
    frame.render_widget(Paragraph::new(lines[start..end].to_vec()), messages);

    if let Some(runs) = app.composer.runs() {
        let who: Vec<String> = runs
            .iter()
            .map(|r| match &r.model {
                Some(model) => format!("{} ({model})", r.bot),
                None => r.bot.clone(),
            })
            .collect();
        let line = Line::from(vec![
            Span::styled("starts ", t.muted),
            Span::styled(who.join(", "), t.accent),
            Span::styled(" · ⏎ start · esc edit", t.muted),
        ]);
        frame.render_widget(Paragraph::new(line), confirm);
    }

    let prompt = if app.focus == Focus::Typing {
        "› "
    } else {
        "  "
    };
    let place = if app.current.starts_with('@') {
        app.current.clone()
    } else {
        format!("#{}", app.current)
    };
    let shown = if app.composer.is_empty() && app.focus == Focus::Typing {
        Span::styled(format!("message {place}"), t.muted)
    } else {
        Span::styled(
            tail(
                app.composer.text(),
                usize::from(composer.width).saturating_sub(3),
            ),
            t.text,
        )
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![Span::styled(prompt, t.accent), shown])),
        composer,
    );
    if app.focus == Focus::Typing {
        let typed = tail(
            app.composer.text(),
            usize::from(composer.width).saturating_sub(3),
        )
        .width();
        let x = composer.x + 2 + u16::try_from(typed).unwrap_or(u16::MAX);
        frame.set_cursor_position((x.min(composer.right().saturating_sub(1)), composer.y));
    }
}

/// A permission ask in place (spec §8.4, mockup `QaChat`): what the bot
/// wants, the exact command, where and why, and the answers with what each
/// keeps. Every part wraps, so nothing of the command is ever hidden.
fn card_lines(app: &App, a: &ApprovalInfo, t: &Theme, width: u16) -> Vec<Line<'static>> {
    let p = match &a.ask {
        Ask::Permission(p) => p,
        Ask::Budget(b) => return budget_card(a, b, t, width),
        Ask::Trust(ask) => {
            let (title, yes, no) = trust_words(ask);
            let why = "It decides what bots may do; the change isn't in the factory's last commit.";
            return yes_no_card(&[&title, why], [yes, no], t, width);
        }
        Ask::Proposal(_) => return Vec::new(),
    };
    let width = usize::from(width).max(10);
    let bot = &a.requested_by;
    let (title, what, mut context) = match &p.target {
        AskTarget::Command { line, cwd, .. } => (
            format!("{bot} wants to run a command it isn't allowed yet"),
            format!("$ {}", app.edit_for(a.id).unwrap_or(line)),
            format!("in {cwd}"),
        ),
        AskTarget::File { op, path } => (
            format!("{bot} wants to {op} a file it isn't allowed to yet"),
            format!("{op} {path}"),
            "in the project".to_string(),
        ),
    };
    if app.edit_for(a.id).is_some() {
        context.push_str(" · edited by you");
    }
    if let Some(reason) = p.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        let _ = write!(context, " · reason: {}", reason.trim());
    }
    // Everything here came from a bot or its command: shown cleaned of
    // terminal escapes (spec §16.8).
    let mut lines = Vec::new();
    let mut put = |text: &str, key: &str, style| {
        let pad = " ".repeat(key.width() + 2);
        for (i, part) in wrap(&clean(text), width.saturating_sub(pad.width()))
            .into_iter()
            .enumerate()
        {
            let lead = if i == 0 && !key.is_empty() {
                Span::styled(format!(" {key} "), t.accent)
            } else {
                Span::raw(pad.clone())
            };
            lines.push(Line::from(vec![lead, Span::styled(part, style)]));
        }
    };
    put(&title, "", t.strong);
    put(&what, "", t.text);
    put(&context, "", t.muted);
    put("once", "1", t.text);
    match &p.keep {
        Keep::Rules(rules) => {
            let keep = rules.join(", ");
            put(&format!("this run: {keep}"), "2", t.text);
            put(&format!("always on this Mac: {keep}"), "3", t.text);
            put(
                &format!("share with the team: {keep} · proposes bots/{bot}/bot.toml"),
                "4",
                t.text,
            );
        }
        Keep::OnlyOnce(why) => put(&format!("only once or deny: {why}"), "", t.muted),
    }
    put("deny", "n", t.text);
    if matches!(p.target, AskTarget::Command { .. }) {
        put("edit the command first", "e", t.text);
    }
    lines
}

/// A run that reached a budget, asking whether to go on (spec §7.3).
fn budget_card(
    a: &ApprovalInfo,
    b: &forge_proto::BudgetAsk,
    t: &Theme,
    width: u16,
) -> Vec<Line<'static>> {
    let run = a.run.map(|n| format!(" · run #{n}")).unwrap_or_default();
    let title = clean(&format!("{} reached {}{run}", a.requested_by, b.reached));
    let more = format!("go on with {}", b.more);
    yes_no_card(&[&title], [&more, "stop the run"], t, width)
}

/// An ask answered `y` or `n`: its title, any lines that explain it, then
/// what each key does.
fn yes_no_card(text: &[&str], [yes, no]: [&str; 2], t: &Theme, width: u16) -> Vec<Line<'static>> {
    let width = usize::from(width).max(10);
    let mut lines: Vec<Line<'static>> = Vec::new();
    for (i, part) in text.iter().enumerate() {
        let style = if i == 0 { t.strong } else { t.muted };
        lines.extend(
            wrap(&clean(part), width)
                .into_iter()
                .map(|l| Line::styled(l, style)),
        );
    }
    for (key, what) in [("y", yes), ("n", no)] {
        lines.push(Line::from(vec![
            Span::styled(format!(" {key} "), t.accent),
            Span::styled(clean(what), t.text),
        ]));
    }
    lines
}

fn sidebar(app: &App, t: &Theme) -> Vec<Line<'static>> {
    let browsing = app.focus == Focus::Browsing && app.screen == Screen::Chat;
    let mut lines = vec![Line::styled(" channels", t.muted)];
    let rows = app.sidebar_rows();
    for (i, row) in rows.iter().enumerate() {
        if i == app.channels.len() {
            lines.push(Line::raw(""));
            lines.push(Line::styled(" bots", t.muted));
        }
        let open = *row == app.current;
        let style = if browsing && i == app.sidebar {
            t.selected
        } else if open {
            t.strong
        } else {
            t.text
        };
        let marker = if open { "▌" } else { " " };
        let line = match row
            .strip_prefix('@')
            .and_then(|id| app.bots.iter().find(|b| b.id == id))
        {
            Some(bot) => bot_row(bot, marker, style, t),
            None => Line::from(vec![
                Span::styled(marker, t.accent),
                Span::styled(format!("# {row}"), style),
            ]),
        };
        lines.push(line);
    }
    lines
}

fn bot_row(bot: &BotInfo, marker: &str, style: ratatui::style::Style, t: &Theme) -> Line<'static> {
    // The statuses of spec §17.2, each a glyph and a word.
    let (status, status_style) = match (bot.status, bot.run) {
        (BotStatus::Running | BotStatus::Queued, Some(n)) => (format!("● run #{n}"), t.accent),
        (BotStatus::Waiting, _) => ("◆ asking you".to_string(), t.accent),
        (BotStatus::Interrupted, _) => ("■ interrupted".to_string(), t.bad),
        _ => (String::new(), t.muted),
    };
    Line::from(vec![
        Span::styled(marker.to_string(), t.accent),
        Span::styled(format!("{:<4}", short_avatar(&bot.avatar)), t.muted),
        Span::styled(bot.id.clone(), style),
        Span::raw(" "),
        Span::styled(status, status_style),
    ])
}

/// One line of a bot's avatar for the sidebar (spec §17.4): its middle line.
fn short_avatar(avatar: &str) -> String {
    let lines: Vec<&str> = avatar
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .get(lines.len() / 2)
        .copied()
        .unwrap_or("·")
        .chars()
        .take(3)
        .collect()
}

fn message_lines(app: &App, t: &Theme, width: u16) -> Vec<Line<'static>> {
    let width = usize::from(width).saturating_sub(2).max(10);
    let mut lines = Vec::new();
    if app.entries().is_empty() && app.streams_here().next().is_none() {
        lines.push(Line::styled(
            "  Nothing here yet. Write a message; @bot asks a bot.",
            t.muted,
        ));
    }
    for e in app.entries() {
        lines.push(entry_header(e, app, t));
        let body = if e.kind == Author::Local {
            t.muted
        } else {
            t.text
        };
        lines.extend(
            wrap(&e.text, width)
                .into_iter()
                .map(|l| Line::styled(format!("  {l}"), body)),
        );
        lines.push(Line::raw(""));
    }
    for s in app.streams_here() {
        lines.push(stream_header(s, app, t));
        let text = format!("{}▍", s.text);
        lines.extend(
            wrap(&text, width)
                .into_iter()
                .map(|l| Line::styled(format!("  {l}"), t.text)),
        );
        lines.push(Line::raw(""));
    }
    lines
}

fn entry_header(e: &Entry, app: &App, t: &Theme) -> Line<'static> {
    let (avatar, name_style) = match e.kind {
        Author::You => ("›".to_string(), t.accent),
        Author::Shell => ("$".to_string(), t.accent),
        Author::Forge | Author::Local => ("f".to_string(), t.muted),
        Author::Bot => (avatar_of(app, &e.author), t.strong),
    };
    let mut spans = vec![
        Span::styled(format!("{avatar:<4}"), t.muted),
        Span::styled(e.author.clone(), name_style),
        Span::styled(format!("  {}", clock(e.ts_ms)), t.muted),
    ];
    if e.hidden {
        spans.push(Span::styled("  hidden from bots · s shares", t.muted));
    }
    Line::from(spans)
}

fn stream_header(s: &Stream, app: &App, t: &Theme) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{:<4}", avatar_of(app, &s.bot)), t.muted),
        Span::styled(s.bot.clone(), t.strong),
        Span::styled(format!("  ● writing · run #{}", s.run), t.accent),
    ])
}

fn avatar_of(app: &App, bot: &str) -> String {
    app.bots
        .iter()
        .find(|b| b.id == bot)
        .map_or_else(|| "·".to_string(), |b| short_avatar(&b.avatar))
}

/// `text` in a column `width` wide, cut to leave a space after it.
fn cell(text: &str, width: usize) -> String {
    let shown = tail_cut(text, width.saturating_sub(1));
    let pad = width.saturating_sub(shown.width());
    format!("{shown}{}", " ".repeat(pad))
}

/// The start of `text` that fits in `width` columns, with `…` if cut.
fn tail_cut(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        if out.width() + 2 > width {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

fn clock_seconds(ts_ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ts_ms)
        .map(|t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

fn clock(ts_ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ts_ms)
        .map(|t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------- runs

/// The Runs screen: its tabs, then the open one (spec §10.4).
fn runs(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [tabs, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(area);
    let tab = |name: &'static str, on: bool| {
        Span::styled(format!(" {name} "), if on { t.selected } else { t.muted })
    };
    let mut line = vec![
        tab("runs", app.runs_tab == RunsTab::Runs),
        Span::styled("·", t.muted),
        tab("log", app.runs_tab == RunsTab::Log),
    ];
    if app.runs_tab == RunsTab::Log {
        match (&app.log.typing, app.log.search.as_str()) {
            (Some(typed), _) => line.push(Span::styled(format!("   find: {typed}▍"), t.accent)),
            (None, "") => {}
            (None, search) => line.push(Span::styled(format!("   find: {search}"), t.muted)),
        }
    }
    frame.render_widget(Paragraph::new(Line::from(line)), tabs);
    match app.runs_tab {
        RunsTab::Runs => run_list(frame, app, t, body),
        RunsTab::Log => log(frame, app, t, body),
    }
}

/// The log tab: newest at the bottom, the selected event highlighted.
fn log(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let events = &app.log.events;
    if events.is_empty() {
        let empty = if !app.log.loaded {
            "  Loading the log…"
        } else if app.log.search.is_empty() {
            "  Nothing has happened yet."
        } else {
            "  Nothing matches. esc shows everything."
        };
        frame.render_widget(Paragraph::new(Line::styled(empty, t.muted)), area);
        return;
    }
    let height = usize::from(area.height).max(1);
    let selected = app.log.selected().unwrap_or(events.len() - 1);
    // The window ends at the selection, or at the newest when it fits.
    let end = (selected + 1).max(height.min(events.len()));
    let start = end.saturating_sub(height);
    let width = usize::from(area.width);
    let lines: Vec<Line<'static>> = events[start..end]
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let picked = start + i == selected;
            let what = super::log::describe(e);
            let room = width.saturating_sub(10 + 20 + 16);
            Line::from(vec![
                Span::styled(
                    format!(" {:<9}", clock_seconds(e.ts_ms)),
                    if picked { t.selected } else { t.muted },
                ),
                Span::styled(cell(&e.kind, 20), t.accent),
                Span::styled(cell(&e.subject, 16), t.muted),
                Span::styled(tail_cut(&what, room), t.text),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

fn run_list(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let mut lines = vec![Line::styled(
        format!(
            " {:<6}{:<15}{:<17}{:<15}{}",
            "run", "status", "bot", "where", "tokens"
        ),
        t.muted,
    )];
    if app.runs.is_empty() {
        lines.push(Line::styled(
            "  No runs yet. Ask a bot something in chat (g c).",
            t.muted,
        ));
    }
    for (i, r) in app.runs.iter().enumerate() {
        lines.push(run_line(r, i == app.run_cursor, t));
    }
    let height = usize::from(area.height);
    let start = (app.run_cursor + 2).saturating_sub(height);
    frame.render_widget(
        Paragraph::new(lines[start.min(lines.len())..].to_vec()),
        area,
    );
}

fn run_line(r: &RunSummary, selected: bool, t: &Theme) -> Line<'static> {
    let glyph = forge::glyphs::run(r.status);
    let style = match r.status {
        RunStatus::Running | RunStatus::Queued | RunStatus::Waiting => t.accent,
        RunStatus::Completed => t.good,
        RunStatus::Interrupted | RunStatus::Suspended | RunStatus::Failed => t.bad,
        RunStatus::Proposed | RunStatus::Cancelled | RunStatus::Rejected => t.muted,
    };
    let place = if r.channel.starts_with('@') {
        r.channel.clone()
    } else {
        format!("#{}", r.channel)
    };
    let row = t.text;
    let mut spans = vec![
        Span::styled(
            format!(" #{:<5}", r.number),
            if selected { t.selected } else { row },
        ),
        Span::styled(format!("{glyph} {:<13}", r.status), style),
        Span::styled(format!("{:<17}", r.bot), row),
        Span::styled(format!("{place:<15}"), row),
        Span::styled(format!("{}/{}", r.tokens_in, r.tokens_out), t.muted),
    ];
    if let Some(e) = &r.error {
        spans.push(Span::styled(format!("  {e}"), t.bad));
    }
    Line::from(spans)
}

// ---------------------------------------------------------------- text

/// Wrap text to `width` columns at spaces, splitting words that don't fit.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let needed = if line.is_empty() {
                word.width()
            } else {
                line.width() + 1 + word.width()
            };
            if needed > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            for c in word.chars() {
                if line.width() + c.to_string().width() > width {
                    out.push(std::mem::take(&mut line));
                }
                line.push(c);
            }
        }
        out.push(line);
    }
    out
}

/// The end of `text` that fits in `width` columns.
fn tail(text: &str, width: usize) -> String {
    let mut out: Vec<char> = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        let w = c.to_string().width();
        if used + w > width {
            break;
        }
        used += w;
        out.push(c);
    }
    out.into_iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::app::tests::{delta, message, posted};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        let buffer = terminal.backend().buffer();
        buffer
            .content()
            .chunks(usize::from(width))
            .map(|row| {
                row.iter()
                    .map(ratatui::buffer::Cell::symbol)
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn app() -> App {
        let mut app = App::default();
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        app.update(Msg::Bots(vec![BotInfo {
            id: "developer".into(),
            name: "Developer".into(),
            description: String::new(),
            avatar: ">_".into(),
            status: BotStatus::Running,
            run: Some(3),
        }]));
        app
    }

    #[test]
    fn an_ask_shows_in_place_with_its_five_answers() {
        let mut app = app();
        app.update(Msg::Asks(vec![crate::tui::keys::asks::tests::ask(
            7,
            "all",
            "npx playwright test web/tests/orders.spec.ts \u{1b}[2J; rm -rf build/cache",
            &["npx playwright test …"],
        )]));
        let text = screen(&app, 80, 24);
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains("developer wants to run a command it isn't allowed yet"),
            "{text}"
        );
        assert!(
            !text.contains('\u{1b}'),
            "escapes from a bot never reach the terminal"
        );
        assert!(
            flat.contains("rm -rf build/cache"),
            "the whole command shows:\n{text}"
        );
        assert!(flat.contains("reason: check the fix"), "{text}");
        for answer in [
            "1 once",
            "2 this run: npx playwright test …",
            "3 always on this Mac: npx playwright test …",
            "4 share with the team",
            "n deny",
            "e edit the command first",
        ] {
            assert!(flat.contains(answer), "{answer} missing:\n{text}");
        }
        assert!(flat.contains("1–4 allow"), "{text}");
    }

    #[test]
    fn a_capped_ask_offers_only_once_and_deny() {
        let mut app = app();
        let mut capped = crate::tui::keys::asks::tests::ask(7, "all", "curl x", &["curl …"]);
        if let Ask::Permission(p) = &mut capped.ask {
            p.keep =
                forge_proto::Keep::OnlyOnce("a factory policy asks each time for `curl x`".into());
        }
        app.update(Msg::Asks(vec![capped]));
        let flat = screen(&app, 80, 24)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            flat.contains("only once or deny: a factory policy asks each time"),
            "{flat}"
        );
        assert!(!flat.contains("this run:"), "{flat}");
    }

    #[test]
    fn chat_fits_80_by_24_with_header_sidebar_messages_and_footer() {
        let mut app = app();
        app.update(posted(1, &message(1, "all", "you", "you", "fix the build")));
        app.update(delta("On it, looking at"));
        let text = screen(&app, 80, 24);
        let rows: Vec<&str> = text.lines().collect();
        assert!(
            rows[0].starts_with(" forge   chat · board · files · git · runs"),
            "{}",
            rows[0]
        );
        assert!(rows[0].ends_with("acme"));
        assert!(text.contains("▌# all"));
        assert!(text.contains(">_  developer ● run #3"));
        assert!(text.contains("fix the build"));
        assert!(text.contains("developer  ● writing · run #1"));
        assert!(text.contains("On it, looking at▍"));
        assert!(rows[23].starts_with(" ⏎ send · esc browse"), "{}", rows[23]);
        assert!(rows[23].ends_with("● forged 0.1.0"));
    }

    #[test]
    fn a_lost_daemon_is_shown_in_the_footer() {
        let mut app = app();
        app.update(Msg::Disconnected);
        let text = screen(&app, 80, 24);
        let footer = text.lines().last().unwrap();
        assert!(footer.ends_with("× forged down · retrying"), "{footer}");
        assert!(footer.starts_with(" ⏎ send · esc browse"), "{footer}");
    }

    #[test]
    fn runs_screen_lists_runs_with_glyph_and_word() {
        let mut app = app();
        app.screen = Screen::Runs;
        app.update(Msg::Runs(vec![RunSummary {
            number: 7,
            id: "r7".into(),
            bot: "developer".into(),
            channel: "all".into(),
            status: RunStatus::Interrupted,
            wait_reason: None,
            authorization: "you_confirmed".into(),
            mode: "interactive".into(),
            created_at_ms: 0,
            updated_at_ms: 0,
            error: None,
            tokens_in: 10,
            tokens_out: 2,
            project: None,
        }]));
        let text = screen(&app, 80, 24);
        assert!(text.contains("#7    ■ interrupted  developer"), "{text}");
        assert!(text.contains(" runs · log"), "{text}");
        assert!(text.lines().next().unwrap().contains("◆ 1 waiting"));
    }

    #[test]
    fn a_budget_ask_shows_what_going_on_grants() {
        let mut app = app();
        app.update(Msg::Asks(vec![crate::tui::keys::asks::tests::budget_ask(
            5, "all",
        )]));
        let text = screen(&app, 90, 24);
        assert!(
            text.contains("developer reached its tool-call budget (2 calls) · run #1"),
            "{text}"
        );
        assert!(text.contains(" y go on with 2 more tool calls"), "{text}");
        assert!(text.contains(" n stop the run"), "{text}");
    }

    #[test]
    fn a_trust_ask_says_which_file_and_what_each_key_does() {
        let mut app = app();
        app.update(Msg::Asks(vec![crate::tui::keys::asks::tests::trust_ask(
            6,
            forge_proto::TrustChange::Deleted,
        )]));
        let text = screen(&app, 90, 24);
        assert!(
            text.contains("bots/developer/bot.toml was deleted outside Forge"),
            "{text}"
        );
        assert!(text.contains(" y accept the deletion"), "{text}");
        assert!(text.contains(" n keep it"), "{text}");
    }

    #[test]
    fn the_log_tab_shows_events_in_words() {
        let mut app = app();
        app.screen = Screen::Runs;
        app.runs_tab = RunsTab::Log;
        assert!(screen(&app, 80, 24).contains("Loading the log"));
        let tool = forge_proto::EventRecord {
            seq: 9,
            factory: "acme".into(),
            ts_ms: 0,
            kind: "tool.called".into(),
            subject: "run:3".into(),
            data: serde_json::json!({ "summary": "run `cargo test`", "status": "failed" }),
        };
        app.update(Msg::Log {
            search: String::new(),
            events: vec![tool],
        });
        let text = screen(&app, 90, 24);
        assert!(
            text.contains("tool.called         run:3           run `cargo test` → failed"),
            "{text}"
        );
        app.log.typing = Some("cargo".into());
        assert!(screen(&app, 90, 24).contains("find: cargo▍"));
    }

    #[test]
    fn wrapping_keeps_words_and_splits_long_ones() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a\n\nb", 10), ["a", "", "b"]);
        assert_eq!(tail("hello world", 5), "world");
    }
}
