//! The factory's settings that forged reports, as the Settings screen
//! draws them (spec §17.2), each part with what it is and where it's
//! changed: the projects and which is the default, and the automations as
//! they're switched on this Mac, which Settings can change;
//! and what it doesn't show (the default model, budgets, each bot's model
//! and permissions) with the file that holds it. With details on, a
//! project's folder, an automation's file and the keys inside each file
//! show; an automation switched off after failing says so either way. What
//! came of `⏎` on a project or an automation stands last in its row's
//! value, so scrolling to the row shows it. The secrets and servers are
//! `view::secrets`'.

use super::{Page, Value};
use crate::tui::app::{App, Screen};
use crate::tui::automations::Said;
use crate::tui::details::Level;
use crate::tui::settings::lines::Line;
use crate::tui::view::Theme;
use crate::tui::view::automations::switch_style;
use crate::tui::view::text::tilde_home;
use forge::automations::{none_start, none_start_briefly, starts, switch};
use forge::text::clean;

/// The projects: what one is, which is the default and that another can
/// be, and with details on, each one's folder on this Mac.
pub(super) fn projects(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    let about = if app.projects_to_pick().next().is_some() {
        "The code the bots work on, each in its folder on this Mac. When a message or a card \
         names no project, bots work in the default, which you can change here."
    } else {
        "The code the bots work on, each in its folder on this Mac. When a message or a card \
         names no project, bots work in the default."
    };
    page.heading(
        t,
        "Projects",
        &[
            about,
            "/link-project <folder> links one, named after its folder; `forge project link <id> \
             <folder>` in a terminal moves it.",
        ],
    );
    let list = match &app.settings.projects {
        None => return page.say("Loading the projects…", t.muted),
        Some(Err(why)) => return page.say(&format!("× can't list them: {}", clean(why)), t.bad),
        Some(Ok(list)) => list,
    };
    if list.is_empty() {
        page.say("No project linked yet.", t.muted);
    }
    let details = app.details.level(Screen::Settings) == Level::Details;
    for p in list {
        let folder = details.then(|| tilde_home(&p.path));
        let state = match folder {
            Some(folder) if p.default => format!("default · {folder}"),
            None if p.default => "default".into(),
            folder => folder.unwrap_or_default(),
        };
        let said = app.settings.default_project.said.as_ref();
        let value: Vec<Value> = std::iter::once((state, t.muted))
            .chain(came_of(t, said, &p.id))
            .collect();
        if p.default {
            page.fixed(t, &p.id, &value);
        } else {
            page.line(t, &Line::Project(p.id.clone()), &p.id, &value);
        }
    }
    if let Line::Project(_) = line {
        let mut rows = page.said(
            "⏎ makes it the default on this Mac: the board shows its cards, and new work that \
             names no project goes to it.",
            t.muted,
        );
        rows.extend(page.said(
            "Runs already started and cards already made keep their project.",
            t.muted,
        ));
        page.under(rows);
    }
}

/// What came of `⏎` in a part, if the row named `name` is the one that
/// shows it: the last of that row's value.
fn came_of(t: &Theme, said: Option<&(String, Said)>, name: &str) -> Option<Value> {
    let (_, said) = said.filter(|(on, _)| on == name)?;
    Some(match said {
        Said::Did(note) => (note.clone(), t.muted),
        Said::Failed(why) => (format!("× {why}"), t.bad),
    })
}

/// The automations, each as it's switched on this Mac; why none starts
/// anything here, if none does.
pub(super) fn automations(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    page.heading(
        t,
        "Automations on this Mac",
        &[
            "Work that starts on its own when something happens, such as a commit to main. \
           Each is a file in the factory's automations/; switching one here changes this Mac \
           only.",
        ],
    );
    let tab = &app.automations;
    if let Some(why) = tab.unlisted() {
        page.say(&format!("× can't list them: {}", clean(why)), t.bad);
    }
    let Some(list) = &tab.list else {
        if tab.unlisted().is_none() {
            page.say("Loading the automations…", t.muted);
        }
        return;
    };
    let level = app.details.level(Screen::Settings);
    let why = match level {
        Level::Details => none_start(list),
        Level::Overview => none_start_briefly(list),
    };
    if let Some(why) = why {
        page.say(
            &format!("None starts anything here: {}.", clean(&why)),
            t.accent,
        );
    }
    if list.automations.is_empty() {
        page.say("No automations yet.", t.muted);
    }
    for a in tab.shown() {
        let style = switch_style(a.switch, t);
        let line = Line::Automation(a.name.clone());
        let value: Vec<Value> = std::iter::once((switch(a).to_string(), style))
            .chain(came_of(t, tab.switched.as_ref(), &a.name))
            .collect();
        page.line(t, &line, &a.name, &value);
    }
    let Some(a) = tab
        .shown()
        .into_iter()
        .find(|a| *line == Line::Automation(a.name.clone()))
    else {
        return;
    };
    let what = format!("{}, it starts {}.", clean(&a.when), clean(&starts(a)));
    let mut rows = page.said(&capitalized(&what), t.muted);
    if level == Level::Details {
        let file = format!("automations/{}.toml", clean(&a.name));
        rows.extend(page.said(&file, t.muted));
    }
    rows.extend(page.said(
        "The Runs screen's automations tab shows what it did.",
        t.muted,
    ));
    page.under(rows);
}

/// `text` with its first letter a capital, to open a sentence.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// What Settings doesn't show, and the file that holds it: forge.toml for
/// the default model and budgets, each bot's bot.toml for its model and
/// permissions; with details on, the keys in it. Settings can't change
/// them.
pub(super) fn files(page: &mut Page, app: &App, t: &Theme) {
    page.heading(
        t,
        "In the factory's files",
        &[
            "The rest of the factory's settings, and the file that holds each. Edit them in the \
           factory's folder; a change to permissions waits for your yes.",
        ],
    );
    let details = app.details.level(Screen::Settings) == Level::Details;
    let (factory, bot) = if details {
        (
            "[defaults] model, [budgets]",
            "[model] model, [permissions]",
        )
    } else {
        ("default model, budgets", "model, permissions")
    };
    let value = |text: String| -> [Value; 1] { [(text, t.text)] };
    page.fixed(t, "the factory", &value(format!("forge.toml · {factory}")));
    for b in &app.bots {
        let file = format!("bots/{}/bot.toml · {bot}", clean(&b.id));
        page.fixed(t, &b.id, &value(file));
    }
}
