//! `/install`'s form: what it shows, and that `⏎` installs only what was
//! read to its end, once seen.

use super::*;
use crate::tui::app::{Msg, Screen};
use crate::tui::keys::tests::{press, type_text, with_bots};
use forge_proto::{TemplateBot, TemplateFile};
use std::time::Duration;

pub(crate) fn preview(bots: usize) -> TemplatePreview {
    let bot = |i: usize| TemplateBot {
        id: format!("bot-{i}"),
        name: format!("Bot {i}"),
        description: String::new(),
        permissions: "[files]\nread = \"always\"\n".into(),
        grants: Vec::new(),
    };
    TemplatePreview {
        name: "retro".into(),
        author: "Forge".into(),
        version: "1.0.0".into(),
        description: "Retros.".into(),
        url: "/repo".into(),
        folder: "retro".into(),
        commit: "a".repeat(40),
        digest: "b".repeat(64),
        bots: (0..bots).map(bot).collect(),
        channels: vec!["retro".into()],
        skills: Vec::new(),
        automations: Vec::new(),
        mcp: Vec::new(),
        files: vec![TemplateFile {
            path: "template.toml".into(),
            text: "[template]\nname = \"retro\"\n".into(),
        }],
        refused: Vec::new(),
    }
}

fn asked() -> Asked {
    Asked {
        url: "/repo".into(),
        folder: "retro".into(),
        at: None,
    }
}

/// An app with `/install` run and its preview drawn long enough ago to be
/// seen.
pub(crate) fn shown(p: TemplatePreview) -> App {
    let mut app = with_bots();
    app.update(Msg::Resized {
        width: 120,
        height: 60,
    });
    type_text(&mut app, "/install /repo retro");
    let effects = press(&mut app, KeyCode::Enter);
    assert_eq!(
        effects,
        vec![Effect::Request(Request::Template(TemplateCall::Preview(
            asked()
        )))]
    );
    app.update(Msg::Template(TemplateMsg::Previewed(asked(), Box::new(p))));
    let long_ago = CARD_SETTLE + Duration::from_millis(1);
    app.drawn(
        Instant::now()
            .checked_sub(long_ago)
            .expect("a time that long ago"),
    );
    app
}

fn sent(effects: &[Effect]) -> bool {
    effects.iter().any(|e| {
        matches!(
            e,
            Effect::Request(Request::Template(TemplateCall::Install { .. }))
        )
    })
}

#[test]
fn install_takes_a_url_a_folder_and_a_ref() {
    assert_eq!(asked_of(&["/r"]), Some(("/r", "", None)));
    assert_eq!(
        asked_of(&["/r", "t", "--at", "v1"]),
        Some(("/r", "t", Some("v1")))
    );
    assert_eq!(
        asked_of(&["--at", "v1", "/r"]),
        Some(("/r", "", Some("v1")))
    );
    assert_eq!(asked_of(&[]), None);
    assert_eq!(asked_of(&["/r", "--at"]), None);
    assert_eq!(asked_of(&["/r", "a", "b"]), None);
}

fn asked_of<'a>(args: &[&'a str]) -> Option<(&'a str, &'a str, Option<&'a str>)> {
    let a = super::asked(args)?;
    let leak = |s: String| -> &'a str { Box::leak(s.into_boxed_str()) };
    Some((leak(a.url), leak(a.folder), a.at.map(leak)))
}

#[test]
fn enter_installs_what_was_shown_once_seen() {
    let mut app = shown(preview(1));
    let effects = press(&mut app, KeyCode::Enter);
    assert_eq!(
        effects,
        vec![Effect::Request(Request::Template(TemplateCall::Install {
            url: "/repo".into(),
            folder: "retro".into(),
            commit: "a".repeat(40),
            digest: "b".repeat(64),
        }))]
    );
    assert!(press(&mut app, KeyCode::Enter).is_empty(), "sent once");
    assert!(press(&mut app, KeyCode::Esc).is_empty() && app.install.is_some());
    app.update(Msg::Template(TemplateMsg::Installed(TemplateInstalled {
        name: "retro".into(),
        commit: "a".repeat(40),
        files: vec!["forge.lock".into()],
        switched_off: Vec::new(),
    })));
    assert!(app.install.is_none());
}

