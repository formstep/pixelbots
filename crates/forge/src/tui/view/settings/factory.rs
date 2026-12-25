//! The factory's settings that forged reports, as the Settings screen
//! draws them (spec §17.2), each part with what it is and where it's
//! changed: the projects, and the routines as they're switched on this
//! Mac, which Settings can change;
//! and what it doesn't show (the default model, budgets, each bot's model
//! and permissions) with the file that holds it. With details on, a
//! project's folder, a routine's file and the keys inside each file
//! show; a routine switched off after failing says so either way. What
//! came of `⏎` on a routine stands last in its row's value, so scrolling
//! to the row shows it. The secrets and servers are
//! `view::secrets`'.

use super::{Page, Value};
use crate::tui::app::{App, Screen};
use crate::tui::details::Level;
use crate::tui::routines::Said;
use crate::tui::settings::lines::Line;
use crate::tui::view::Theme;
use crate::tui::view::routines::{came_of_it, switch_style};
use crate::tui::view::text::tilde_home;
use forge::routines::{RESUME, none_start, none_start_briefly, starts, switch};
use forge::text::clean;

/// The projects: what one is, which is the main one, and with details on,
/// each one's folder on this Mac. A folder that isn't here shows either way:
/// no bot can work there.
pub(super) fn projects(page: &mut Page, app: &App, t: &Theme) {
    page.heading(
        t,
        "Projects",
        &[
            "What the bots work on: each project has its board, and a folder on this Mac or \
             none. When a message or a card names no project, it goes to the main one.",
            "In a terminal, `forge project` makes and changes them, and `forge folder` says \
             where their folders are on this Mac.",
        ],
    );
    match &app.projects.asked {
        None => return page.say("Loading the projects…", t.muted),
        Some(Err(why)) => return page.say(&format!("× can't list them: {}", clean(why)), t.bad),
        Some(Ok(())) => {}
    }
    // The main one, then by name, as the board has them.
    let mut list: Vec<_> = app.projects.list.iter().collect();
    list.sort_by_key(|project| (!project.main, &project.name));
    let details = app.details.level(Screen::Settings) == Level::Details;
    for p in list {
        let (folder, style) = match (&p.folder, &p.path) {
            (Some(folder), None) => {
                let missing = format!("folder {folder} isn't linked here");
                (Some(missing), t.accent)
            }
            (_, Some(path)) => (details.then(|| tilde_home(path)), t.muted),
            (None, None) => (details.then(|| "no folder".into()), t.muted),
        };
        let facts: Vec<String> = p
            .main
            .then(|| "main".into())
            .into_iter()
            .chain(folder)
            .collect();
        page.fixed(t, &p.name, &[(facts.join(" · "), style)]);
    }
}

/// What came of `⏎` in a part, if the row named `name` is the one that
/// shows it: the last of that row's value.
fn came_of(t: &Theme, said: Option<&(String, Said)>, name: &str) -> Option<Value> {
    let (_, said) = said.filter(|(on, _)| on == name)?;
    Some(came_of_it(said, t))
}

/// The routines, each as it's switched on this Mac; why none starts
/// anything here, if none does.
pub(super) fn routines(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    page.heading(
        t,
        "Routines on this Mac",
        &[
            "Work that starts on its own when something happens, such as a commit to main. \
           Each is a file in the factory's routines/; switching one here changes this Mac \
           only.",
        ],
    );
    let tab = &app.routines;
    if let Some(why) = tab.unlisted() {
        page.say(&format!("× can't list them: {}", clean(why)), t.bad);
    }
    let Some(list) = &tab.list else {
        if tab.unlisted().is_none() {
            page.say("Loading the routines…", t.muted);
        }
        return;
    };
    let level = app.details.level(Screen::Settings);
    let why = match level {
        Level::Details => none_start(list, RESUME),
        Level::Overview => none_start_briefly(list),
    };
    if let Some(why) = why {
        page.say(
            &format!("None starts anything here: {}.", clean(&why)),
            t.accent,
        );
    }
    if list.routines.is_empty() {
        page.say("No routines yet.", t.muted);
    }
    for a in tab.shown() {
        let style = switch_style(a.switch, t);
        let line = Line::Routine(a.name.clone());
        let value: Vec<Value> = std::iter::once((switch(a).to_string(), style))
            .chain(came_of(t, tab.switched.as_ref(), &a.name))
            .collect();
        page.line(t, &line, &a.name, &value);
    }
    let Some(a) = tab
        .shown()
        .into_iter()
        .find(|a| *line == Line::Routine(a.name.clone()))
    else {
        return;
    };
    let what = format!("{}, it starts {}.", clean(&a.when), clean(&starts(a)));
    let mut rows = page.said(&capitalized(&what), t.muted);
    if level == Level::Details {
        let file = format!("routines/{}.toml", clean(&a.name));
        rows.extend(page.said(&file, t.muted));
    }
    rows.extend(page.said("The factory page shows what it did.", t.muted));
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
