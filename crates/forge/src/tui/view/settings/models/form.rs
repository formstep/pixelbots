//! Model drafts use the ordinary Settings rows. Choices and failures have
//! independent viewports so neither can displace the explicit actions.

use super::super::{EDGE, Page, VALUE};
use crate::tui::app::App;
use crate::tui::settings::lines::Line;
use crate::tui::settings::models::{Choice, Control, Form, Status};
use crate::tui::view::Theme;
use crate::tui::view::rows::{Row, paint_targets};
use ratatui::Frame;
use ratatui::layout::Rect;
use std::ops::Range;

struct Choices {
    rows: Vec<Row>,
    picked: Option<Range<usize>>,
}

fn control(page: &Page, form: &Form, t: &Theme, on: &Control, name: &str, value: &str) -> Vec<Row> {
    let picked = form.at == *on;
    page.laid(t, name, &[(value.into(), t.text)], picked)
        .into_iter()
        .map(|row| {
            if picked {
                row.fill(0, u16::try_from(page.width).unwrap_or(u16::MAX), t.picked)
            } else {
                row
            }
        })
        .collect()
}

fn choices(page: &Page, form: &Form, t: &Theme) -> Choices {
    let mut rows = Vec::new();
    let mut picked = None;
    let defaults = form.draft == Choice::Defaults;
    if defaults {
        rows.extend(page.laid(t, "provider", &[("factory defaults".into(), t.text)], false));
    }
    for (on, label, selected) in [
        (
            Control::Codex,
            "Codex",
            matches!(form.draft, Choice::Codex(_)),
        ),
        (
            Control::Claude,
            "Claude Code",
            matches!(form.draft, Choice::Claude(_)),
        ),
    ] {
        let check = if selected { "(x)" } else { "( )" };
        let name = if on == Control::Codex && !defaults {
            "provider"
        } else {
            ""
        };
        let first = rows.len();
        rows.extend(control(
            page,
            form,
            t,
            &on,
            name,
            &format!("{check} {label}"),
        ));
        if form.at == on {
            picked = Some(first..rows.len());
        }
    }
    rows.push(Row::blank());
    if defaults {
        rows.extend(page.laid(t, "model", &[("factory defaults".into(), t.text)], false));
    } else {
        for (n, model) in form.models().into_iter().enumerate() {
            let on = Control::Model(model.clone());
            let check = if matches!(&form.draft, Choice::Codex(m) | Choice::Claude(m) if *m == model)
            {
                "(x)"
            } else {
                "( )"
            };
            let label = if n >= 3 {
                format!("custom: {model}")
            } else {
                model
            };
            let first = rows.len();
            rows.extend(control(
                page,
                form,
                t,
                &on,
                if n == 0 { "model" } else { "" },
                &format!("{check} {label}"),
            ));
            if form.at == on {
                picked = Some(first..rows.len());
            }
        }
    }
    rows.push(Row::blank());
    Choices { rows, picked }
}

fn actions(page: &Page, form: &Form, t: &Theme, changed: bool) -> Vec<Row> {
    let defaults = if form.draft == Choice::Defaults {
        "factory defaults"
    } else {
        ""
    };
    let save = if form.saving {
        "saving…"
    } else if changed {
        ""
    } else {
        "no changes"
    };
    let mut rows = control(
        page,
        form,
        t,
        &Control::Defaults,
        "restore defaults",
        defaults,
    );
    rows.extend(control(page, form, t, &Control::Save, "save changes", save));
    rows.extend(control(page, form, t, &Control::Cancel, "cancel", ""));
    rows
}

fn failure(page: &Page, form: &Form) -> Vec<String> {
    let Some(why) = &form.error else {
        return Vec::new();
    };
    let room = page.text_width().saturating_sub(VALUE).max(1);
    why.split('\n')
        .flat_map(|line| {
            let wrapped = crate::tui::view::text::wrap(line, room);
            if wrapped.is_empty() {
                vec![String::new()]
            } else {
                wrapped
            }
        })
        .collect()
}

fn error_indicator(
    page: &Page,
    t: &Theme,
    top: usize,
    remaining: usize,
    footer_width: u16,
) -> Vec<Row> {
    let keys = if footer_width < 80 {
        " · pgup/pgdn error"
    } else {
        ""
    };
    page.laid(
        t,
        "",
        &[(format!("↑ {top} more · ↓ {remaining} more{keys}"), t.muted)],
        false,
    )
}

struct ErrorView {
    rows: Vec<Row>,
    top: usize,
    height: usize,
}

