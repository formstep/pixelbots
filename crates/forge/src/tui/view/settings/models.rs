//! The factory model row and its deliberate-save draft page.
pub(in crate::tui::view) mod form;

use super::Page;
use crate::tui::app::App;
use crate::tui::settings::lines::Line;
use crate::tui::settings::models::Status;
use crate::tui::view::Theme;

pub(super) fn rows(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    let models = &app.settings.models;
    page.heading(
        t,
        "Models",
        &["Use :model @bot to check individual model overrides."],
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::press;
    use crate::tui::settings::models::{Choice, Control};
    use crate::tui::view::settings::tests::sized;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn long_failures_keep_actions_visible_and_can_be_read_to_the_end() {
        use crate::tui::app::{Effect, Request};
        use crate::tui::settings::models::Reply;

        for (width, height) in [(90, 26), (120, 40), (80, 24), (79, 24), (60, 20)] {
            let mut app = crate::tui::settings::tests::on_settings();
            app.settings.models.status = Status::Ready(Choice::Claude("private-model".into()));
            app.open_models();
            sized(&mut app, width, height);
            press(&mut app, KeyCode::Enter);
            app.settings.models.form.as_mut().unwrap().at = Control::Save;
            let effects = press(&mut app, KeyCode::Enter);
            let [Effect::Request(Request::Models(call))] = effects.as_slice() else {
                panic!()
            };
            let why = "first error line\n\n".to_owned()
                + &"A detailed failure with enough words to wrap across the value column.\n"
                    .repeat(30)
                + "last error line";
            app.update(Msg::Models(call.clone(), Reply::Saved(Err(why.clone()))));
            let drawn = sized(&mut app, width, height);
            assert!(
                drawn.contains("save changes") && drawn.contains("cancel"),
                "{drawn}"
            );
            assert!(drawn.contains("first error line"), "{drawn}");
            assert!(
                drawn.contains("pgup/pgdn") && drawn.contains("error"),
                "{drawn}"
            );
            assert_eq!(
                drawn.lines().last().unwrap().contains("pgup/pgdn"),
                width >= 80
            );
            let plain = crate::tui::view::tests::buffer(&app, &Theme::plain(), width, height);
            assert!(
                plain
                    .content()
                    .iter()
                    .all(|cell| cell.fg == ratatui::style::Color::Reset
                        && cell.bg == ratatui::style::Color::Reset)
            );
            for _ in 0..150 {
                assert!(press(&mut app, KeyCode::PageDown).is_empty());
            }
            let drawn = sized(&mut app, width, height);
            println!("\n== long model failure {width}×{height}\n{drawn}");
            assert!(
                drawn.contains("last error line") && drawn.contains("↓ 0 more"),
                "{drawn}"
            );
            let form = app.settings.models.form.as_ref().unwrap();
            assert_eq!(form.at, Control::Save);
            assert_eq!(form.draft, Choice::Codex("gpt-6.1-sol".into()));
            assert_eq!(form.error.as_ref(), Some(&why));
            assert!(form.error_top > 0);
            for _ in 0..150 {
                press(&mut app, KeyCode::PageUp);
            }
            assert_eq!(app.settings.models.form.as_ref().unwrap().error_top, 0);
            press(&mut app, KeyCode::PageDown);
            let effects = press(&mut app, KeyCode::Enter);
            let [Effect::Request(Request::Models(call))] = effects.as_slice() else {
                panic!()
            };
            app.update(Msg::Models(call.clone(), Reply::Saved(Err(why))));
            assert_eq!(
                app.settings.models.form.as_ref().unwrap().error_top,
                0,
                "new failure starts at top"
            );
            for _ in 0..150 {
                press(&mut app, KeyCode::PageDown);
            }
            let drawn = sized(&mut app, 120, 200);
            assert_eq!(
                app.settings.models.form.as_ref().unwrap().error_top,
                0,
                "resize clamps scroll"
            );
            assert!(
                drawn.contains("first error line") && drawn.contains("last error line"),
                "{drawn}"
            );
            assert!(!drawn.contains("pgup/pgdn error"));
            assert!(press(&mut app, KeyCode::Tab).is_empty());
            assert_eq!(
                app.settings.models.form.as_ref().unwrap().at,
                Control::Cancel
            );
            assert!(press(&mut app, KeyCode::Enter).is_empty());
            assert!(app.settings.models.form.is_none());
        }
    }

    #[test]
    fn model_drafts_use_settings_alignment_and_only_focus_is_tinted() {
        for (width, height) in [(90, 26), (120, 40)] {
            let mut app = crate::tui::settings::tests::on_settings();
            app.settings.models.status = Status::Ready(Choice::Codex("gpt-6.1-sol".into()));
            app.open_models();
            let drawn = sized(&mut app, width, height);
            let lines: Vec<_> = drawn.lines().collect();
            let title = lines
                .iter()
                .position(|line| line.contains("Change this factory"))
                .unwrap();
            let x = lines[title].split("Change").next().unwrap().chars().count();
            let provider = lines
                .iter()
                .position(|line| line.contains("provider"))
                .unwrap();
            let model = lines
                .iter()
                .position(|line| line.chars().skip(x).take(6).eq("model ".chars()))
                .unwrap();
            let cancel = lines
                .iter()
                .position(|line| line.trim_end().ends_with("cancel"))
                .unwrap();
            assert_eq!(
                lines[provider].chars().skip(x).take(8).collect::<String>(),
                "provider"
            );
            assert_eq!(
                lines[provider]
                    .chars()
                    .skip(x + super::super::VALUE)
                    .take(9)
                    .collect::<String>(),
                "(x) Codex"
            );
            assert!(
                lines[model]
                    .chars()
                    .skip(x + super::super::VALUE)
                    .collect::<String>()
                    .starts_with("(x) gpt-6.1-sol")
            );
            let theme = Theme::shown(true);
            let buffer = crate::tui::view::tests::buffer(&app, &theme, width, height);
            for y in title..=cancel {
                for column in x - usize::from(super::super::EDGE)..usize::from(width) {
                    let bg = if y == provider {
                        theme.picked.bg
                    } else {
                        theme.canvas.bg
                    };
                    assert_eq!(
                        Some(
                            buffer[(u16::try_from(column).unwrap(), u16::try_from(y).unwrap())].bg
                        ),
                        bg
                    );
                }
            }
            press(&mut app, KeyCode::Tab);
            press(&mut app, KeyCode::Tab);
            press(&mut app, KeyCode::Enter);
            let drawn = sized(&mut app, width, height);
            assert_eq!(drawn.matches("factory defaults").count(), 3, "{drawn}");
            assert!(
                !drawn.contains("(x)"),
                "defaults must not imply a selected provider: {drawn}"
            );
            assert!(drawn.contains("› restore defaults"), "{drawn}");
        }
    }

    #[test]
    fn model_forms_at_operator_sizes() {
        for (width, height) in [(90, 26), (120, 40), (80, 24), (79, 24), (60, 20)] {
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
                    "restore defaults",
                    "no changes",
                    "cancel",
                ] {
                    assert!(drawn.contains(wanted), "{wanted}: {drawn}");
                }
                assert!(press(&mut app, KeyCode::Down).is_empty());
                assert!(press(&mut app, KeyCode::Enter).is_empty());
                let form = app.settings.models.form.as_mut().unwrap();
                form.at = Control::Save;
                form.error = Some("disk full".into());
                let drawn = sized(&mut app, width, height);
                assert!(
                    drawn.contains("× not saved") && drawn.contains("disk full"),
                    "{drawn}"
                );
                assert!(drawn.contains("cancel"), "{drawn}");
                press(&mut app, KeyCode::Esc);
                assert!(app.settings.models.form.is_none());
                app.update(Msg::Disconnected);
            }
        }
    }
}
