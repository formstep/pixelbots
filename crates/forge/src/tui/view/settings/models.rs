//! The factory model row and its deliberate-save draft panel.
use super::Page;
use crate::tui::app::App;
use crate::tui::settings::lines::Line;
use crate::tui::settings::models::{Choice, Form, Status};
use crate::tui::view::Theme;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line as TextLine, Span};
use ratatui::widgets::{Clear, Paragraph};

pub(super) fn rows(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    let models = &app.settings.models;
    page.heading(
        t,
        "Models",
        &["Applies to all bots when they next start or resume."],
    );
    match &models.status {
        Status::Unsupported(why) => {
            page.fixed(t, "provider", &[(why.clone(), t.muted)]);
            return;
        }
        Status::Unavailable(why) => {
            page.line(t, &Line::Models, "provider", &[(format!("× {why}"), t.bad)]);
            return;
        }
        _ => {}
    }
    let (provider, model) = match &models.status {
        Status::Ready(choice) => choice.labels(),
        _ => ("loading…", ""),
    };
    let saved = if models.saved && matches!(models.status, Status::Ready(_)) {
        " · saved"
    } else {
        ""
    };
    page.line(
        t,
        &Line::Models,
        "provider",
        &[(format!("{provider}{saved}"), t.text)],
    );
    page.fixed(t, "model", &[(model.into(), t.text)]);
    if *line == Line::Models {
        let (help, style) = match &models.status {
            Status::Unavailable(why) | Status::Unsupported(why) => {
                (format!("× Models aren't available: {why} · ⏎ retry"), t.bad)
            }
            Status::Loading => ("Loading this factory's models…".into(), t.muted),
            Status::Ready(_) => (
                "⏎ changes the factory's provider and default model.".into(),
                t.muted,
            ),
        };
        page.under(page.said(&help, style));
    }
}

fn text(label: impl Into<String>, style: Style) -> TextLine<'static> {
    TextLine::from(Span::styled(label.into(), style))
}

fn option(form: &Form, t: &Theme, at: usize, label: &str) -> TextLine<'static> {
    let mark = if form.at == at { " › " } else { "   " };
    text(
        format!("{mark}{label}"),
        if form.at == at { t.picked } else { t.text },
    )
}

fn radio(form: &Form, t: &Theme, at: usize, selected: bool, label: &str) -> TextLine<'static> {
    let check = if selected { "(x)" } else { "( )" };
    option(form, t, at, &format!("{check} {label}"))
}

fn choices(form: &Form, t: &Theme) -> Vec<TextLine<'static>> {
    let mut rows = vec![
        text("   Change this factory's models", t.strong),
        TextLine::raw(""),
        text("   Provider", t.strong),
        radio(form, t, 0, matches!(form.draft, Choice::Codex(_)), "Codex"),
        radio(
            form,
            t,
            1,
            matches!(form.draft, Choice::Claude(_)),
            "Claude Code",
        ),
        TextLine::raw(""),
        text("   Model", t.strong),
    ];
    for (n, model) in form.models().into_iter().enumerate() {
        let selected = match &form.draft {
            Choice::Codex(m) | Choice::Claude(m) => *m == model,
            Choice::Defaults => false,
        };
        let label = if n >= 3 {
            format!("custom: {model}")
        } else {
            model
        };
        rows.push(radio(form, t, n + 2, selected, &label));
    }
    rows.push(radio(
        form,
        t,
        form.defaults_at(),
        form.draft == Choice::Defaults,
        "Restore defaults",
    ));
    rows
}

