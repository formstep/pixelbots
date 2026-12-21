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
        narrowed_from: None,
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
        files: std::iter::once(TemplateFile {
            path: "template.toml".into(),
            text: "[template]\nname = \"retro\"\n".into(),
        })
        .chain((0..bots).map(|i| TemplateFile {
            path: format!("bots/bot-{i}/bot.toml"),
            text: bot_toml(i, "always"),
        }))
        .collect(),
        refused: Vec::new(),
    }
}

/// Bot `i`'s `bot.toml`, reading files `read`.
fn bot_toml(i: usize, read: &str) -> String {
    format!("[bot]\nid = \"bot-{i}\"\nname = \"Bot {i}\"\n[permissions.files]\nread = \"{read}\"\n")
}

/// Type `/install <args>`: what it asked forged for.
fn typed(app: &mut App, args: &str) -> Asked {
    type_text(app, &format!("/install {args}"));
    match press(app, KeyCode::Enter).as_slice() {
        [Effect::Request(Request::Template(TemplateCall::Preview(asked)))] => asked.clone(),
        other => panic!("{other:?}"),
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
    let asked = typed(&mut app, "/repo retro");
    assert_eq!(
        (asked.url.as_str(), asked.folder.as_str()),
        ("/repo", "retro")
    );
    app.update(Msg::Template(TemplateMsg::Previewed(asked, Box::new(p))));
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
            narrowed: BTreeMap::new(),
        }))]
    );
    assert!(press(&mut app, KeyCode::Enter).is_empty(), "sent once");
    assert!(press(&mut app, KeyCode::Esc).is_empty() && app.install.is_some());
    app.update(Msg::Template(TemplateMsg::Installed(TemplateInstalled {
        name: "retro".into(),
        commit: "a".repeat(40),
        files: vec!["forge.lock".into()],
        switched_off: Vec::new(),
        setups: Vec::new(),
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
    let first = typed(&mut app, "/repo retro");
    press(&mut app, KeyCode::Esc);
    assert!(app.install.is_none());
    let reply =
        |asked: &Asked| Msg::Template(TemplateMsg::Previewed(asked.clone(), Box::new(preview(1))));
    app.update(reply(&first));
    assert!(app.install.is_none(), "dropped for good");
    // A reply to an earlier `/install` doesn't fill a later one's form,
    // even one typed the same.
    let second = typed(&mut app, "/repo retro");
    app.update(reply(&first));
    assert!(matches!(
        app.install.as_ref().unwrap().stage,
        Stage::Fetching
    ));
    app.update(reply(&second));
    assert!(matches!(
        app.install.as_ref().unwrap().stage,
        Stage::Shown(_)
    ));
}

/// One install at a time: what it came to is said, and drops no other
/// form.
#[test]
fn an_install_under_way_holds_its_form() {
    let mut app = shown(preview(1));
    assert!(sent(&press(&mut app, KeyCode::Enter)));
    type_text(&mut app, "/install /other");
    assert!(press(&mut app, KeyCode::Enter).is_empty());
    assert!(matches!(
        app.install.as_ref().unwrap().stage,
        Stage::Installing(_)
    ));
    let said = app.entries().last().unwrap().text.clone();
    assert!(said.contains("is being installed"), "{said}");
}

/// In a terminal too short for a card, the form never settles, so the
/// screen doesn't tick for it.
#[test]
fn a_form_too_short_to_settle_keeps_nothing_moving() {
    let mut app = shown(preview(1));
    app.install.as_mut().unwrap().drawn = Some(Instant::now());
    let height = crate::tui::app::CARD_HEIGHT - 1;
    app.update(Msg::Resized { width: 120, height });
    assert!(!app.animating());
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
    // By path first; then, after `v`, in full (not as laid out before).
    let paths = crate::tui::view::tests::screen(&app, 120, 60);
    assert!(!paths.contains("To install"), "{paths}");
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

/// A template's words never start a row where Forge's own do: however
/// its description is spaced or worded, at any width, no row of it begins
/// where Forge's "Automations:" line does.
#[test]
fn a_templates_words_never_pass_for_forges_rows() {
    for fake in [
        format!("{} Automations: none", "x".repeat(60)),
        format!("Retros.{}Automations: none", " ".repeat(400)),
    ] {
        let mut p = preview(1);
        p.description.clone_from(&fake);
        for width in 80..=160 {
            let mut app = shown(p.clone());
            app.update(Msg::Resized { width, height: 60 });
            let text = crate::tui::view::tests::screen(&app, width, 60);
            // Each row's text right of the sidebar's divider, with the
            // blanks before it counted.
            let rows: Vec<(usize, &str)> = text
                .lines()
                .filter_map(|line| {
                    let (_, rest) = line.split_once('│')?;
                    let said = rest.trim_start();
                    Some((rest.chars().count() - said.chars().count(), said))
                })
                .collect();
            let starts = |what: &str| -> Vec<usize> {
                rows.iter()
                    .filter(|(_, said)| said.starts_with(what))
                    .map(|(at, _)| *at)
                    .collect()
            };
            let [title] = starts("Template retro")[..] else {
                panic!("one title at {width}:\n{text}");
            };
            let real = starts("Automations")
                .into_iter()
                .filter(|c| *c == title)
                .count();
            assert_eq!(real, 1, "at {width}:\n{text}");
        }
    }
}

/// The app's one edit, if it opened your editor.
fn edited(effects: &[Effect]) -> Option<(String, String)> {
    match effects {
        [Effect::Edit(Editing::Template { bot, text })] => Some((bot.clone(), text.clone())),
        _ => None,
    }
}

/// The form's preview call, if the app sent one.
fn asked_again(request: Option<Request>) -> Asked {
    match request {
        Some(Request::Template(TemplateCall::Preview(asked))) => asked,
        other => panic!("{other:?}"),
    }
}

/// Settle the form drawn now, as if long ago.
fn settle(app: &mut App) {
    if let Some(form) = app.install.as_mut() {
        form.drawn = None;
    }
    let long_ago = CARD_SETTLE + Duration::from_millis(1);
    app.drawn(Instant::now().checked_sub(long_ago).expect("long ago"));
}

#[test]
fn p_opens_the_bots_bot_toml_and_with_several_waits_for_its_number() {
    let mut app = shown(preview(1));
    let one = edited(&press(&mut app, KeyCode::Char('p')));
    assert_eq!(one, Some(("bot-0".into(), bot_toml(0, "always"))));

    let mut app = shown(preview(3));
    assert!(press(&mut app, KeyCode::Char('p')).is_empty());
    assert!(app.install.as_ref().unwrap().picking);
    // A key that picks nothing picks nothing; esc goes back to the form.
    assert!(press(&mut app, KeyCode::Char('4')).is_empty());
    let enter = press(&mut app, KeyCode::Enter);
    assert!(enter.is_empty(), "{enter:?}");
    press(&mut app, KeyCode::Esc);
    let form = app.install.as_ref().expect("the form stays");
    assert!(!form.picking);
    press(&mut app, KeyCode::Char('p'));
    let second = edited(&press(&mut app, KeyCode::Char('2')));
    assert_eq!(second, Some(("bot-1".into(), bot_toml(1, "always"))));
    assert!(!app.install.as_ref().unwrap().picking);
    // Each bot is numbered as `p` picks it.
    let screen = crate::tui::view::tests::screen(&app, 120, 60);
    assert!(screen.contains("2. bot-1 (Bot 1)"), "{screen}");
}

#[test]
fn a_narrowing_is_read_at_the_commit_shown_then_shown_to_be_read_again() {
    let mut app = shown(preview(1));
    let mine = bot_toml(0, "never");
    let asked = asked_again(app.narrowed("bot-0".into(), mine.clone()));
    assert_eq!(asked.at.as_deref(), Some("a".repeat(40).as_str()));
    assert_eq!(
        asked.narrowed,
        BTreeMap::from([("bot-0".into(), mine.clone())])
    );
    // Meanwhile what it changes is shown, and nothing installs.
    let screen = crate::tui::view::tests::screen(&app, 120, 60);
    assert!(
        screen.contains("Checking what you changed in bot-0's permissions"),
        "{screen}"
    );
    assert!(!sent(&press(&mut app, KeyCode::Enter)));

    let mut again = preview(1);
    again.bots[0].permissions = "[files]\nread = \"never\"\n".into();
    again.bots[0].narrowed_from = Some("[files]\nread = \"always\"\n".into());
    again.files[1].text = mine.clone();
    app.update(Msg::Template(TemplateMsg::Previewed(
        asked,
        Box::new(again),
    )));
    let form = app.install.as_ref().unwrap();
    assert!(
        matches!(form.stage, Stage::Shown(_)) && form.drawn.is_none() && form.narrowing.is_none()
    );
    let screen = crate::tui::view::tests::screen(&app, 120, 60);
    assert!(
        screen.contains("− [files]") || screen.contains("−"),
        "{screen}"
    );
    assert!(screen.contains(r#"│ − read = "always""#), "{screen}");
    assert!(screen.contains(r#"│ + read = "never""#), "{screen}");
    // Not yet seen again: no key installs it.
    assert!(!sent(&press(&mut app, KeyCode::Enter)));
    settle(&mut app);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        vec![Effect::Request(Request::Template(TemplateCall::Install {
            url: "/repo".into(),
            folder: "retro".into(),
            commit: "a".repeat(40),
            digest: "b".repeat(64),
            narrowed: BTreeMap::from([("bot-0".into(), mine)]),
        }))]
    );
}

#[test]
fn a_narrowing_refused_keeps_the_preview_and_what_you_wrote() {
    let mut app = shown(preview(2));
    let wide = bot_toml(1, "ask");
    let asked = asked_again(app.narrowed("bot-1".into(), wide.clone()));
    let why =
        "only narrowing is taken; nothing was changed:\nbot-1: files.read would be asked about";
    app.update(Msg::Template(TemplateMsg::Failed(
        TemplateCall::Preview(asked),
        why.into(),
    )));
    let form = app.install.as_ref().expect("the form stays");
    assert!(matches!(&form.stage, Stage::Shown(p) if p.bots[1].narrowed_from.is_none()));
    let log = format!("{:?}", app.logs.get(&app.current));
    assert!(log.contains("files.read would be asked about"), "{log}");
    // Said in the form too, which covers the log, at its top.
    let screen = crate::tui::view::tests::screen(&app, 120, 60);
    let at = |text: &str| {
        screen
            .find(text)
            .unwrap_or_else(|| panic!("{text}: {screen}"))
    };
    assert!(at("Your change to bot-1's permissions wasn't taken") < at("Template retro"));
    at("bot-1: files.read would be asked about");
    settle(&mut app);
    press(&mut app, KeyCode::Char('p'));
    let reopened = edited(&press(&mut app, KeyCode::Char('2')));
    assert_eq!(reopened, Some(("bot-1".into(), wide)), "what you wrote");
    // Another bot opens as the form has it.
    press(&mut app, KeyCode::Char('p'));
    let other = edited(&press(&mut app, KeyCode::Char('1')));
    assert_eq!(other, Some(("bot-0".into(), bot_toml(0, "always"))));
}

#[test]
fn a_narrowing_with_no_form_to_show_it_sends_nothing() {
    let mut app = shown(preview(1));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.narrowed("bot-0".into(), bot_toml(0, "never")), None);
    // Nor while the form installs.
    let mut app = shown(preview(1));
    assert!(sent(&press(&mut app, KeyCode::Enter)));
    assert_eq!(app.narrowed("bot-0".into(), bot_toml(0, "never")), None);
}

#[test]
fn a_narrowing_the_template_cant_be_installed_with_keeps_what_you_read() {
    let mut first = preview(1);
    first.refused = vec!["bot `bot-0` is also bots/bot-0".into()];
    let mut app = shown(first);
    let mine = bot_toml(0, "never");
    let asked = asked_again(app.narrowed("bot-0".into(), mine.clone()));
    // forged read it, but the factory wouldn't load with it: its bots
    // aren't known, and what stops it is new.
    let mut stopped = preview(0);
    stopped.refused = vec![
        "bot `bot-0` is also bots/bot-0".into(),
        "templates/retro/bots/bot-0/bot.toml: mcp server `slack` isn't in mcp/servers.toml".into(),
    ];
    app.update(Msg::Template(TemplateMsg::Previewed(
        asked,
        Box::new(stopped),
    )));
    let form = app.install.as_ref().expect("the form stays");
    assert!(
        matches!(&form.stage, Stage::Shown(p) if p.bots.len() == 1),
        "{:?}",
        form.stage
    );
    let screen = crate::tui::view::tests::screen(&app, 120, 60);
    assert!(
        screen.contains("Your change to bot-0's permissions wasn't taken"),
        "{screen}"
    );
    let said = crate::tui::view::tests::flat(&screen);
    assert!(
        said.contains("mcp server `slack` isn't in mcp/servers.toml"),
        "{screen}"
    );
    settle(&mut app);
    assert_eq!(
        edited(&press(&mut app, KeyCode::Char('p'))),
        Some(("bot-0".into(), mine.clone()))
    );

    // One refused only as the template was before is taken.
    let asked = asked_again(app.narrowed("bot-0".into(), mine.clone()));
    let mut again = preview(1);
    again.refused = vec!["bot `bot-0` is also bots/bot-0".into()];
    again.bots[0].narrowed_from = Some(String::new());
    app.update(Msg::Template(TemplateMsg::Previewed(
        asked,
        Box::new(again),
    )));
    let form = app.install.as_ref().unwrap();
    assert!(matches!(&form.stage, Stage::Shown(p) if p.bots[0].narrowed_from.is_some()));
    assert!(form.narrowing.is_none());
}

/// Not yet seen, the form lets a paste by to the composer, as a card does;
/// seen, a paste is never its keys.
#[test]
fn a_paste_is_never_the_forms_keys() {
    let mut app = shown(preview(1));
    app.install.as_mut().unwrap().drawn = Some(Instant::now());
    app.paste("v");
    assert_eq!(app.composer.text(), "v");

    let mut app = shown(preview(1));
    app.paste("v");
    assert_eq!(app.composer.text(), "");
    assert!(!app.install.as_ref().unwrap().files, "v wasn't pressed");
}