fn error_view(
    page: &Page,
    form: &Form,
    t: &Theme,
    error: &[String],
    room: usize,
    footer_width: u16,
) -> ErrorView {
    let mut height = error.len().min(room);
    // Find space for the indicator after wrapping, including local key help on
    // narrow terminals. Its counts are display rows, not source lines.
    while height > 0 && height < error.len() {
        let top = form.error_top.min(error.len() - height);
        let indicator = error_indicator(page, t, top, error.len() - top - height, footer_width);
        if height + indicator.len() <= room {
            break;
        }
        height -= 1;
    }
    let top = form.error_top.min(error.len().saturating_sub(height));
    let mut rows = Vec::new();
    for (n, line) in error[top..top + height].iter().enumerate() {
        rows.extend(page.laid(
            t,
            if n == 0 { "× not saved" } else { "" },
            &[(line.clone(), t.bad)],
            false,
        ));
    }
    if error.len() > height {
        rows.extend(error_indicator(
            page,
            t,
            top,
            error.len() - top - height,
            footer_width,
        ));
    }
    ErrorView { rows, top, height }
}

struct Layout {
    rows: Vec<Row>,
    choices_top: usize,
    error_top: usize,
    error_height: usize,
    error_len: usize,
}

fn layout(app: &App, t: &Theme, area: Rect) -> Option<Layout> {
    let form = app.settings.models.form.as_ref()?;
    let page = Page::new(usize::from(area.width), Line::Models);
    let height = usize::from(area.height);
    let mut rows = page.said("Change this factory's models", t.strong);
    rows.extend(page.said(
        "Use :model @bot to check individual model overrides.",
        t.muted,
    ));
    rows.push(Row::blank());
    let mut choices = choices(&page, form, t);
    let changed =
        matches!(&app.settings.models.status, Status::Ready(current) if *current != form.draft);
    let actions = actions(&page, form, t, changed);
    let error = failure(&page, form);
    let error_len = error.len();
    // Reserve one error row and its overflow indicator before giving choices room.
    let reserve = if error.is_empty() {
        0
    } else {
        2 + error_indicator(&page, t, error_len, error_len, app.panes.width).len()
    };
    let available = height.saturating_sub(rows.len() + actions.len() + reserve);
    if choices.rows.len() > available {
        // Remove group gaps first, adjusting focus by the same display rows.
        let before = choices.picked.as_ref().map(|picked| {
            let count = |end| {
                choices.rows[..end]
                    .iter()
                    .filter(|row| row.line.width() == 0)
                    .count()
            };
            (count(picked.start), count(picked.end))
        });
        choices.rows.retain(|row| row.line.width() > 0);
        if let (Some(picked), Some((start, end))) = (&mut choices.picked, before) {
            picked.start -= start;
            picked.end -= end;
        }
    }
    let overflow = choices.rows.len() > available;
    let choice_height = if overflow {
        available.saturating_sub(1)
    } else {
        choices.rows.len()
    };
    let last = choices.rows.len().saturating_sub(choice_height);
    let mut choices_top = form.choices_top.min(last);
    if let Some(picked) = choices.picked {
        if picked.start < choices_top {
            choices_top = picked.start;
        } else if picked.end > choices_top + choice_height {
            choices_top = picked.end.saturating_sub(choice_height).min(picked.start);
        }
    }
    let end = (choices_top + choice_height).min(choices.rows.len());
    rows.extend_from_slice(&choices.rows[choices_top..end]);
    if overflow {
        rows.push(Row::text(
            EDGE,
            format!("↑ {choices_top} more · ↓ {} more", choices.rows.len() - end),
            t.muted,
        ));
    }
    rows.extend(actions);
    let error = error_view(
        &page,
        form,
        t,
        &error,
        height.saturating_sub(rows.len() + 1),
        app.panes.width,
    );
    if error_len > 0 {
        rows.push(Row::blank());
        rows.extend(error.rows);
    }
    Some(Layout {
        rows,
        choices_top,
        error_top: error.top,
        error_height: error.height,
        error_len,
    })
}

pub(in crate::tui::view::settings) fn draw(
    frame: &mut Frame<'_>,
    app: &App,
    t: &Theme,
    area: Rect,
) {
    if let Some(layout) = layout(app, t, area) {
        paint_targets(frame, &app.spots, area, &layout.rows);
    }
}

pub(in crate::tui::view) fn settle(app: &mut App, area: Rect) {
    if let Some(layout) = layout(app, &Theme::plain(), area)
        && let Some(form) = &mut app.settings.models.form
    {
        form.choices_top = layout.choices_top;
        form.error_top = layout.error_top;
    }
}

pub(in crate::tui::view) fn error_overflows(app: &App, area: Rect) -> bool {
    layout(app, &Theme::plain(), area).is_some_and(|layout| layout.error_len > layout.error_height)
}

pub(in crate::tui::view) fn scroll_error(app: &mut App, area: Rect, down: bool) {
    if let Some(layout) = layout(app, &Theme::plain(), area)
        && let Some(form) = &mut app.settings.models.form
        && !form.saving
    {
        let step = layout.error_height.saturating_sub(1).max(1);
        form.error_top = if down {
            (layout.error_top + step).min(layout.error_len.saturating_sub(layout.error_height))
        } else {
            layout.error_top.saturating_sub(step)
        };
    }
}
