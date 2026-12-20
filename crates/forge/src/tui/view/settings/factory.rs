//! The factory's settings that forged reports, as the Settings screen
//! draws them (spec §17.2), read only, each part with where to change it:
//! the projects and their folders, the automations as they're switched on
//! this Mac, and what Settings doesn't show (the default model, budgets,
//! each bot's model and permissions) with the file that says it. With
//! details off a project's folder and an automation's file fold away;
//! an automation switched off after failing never does. The secrets and
//! servers are `view::secrets`'.

use super::{Page, UNDER, marked, said};
use crate::tui::app::{App, Screen};
use crate::tui::automations::Said;
use crate::tui::details::Level;
use crate::tui::settings::lines::Line;
use crate::tui::view::Theme;
use crate::tui::view::text::tilde_home;
use forge::automations::{none_start, none_start_briefly, starts, switch};
use forge::text::clean;
use forge_proto::AutomationSwitch;

/// The projects: which one interactive runs work in, and with details on,
/// each one's folder on this Mac.
pub(super) fn projects(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    page.heading(
        t,
        "Projects",
        "The code bots work on, in its folder on this Mac; `forge project link <id> <folder>` \
         links one or moves it.",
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
        let picked = *line == Line::Project(p.id.clone());
        let folder = details.then(|| tilde_home(&p.path));
        let state = match (p.default, folder) {
            (true, Some(folder)) => format!("default · {folder}"),
            (true, None) => "default".into(),
            (false, Some(folder)) => folder,
            (false, None) => String::new(),
        };
        page.line(
            marked(t, &p.id, &state, t.muted, picked, page.width()),
            picked,
        );
    }
    let picked = list.iter().find(|p| *line == Line::Project(p.id.clone()));
    if picked.is_some_and(|p| p.default) {
        let what = "Interactive runs work here unless a card or a message names another.";
        page.under(said(what, UNDER, page.width(), t.muted));
    }
}

/// The automations, each as it's switched on this Mac; why none starts
/// anything here, if none does.
pub(super) fn automations(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    page.heading(
        t,
        "Automations on this Mac",
        "Each is a file in the factory's automations/; space switches the selected one on or \
         off on this Mac only.",
    );
    let tab = &app.automations;
    if let Some(why) = tab.unlisted() {
        page.say(&format!("× can't list them: {}", clean(why)), t.bad);
    }
    match tab.said() {
        Some(Said::Did(note)) => page.say(&clean(note), t.muted),
        Some(Said::Failed(why)) => page.say(&format!("× {}", clean(why)), t.bad),
        None => {}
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
        let picked = *line == Line::Automation(a.name.clone());
        let style = match a.switch {
            AutomationSwitch::On => t.good,
            AutomationSwitch::Off => t.muted,
            AutomationSwitch::Tripped => t.bad,
        };
        page.line(
            marked(t, &a.name, switch(a), style, picked, page.width()),
            picked,
        );
    }
    let Some(a) = tab
        .shown()
        .into_iter()
        .find(|a| *line == Line::Automation(a.name.clone()))
    else {
        return;
    };
    let width = page.width();
    let mut rows = said(
        &format!("{}, it starts {}.", clean(&a.when), clean(&starts(a))),
        UNDER,
        width,
        t.text,
    );
    if level == Level::Details {
        let file = format!("automations/{}.toml", clean(&a.name));
        rows.extend(said(&file, UNDER, width, t.muted));
    }
    rows.extend(said(
        "The Runs screen's automations tab shows what it did.",
        UNDER,
        width,
        t.muted,
    ));
    page.under(rows);
}

/// What Settings doesn't show, and the file to open for it: forge.toml
/// for the default model and budgets, each bot's bot.toml for its model
/// and permissions.
pub(super) fn files(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    page.heading(
        t,
        "In the factory's files",
        "Not shown here: open the file in the factory's folder to read or change them.",
    );
    let width = page.width();
    let picked = *line == Line::Defaults;
    page.line(
        marked(
            t,
            "the default model and budgets",
            "forge.toml",
            t.text,
            picked,
            width,
        ),
        picked,
    );
    for b in &app.bots {
        let picked = *line == Line::Bot(b.id.clone());
        let name = format!("{}'s model and permissions", b.id);
        let file = format!("bots/{}/bot.toml", b.id);
        page.line(marked(t, &name, &file, t.text, picked, width), picked);
    }
    if app.details.level(Screen::Settings) == Level::Overview {
        return;
    }
    // With details on, where in the file.
    let said_of = match line {
        Line::Defaults => "forge.toml: [defaults] model, and [budgets]".to_string(),
        Line::Bot(id) => format!(
            "bots/{id}/bot.toml: [model] model (forge.toml's [defaults] model if it names \
             none) and [permissions]",
            id = clean(id)
        ),
        _ => return,
    };
    page.under(said(&said_of, UNDER, width, t.muted));
}
