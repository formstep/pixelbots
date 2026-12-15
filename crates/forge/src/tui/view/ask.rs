//! The cards of asks answered in place (spec §8.4, §7.3, §8.6): a
//! permission ask with what each answer keeps, and the yes-or-no asks.

use super::Theme;
use super::text::wrap;
use crate::tui::app::App;
use forge::asks::trust_words;
use forge::text::clean;
use forge_proto::{ApprovalInfo, Ask, AskTarget, Keep};
use ratatui::text::{Line, Span};
use std::fmt::Write as _;
use unicode_width::UnicodeWidthStr;

/// A permission ask in place (spec §8.4, mockup `QaChat`): what the bot
/// wants, the exact command, where and why, and the answers with what each
/// keeps. Every part wraps, so nothing of the command is ever hidden.
pub(super) fn card_lines(app: &App, a: &ApprovalInfo, t: &Theme, width: u16) -> Vec<Line<'static>> {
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
pub(super) fn budget_card(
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
pub(super) fn yes_no_card(
    text: &[&str],
    [yes, no]: [&str; 2],
    t: &Theme,
    width: u16,
) -> Vec<Line<'static>> {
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
