//! Model settings are a draft until the save row is confirmed.
use super::*;
use crate::tui::app::Msg;
use crate::tui::keys::tests::press;

fn preview(note: Option<&str>) -> Reply {
    Reply::Read(Ok(PostPreview {
        channel: "all".into(),
        mentioned: false,
        runs: Vec::new(),
        unknown_mentions: Vec::new(),
        note: note.map(str::to_string),
    }))
}

fn ready(note: &str) -> App {
    let mut app = App::default();
    let Effect::Request(Request::Models(call)) = app.load_models() else {
        panic!()
    };
    app.update(Msg::Models(call, preview(Some(note))));
    app
}

#[test]
fn missing_and_malformed_contracts_disable_writes() {
    for note in [
        None,
        Some(":model"),
        Some(":model codex "),
        Some(":model claude opus extra"),
        Some(":model default\n"),
    ] {
        let mut app = App::default();
        let Effect::Request(Request::Models(call)) = app.load_models() else {
            panic!()
        };
        app.update(Msg::Models(call, preview(note)));
        assert!(matches!(app.settings.models.status, Status::Unsupported(_)));
        assert!(app.settings.models.form.is_none());
    }
}

#[test]
fn a_preview_that_plans_runs_is_never_supported() {
    let mut app = App::default();
    let Effect::Request(Request::Models(call)) = app.load_models() else {
        panic!()
    };
    let Reply::Read(Ok(mut answer)) = preview(Some(":model default")) else {
        panic!()
    };
    answer
        .runs
        .push(crate::tui::keys::tests::planned("developer"));
    app.update(Msg::Models(call, Reply::Read(Ok(answer))));
    assert!(matches!(app.settings.models.status, Status::Unsupported(_)));
    assert!(
        !app.settings_lines()
            .contains(&crate::tui::settings::lines::Line::Models)
    );
    assert!(app.open_models().is_empty());
    assert!(app.settings.models.form.is_none());
}

#[test]
fn keyboard_groups_restore_and_cancel_do_not_write_until_save() {
    let mut app = ready(":model claude sonnet");
    app.open_models();
    assert!(press(&mut app, KeyCode::Enter).is_empty());
    assert_eq!(
        app.settings.models.form.as_ref().unwrap().draft,
        Choice::Codex("gpt-6.1-sol".into())
    );
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.settings.models.form.as_ref().unwrap().draft,
        Choice::Codex("gpt-6.1-terra".into())
    );
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.settings.models.form.as_ref().unwrap().draft,
        Choice::Claude("sonnet".into())
    );
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert!(press(&mut app, KeyCode::Enter).is_empty());
    assert_eq!(
        app.settings.models.form.as_ref().unwrap().draft,
        Choice::Defaults
    );
    press(&mut app, KeyCode::Tab);
    assert!(
        press(&mut app, KeyCode::Char(' ')).is_empty(),
        "space on save never posts"
    );
    press(&mut app, KeyCode::Tab);
    assert!(press(&mut app, KeyCode::Enter).is_empty());
    assert!(app.settings.models.form.is_none());
}

#[test]
fn opening_cancelling_and_radio_selection_never_post() {
    let mut app = ready(":model codex custom-42");
    assert!(app.open_models().is_empty());
    assert!(
        app.settings
            .models
            .form
            .as_ref()
            .unwrap()
            .models()
            .contains(&"custom-42".into())
    );
    assert!(press(&mut app, KeyCode::Down).is_empty());
    assert!(press(&mut app, KeyCode::Enter).is_empty());
    assert_eq!(
        app.settings.models.form.as_ref().unwrap().draft,
        Choice::Claude("opus".into())
    );
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.settings.models.form.as_ref().unwrap().draft,
        Choice::Codex("custom-42".into())
    );
    assert!(press(&mut app, KeyCode::Esc).is_empty());
    assert!(app.settings.models.form.is_none());
}

#[test]
fn saves_both_directions_and_defaults_only_once_then_reloads() {
    for (start, target) in [
        (":model codex gpt-6.1-sol", Choice::Claude("sonnet".into())),
        (":model claude opus", Choice::Codex("gpt-6.3-astra".into())),
        (":model claude haiku", Choice::Defaults),
    ] {
        let mut app = ready(start);
        app.open_models();
        let form = app.settings.models.form.as_mut().unwrap();
        form.draft = target.clone();
        form.at = form.save_at();
        let effects = press(&mut app, KeyCode::Enter);
        let [Effect::Request(Request::Models(call))] = effects.as_slice() else {
            panic!("{effects:?}")
        };
        assert_eq!(call.action, Action::Save(target));
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        assert!(press(&mut app, KeyCode::Esc).is_empty());
        let effects = app.update(Msg::Models(call.clone(), Reply::Saved(Ok(()))));
        assert!(matches!(
            effects.as_slice(),
            [Effect::Request(Request::Models(Call {
                action: Action::Read,
                ..
            }))]
        ));
        assert!(app.settings.models.form.is_none());
        assert!(matches!(app.settings.models.status, Status::Loading));
    }
}

#[test]
fn failed_saves_keep_the_draft_and_stale_answers_are_ignored() {
    let mut app = ready(":model default");
    app.open_models();
    press(&mut app, KeyCode::Enter);
    let form = app.settings.models.form.as_mut().unwrap();
    form.at = form.save_at();
    let effects = press(&mut app, KeyCode::Enter);
    let [Effect::Request(Request::Models(call))] = effects.as_slice() else {
        panic!()
    };
    app.update(Msg::Models(
        call.clone(),
        Reply::Saved(Err("disk full".into())),
    ));
    let form = app.settings.models.form.as_ref().unwrap();
    assert_eq!(form.error.as_deref(), Some("disk full"));
    assert_eq!(form.draft, Choice::Codex("gpt-6.1-sol".into()));
    assert!(!form.saving);
    let Effect::Request(Request::Models(old)) = app.load_models() else {
        panic!()
    };
    let Effect::Request(Request::Models(new)) = app.load_models() else {
        panic!()
    };
    app.update(Msg::Models(new, preview(Some(":model claude sonnet"))));
    app.update(Msg::Models(old, preview(Some(":model default"))));
    assert!(
        matches!(&app.settings.models.status, Status::Ready(Choice::Claude(model)) if model == "sonnet")
    );
}