pub(super) fn form(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let Some(form) = &app.settings.models.form else {
        return;
    };
    let width = area.width.saturating_sub(6).min(72);
    let y = (area.y + 1).max(3).min(area.bottom());
    let panel = Rect::new(
        area.x + (area.width - width) / 2,
        y,
        width,
        area.bottom().saturating_sub(y),
    );
    frame.render_widget(Clear, area);
    let mut tail = vec![
        text(
            "   Applies to all bots when they next start or resume.",
            t.muted,
        ),
        TextLine::raw(""),
    ];
    let changed =
        matches!(&app.settings.models.status, Status::Ready(current) if *current != form.draft);
    let save = if form.saving {
        "Saving changes…"
    } else if changed {
        "⏎ save changes"
    } else {
        "no changes"
    };
    tail.push(option(form, t, form.save_at(), save));
    if let Some(why) = &form.error {
        tail.push(text(format!("   × Not saved: {why}"), t.bad));
    }
    tail.push(option(form, t, form.cancel_at(), "cancel"));
    let width = usize::from(panel.width);
    let height = usize::from(panel.height);
    let mut rows = wrapped(choices(form, t), width);
    let mut tail = wrapped(tail, width);
    let help = wrapped(
        vec![
            text("   Restore all factory model defaults.", t.muted),
            TextLine::raw(""),
        ],
        width,
    );
    if rows.len() + help.len() + tail.len() <= height {
        rows.extend(help);
    } else {
        rows.retain(|row| row.width() > 0);
        tail.retain(|row| row.width() > 0);
    }
    if rows.len() + tail.len() > height {
        let room = height.saturating_sub(tail.len()).saturating_sub(1);
        let picked = rows
            .iter()
            .position(|row| row.spans.first().is_some_and(|span| span.style == t.picked))
            .unwrap_or(0);
        let top = picked
            .saturating_sub(room.saturating_sub(1))
            .min(rows.len().saturating_sub(room));
        let end = (top + room).min(rows.len());
        let count = text(
            format!("   ↑ {top} more · ↓ {} more", rows.len() - end),
            t.muted,
        );
        rows = rows[top..end].to_vec();
        rows.push(count);
    }
    rows.extend(tail);
    frame.render_widget(Paragraph::new(rows), panel);
}

fn wrapped(rows: Vec<TextLine<'static>>, width: usize) -> Vec<TextLine<'static>> {
    rows.into_iter()
        .flat_map(|row| {
            let style = row
                .spans
                .first()
                .map_or(Style::default(), |span| span.style);
            let label = row.to_string();
            let picked = label.starts_with(" › ");
            let label = label
                .strip_prefix(" › ")
                .or_else(|| label.strip_prefix("   "))
                .unwrap_or(&label);
            crate::tui::view::text::wrap(label, width.saturating_sub(3))
                .into_iter()
                .enumerate()
                .map(move |(n, line)| {
                    if line.is_empty() {
                        return TextLine::raw("");
                    }
                    let inset = if picked && n == 0 { " › " } else { "   " };
                    text(format!("{inset}{line}"), style)
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::press;
    use crate::tui::view::settings::tests::sized;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn model_forms_at_operator_sizes() {
        for (width, height) in [(90, 26), (120, 40), (80, 24), (60, 20)] {
            for choice in [
                Choice::Codex("gpt-6.1-sol".into()),
                Choice::Claude("private-model".into()),
                Choice::Defaults,
            ] {
                let mut app = crate::tui::settings::tests::on_settings();
                app.settings.models.status = Status::Ready(choice);
                app.open_models();
                let drawn = sized(&mut app, width, height);
                println!("\n== models {width}×{height}\n{drawn}");
                if width == 90 {
                    assert!(
                        drawn
                            .lines()
                            .nth(3)
                            .unwrap()
                            .starts_with("            Change")
                    );
                    assert!(drawn.lines().nth(6).unwrap().starts_with("          › "));
                }
                let plain = crate::tui::view::tests::buffer(&app, &Theme::plain(), width, height);
                assert!(
                    plain
                        .content()
                        .iter()
                        .all(|cell| cell.fg == ratatui::style::Color::Reset
                            && cell.bg == ratatui::style::Color::Reset)
                );
                for wanted in [
                    "Change this factory's models",
                    "Restore defaults",
                    "no changes",
                    "cancel",
                ] {
                    assert!(drawn.contains(wanted), "{wanted}: {drawn}");
                }
                assert!(press(&mut app, KeyCode::Down).is_empty());
                assert!(press(&mut app, KeyCode::Enter).is_empty());
                let form = app.settings.models.form.as_mut().unwrap();
                form.at = form.save_at();
                form.error = Some("disk full".into());
                let drawn = sized(&mut app, width, height);
                assert!(drawn.contains("× Not saved: disk full"), "{drawn}");
                assert!(drawn.contains("cancel"), "{drawn}");
                press(&mut app, KeyCode::Esc);
                assert!(app.settings.models.form.is_none());
                app.update(Msg::Disconnected);
            }
        }
    }
}