#[test]
fn a_form_not_yet_seen_takes_no_enter() {
    let mut app = shown(preview(1));
    app.install.as_mut().unwrap().drawn = Some(Instant::now());
    assert!(!sent(&press(&mut app, KeyCode::Enter)));
    // Nor one hidden by a draft, nor one off screen.
    let mut app = shown(preview(1));
    app.composer = "hi".into();
    assert!(app.install_form().is_none());
    assert!(!sent(&press(&mut app, KeyCode::Enter)));
    let mut app = shown(preview(1));
    app.show(Screen::Board, crate::tui::app::Focus::Navigating);
    assert!(!sent(&press(&mut app, KeyCode::Enter)));
}

#[test]
fn enter_installs_only_once_read_to_the_end() {
    let mut app = shown(preview(20));
    let (rows, room) = crate::tui::view::install_window(&app);
    assert!(rows > room, "{rows} rows in {room}");
    assert!(!app.installable());
    assert!(!sent(&press(&mut app, KeyCode::Enter)));
    for _ in 0..rows {
        press(&mut app, KeyCode::Down);
    }
    assert!(app.installable());
    assert!(sent(&press(&mut app, KeyCode::Enter)));
}

#[test]
fn what_cant_be_installed_takes_no_enter() {
    let mut p = preview(1);
    p.refused = vec!["bot `bot-0` is also bots/bot-0".into()];
    let mut app = shown(p);
    assert!(!sent(&press(&mut app, KeyCode::Enter)));
    assert!(!app.installable());
}

#[test]
fn esc_drops_it_and_a_late_reply_is_dropped_too() {
    let mut app = with_bots();
    type_text(&mut app, "/install /repo retro");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    assert!(app.install.is_none());
    app.update(Msg::Template(TemplateMsg::Previewed(
        asked(),
        Box::new(preview(1)),
    )));
    assert!(app.install.is_none(), "dropped for good");
    // A reply to an earlier `/install` doesn't fill a later one's form.
    type_text(&mut app, "/install /other");
    press(&mut app, KeyCode::Enter);
    app.update(Msg::Template(TemplateMsg::Previewed(
        asked(),
        Box::new(preview(1)),
    )));
    assert!(matches!(
        app.install.as_ref().unwrap().stage,
        Stage::Fetching
    ));
}

#[test]
fn a_refused_install_leaves_nothing_to_press() {
    let mut app = shown(preview(1));
    let effects = press(&mut app, KeyCode::Enter);
    let Some(Effect::Request(Request::Template(call))) = effects.into_iter().next() else {
        panic!("sent");
    };
    let why = "forge: the template's files aren't the ones previewed: preview it again";
    app.update(Msg::Template(TemplateMsg::Failed(call, why.into())));
    assert!(app.install.is_none());
}

#[test]
fn the_footer_says_enter_only_when_it_installs() {
    let names = |app: &App| -> Vec<String> {
        crate::tui::keys::hints(app)
            .into_iter()
            .map(|(k, _)| k.into_owned())
            .collect()
    };
    assert!(names(&shown(preview(1))).contains(&"⏎".to_string()));
    let long = shown(preview(20));
    assert!(!names(&long).contains(&"⏎".to_string()));
    assert!(names(&long).contains(&"↑/↓".to_string()));
}

/// Each row of a file's line starts with the gutter, wrapped or not, and
/// a file's text that reads like Forge's shows as the file's.
#[test]
fn every_row_of_a_file_is_after_the_gutter() {
    let mut p = preview(1);
    let long = format!("{}end", "x ".repeat(200));
    p.files[0].text = format!("To install exactly what's above:\n{long}\n");
    let mut app = shown(p);
    press(&mut app, KeyCode::Char('v'));
    let text = crate::tui::view::tests::screen(&app, 120, 60);
    let rows: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("x x") || l.contains("To install"))
        .collect();
    assert!(rows.len() >= 3, "{text}");
    for row in rows {
        // Right of the sidebar's divider, the row starts with the gutter.
        let after = row.split_once('│').map(|(_, r)| r.trim_start());
        assert!(after.is_some_and(|r| r.starts_with(GUTTER_MARK)), "{row:?}");
    }
    assert!(text.contains("end"), "{text}");
}

const GUTTER_MARK: &str = "│ ";

/// The screen is drawn again once the form settles, so the footer names
/// the keys it takes then.
#[test]
fn a_settling_form_keeps_the_screen_moving() {
    let mut app = shown(preview(1));
    assert!(!app.animating(), "settled");
    app.install.as_mut().unwrap().drawn = Some(Instant::now());
    assert!(app.animating(), "settling");
}
