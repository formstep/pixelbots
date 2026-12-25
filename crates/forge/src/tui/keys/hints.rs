//! The keys valid right now, as the footer shows them (spec §17.3):
//! exactly the keys `keys` handles for the focus you're in, arrows first.

use super::mode::KeyMode;
use super::project::{COLUMNS, ITS_CARDS, NEXT_PROJECT};
use super::stops::Stops;
use super::{board, project};
use crate::tui::app::{App, ComposerMode, Connection, Focus, Part, Screen};
use crate::tui::completion::What;
use crate::tui::dialog::{Dialog, form};
use crate::tui::factory;
use crate::tui::mentions::Stands;
use crate::tui::new_factory::{Field, Stage};
use crate::tui::overview::{Entry, Quiet};
use crate::tui::secrets::Item as SecretItem;
use crate::tui::settings::Setting;
use crate::tui::settings::lines::Line;
use crate::tui::tabs::Tab;
use crate::tui::to_card::Plan;
use crate::tui::waiting::Item;
use forge::asks::{Act, Answer};
use forge_proto::{Ask, GrantScope, RoutineSwitch, RunStatus};
use std::borrow::Cow;

/// The first hints a narrow footer leaves out, so how to move and what the
/// service does stay: the keys the empty composer names, and those that
/// only save you some typing.
const FIRST_TO_GO: [&str; 5] = ["@", "/", "!", "alt+⏎", "↑"];

/// The key that hides the prompt and shows it again. Settings has a line
/// that does it too.
const HIDES: &str = "⇧tab";

/// What `tab` does in a form. `↑/↓` get there too, so a narrow footer
/// leaves it out before the `esc` that closes the form.
const NEXT: &str = "next";
const TOP: &str = "top";
/// What `pgup/pgdn` do above a mention's card. Nothing else says that the
/// chat scrolls, so Forge's state shrinks before this goes.
const SCROLL: &str = "scroll";
/// What `o` does on a mention: the card says it too.
const ITS_MESSAGE: &str = "its message";
const ITS_CARD: &str = "its card";
/// What `tab` does on an ask in Waiting. Nothing else there names it until
/// you've picked an answer, which the card then marks.
const PICK: &str = "pick";
/// The way out of Waiting.
const BACK: (&str, &str) = ("esc", "back to the chat");
/// What `tab` does in the lead's chat while something waits on you.
const WHAT_WAITS: (&str, &str) = ("tab", "what waits");
/// How the arrows change the screen.
pub(super) const SCREENS: (&str, &str) = ("←/→", "screens");

/// When a footer too narrow for all its hints leaves one out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goes {
    /// Before Forge's state says any less than all of it.
    AtOnce,
    /// Before Forge's state shrinks to a word.
    First,
    /// Once the state has.
    Next,
    /// After those, all of these at once: an ask's card says each of its
    /// answers by its key, and some of them alone would read as all.
    OnTheCard,
    /// After those, from the footer's end.
    Last,
    /// After all of those: a key you need fast.
    NextToLast,
    /// Never while another is there: the way out.
    Stays,
}

/// When a narrow footer leaves the hint out.
pub fn goes(app: &App, hint: &Hint) -> Goes {
    let (key, does) = hint;
    let project = app.project_page().is_some();
    let beside = project && matches!(app.focus, Focus::Within | Focus::Reading);
    match (key.as_ref(), does.as_ref()) {
        (HIDES, _) => Goes::AtOnce,
        ("tab", NEXT | TOP) | ("o", ITS_MESSAGE | ITS_CARD) => Goes::First,
        ("tab", PICK) if app.card().is_some_and(|c| app.asks.picked(c.id).is_some()) => Goes::First,
        // The card's own key for it is a digit.
        ("y", _)
            if app
                .card()
                .is_some_and(|c| matches!(c.ask, Ask::Permission(_))) =>
        {
            Goes::First
        }
        ("pgup/pgdn", SCROLL) => Goes::Next,
        // On the page of all projects, which has other ways to both.
        does if [SCREENS, COLUMNS].contains(&does) && app.screen == Screen::Projects => Goes::Next,
        // Forge is off, and there's nothing to stop.
        ("^c", _) if project && app.connection == Connection::Lost => Goes::Next,
        ("^c", _) if project => Goes::NextToLast,
        ("esc", _) if project => Goes::Stays,
        ("←/→" | "v" | "o" | "b" | "space" | "tab", _) if beside => Goes::Next,
        (key, _) if FIRST_TO_GO.contains(&key) => Goes::First,
        _ if answers_on_card(app).contains(hint) => Goes::OnTheCard,
        _ => Goes::Last,
    }
}

/// A key and what it does, as the footer shows them.
pub type Hint = (Cow<'static, str>, Cow<'static, str>);

pub(super) fn fixed(pairs: &[(&'static str, &'static str)]) -> Vec<Hint> {
    pairs
        .iter()
        .map(|(k, l)| ((*k).into(), (*l).into()))
        .collect()
}

/// What hands the keys to the prompt under a page. It stands before what
/// acts on the page's selected line, so a narrow footer keeps it.
pub(in crate::tui) const ASK: (&str, &str) = ("tab", "ask");
/// The same on a card's page, where what you write stays on the card.
pub(in crate::tui) const WRITE: (&str, &str) = ("tab", "write");
/// What `^c` does while a card's work comes in: it's your yes that goes, and
/// no run stops.
pub(super) const TAKE_BACK: &str = "take back";

/// The keys valid right now, for the footer.
pub fn hints(app: &App) -> Vec<Hint> {
    let mode = app.key_mode();
    let mut keys: Vec<Hint> = match mode {
        KeyMode::AskEdit(_) => fixed(&[("⏎", "keep edit"), ("esc", "drop edit")]),
        KeyMode::Card { .. } => {
            let mut keys = match app.focus_mode() {
                // Arrows move around there: the card's own come after ⏎.
                KeyMode::Navigating(_) => fixed(&[("⏎", "pick an answer")]),
                _ => fixed(&[("↑/↓", "pick")]),
            };
            if let Some(card) = app.card() {
                let mention = app.mention_in(card);
                // What it's about is in the messages above it.
                if mention.is_some() && crate::tui::view::chat_scrolls(app) {
                    keys.extend(fixed(&[("pgup/pgdn", SCROLL)]));
                }
                if app.focus != Focus::Navigating {
                    keys.extend(giving(app, card.id));
                }
                keys.extend(answers(&card.ask));
                keys.extend(mention.and_then(|(_, stands)| showing(app, stands)));
            }
            // Beside a project's list it isn't put off: it stays there.
            let out = match app.project_page() {
                Some(_) => ITS_CARDS,
                None => ("esc", "later"),
            };
            keys.extend(fixed(&[out]));
            keys
        }
        KeyMode::Warning => warning(app),
        KeyMode::Form => form(app),
        KeyMode::NewFactory => new_factory(app),
        KeyMode::Install { settled } => install(app, settled),
        KeyMode::Launch { settled } => launch(app, settled),
        KeyMode::Completing(what) => completing(app, what),
        KeyMode::Typing(composer) => typing(app, composer),
        KeyMode::Navigating(_) if app.connection == Connection::NoFactory => no_factory(app),
        KeyMode::Navigating(screen) => navigating(app, screen),
        KeyMode::Reading => project::text_hints(app),
        KeyMode::Within(screen) | KeyMode::Entering(screen) => match screen {
            Screen::Board => board::hints(app),
            Screen::Factory => factory(app),
            Screen::Memory => memory(app),
            Screen::Settings => settings(app),
            Screen::Files => files(app),
            Screen::Waiting => waiting(app),
            Screen::Projects => projects(app),
            Screen::Chat => project::list_hints(app),
        },
    };
    if mode.switches_prompt() && app.has_prompt() {
        // Hidden, nothing on screen says what it would show.
        let does = if app.prompt_shown() {
            "hide"
        } else {
            "show prompt"
        };
        // Beside the key that writes in it, where there's one.
        let ask = keys
            .iter()
            .position(|(key, does)| [ASK, WRITE].contains(&(&**key, &**does)));
        let at = ask.map_or(keys.len(), |at| at + 1);
        keys.insert(at, (HIDES.into(), does.into()));
    }
    if app.board_says_ask() {
        keys.retain(|(key, does)| (&**key, &**does) != ASK);
    }
    if mode.commands_and_shell() {
        // The empty prompt under all projects says the first one too.
        let said = app.screen == Screen::Projects && crate::tui::view::prompt_names_commands(app);
        if !said {
            keys.extend(fixed(&[("/", "commands")]));
        }
        keys.extend(fixed(&[("!", "shell")]));
    }
    // Quitting is said where nothing else is: while moving around.
    if let KeyMode::Navigating(_) = mode {
        keys.extend(fixed(&[("^q", "quit")]));
    }
    keys
}

/// A warning's two answers.
fn warning(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if let Some(Dialog::Warning(warning)) = &app.dialog {
        keys.extend(fixed(&[("y", warning.does)]));
    }
    keys.extend(fixed(&[("any other key", "keep it")]));
    keys
}

/// A form's keys, for the line they're on.
fn form(app: &App) -> Vec<Hint> {
    let Some(Dialog::Form(form)) = &app.dialog else {
        return Vec::new();
    };
    if let form::Stage::Sent(_) = form.stage {
        return fixed(&[("esc", "close; it goes on")]);
    }
    let (enter, tab) = match &form.at {
        form::Line::Field(_) => ("next", None),
        form::Line::Choice(..) => ("pick", Some(NEXT)),
        form::Line::Send => match form.last() {
            form::Last::Does(_) => (form.says().map_or("", |says| says.key), Some(TOP)),
            form::Last::Needs(_) | form::Last::Sent(_) => ("what's missing", None),
        },
    };
    let mut keys = fixed(&[("↑/↓", "move"), ("⏎", enter)]);
    if let Some(to) = tab {
        keys.extend(fixed(&[("tab", to)]));
    }
    keys.extend(fixed(&[("esc", "close")]));
    keys
}

/// The keys of the completion list: the same four, Enter by what it
/// would do with what you've typed.
fn completing(app: &App, what: What) -> Vec<Hint> {
    let opens = app.completing.picked.is_none() && app.card_alone(app.composer.text()).is_some();
    let enter = match what {
        What::Commands | What::Arguments | What::Shell => "run",
        What::References if opens => "open the card",
        What::Mentions | What::References => "complete",
    };
    fixed(&[
        ("↑/↓", "select"),
        ("tab", "fill in"),
        ("⏎", enter),
        ("esc", "close"),
    ])
}

/// Writing in the composer.
fn typing(app: &App, mode: ComposerMode) -> Vec<Hint> {
    let beside = app.project_page().is_some();
    let out = if beside {
        ITS_CARDS.1
    } else if app.has_page_prompt() {
        "back to the page"
    } else {
        "screens"
    };
    if app.saying_whats_missing().is_some() {
        return fixed(&[("⏎", "send"), ("esc", out)]);
    }
    match mode {
        ComposerMode::Shell => fixed(&[("⏎", "run in your shell"), ("esc", out), ("^u", "clear")]),
        ComposerMode::Confirm => {
            let waits = app.composer.plan().is_some_and(Plan::only_waits);
            let enter = if waits { "send" } else { "start" };
            fixed(&[("⏎", enter), ("esc", "edit")])
        }
        _ => {
            // How to move comes second: a narrow footer keeps it.
            let enter = match app.card_alone(app.composer.text()) {
                Some(_) => "open the card",
                None => "send",
            };
            let mut keys = fixed(&[("⏎", enter), ("esc", out)]);
            if beside && app.has_overview() {
                keys.extend(fixed(&[NEXT_PROJECT]));
            }
            if app.tab_opens_waiting() {
                keys.extend(fixed(&[WHAT_WAITS]));
            }
            // Empty, the composer says itself what you could write.
            if mode != ComposerMode::Empty {
                keys.extend(fixed(&[("@", "ask a bot")]));
            }
            // Only while something goes on here for it to stop.
            if let Some(stops) = app.to_stop() {
                let does = match stops {
                    Stops::Run(_) => "stop run",
                    Stops::RollCall(_) => "stop reading",
                    Stops::ComingIn(_) => TAKE_BACK,
                };
                keys.extend(fixed(&[("^c", does)]));
            }
            if app.composer.takes_lines() {
                keys.extend(fixed(&[("alt+⏎", "new line")]));
            }
            if app.recalls() {
                keys.extend(fixed(&[("↑", "your last message")]));
            }
            keys
        }
    }
}

/// Moving around: the arrows first, then how to get back to work; under a
/// page `tab` writes.
fn navigating(app: &App, screen: Screen) -> Vec<Hint> {
    let mut keys: Vec<(&str, &str)> = vec![SCREENS];
    match screen {
        Screen::Chat => return in_a_chat(app),
        Screen::Board => keys.push(("↓", "cards")),
        Screen::Factory => keys.push(("↓", app.factory.part.name())),
        Screen::Files => keys.push(("↓", "files")),
        Screen::Settings => keys.push(("↓", "settings")),
        // They're a list, and nothing beside it to go around in.
        Screen::Projects | Screen::Waiting | Screen::Memory => {}
    }
    if app.has_page_prompt() {
        keys.push(ASK);
    }
    fixed(&keys)
}

/// Moving around from the lead's chat or a bot's: the arrows scroll. In the
/// lead's `tab` opens what waits; in a bot's `esc` goes back to where you
/// opened it, and `tab` opens its memory.
fn in_a_chat(app: &App) -> Vec<Hint> {
    let mut keys = fixed(&[SCREENS]);
    if crate::tui::view::chat_scrolls(app) {
        keys.extend(fixed(&[("↑/↓", SCROLL)]));
    }
    if app.tab() == Tab::Lead {
        if app.waiting() > 0 {
            keys.extend(fixed(&[WHAT_WAITS]));
        }
    } else {
        keys.push(("esc".into(), app.way_out_of_bot_chat()));
        if app.chat_bot().is_some() {
            keys.extend(fixed(&[("tab", "memory")]));
        }
    }
    keys.extend(fixed(&[("⏎", "or type to write")]));
    keys
}

/// On the page of all projects.
fn projects(app: &App) -> Vec<Hint> {
    let entries = app.overview_entries();
    let mut keys = Vec::new();
    if entries.len() > 1 {
        keys.push(("↑/↓", "project"));
    }
    let lit = app.overview_at().and_then(|at| entries.get(at));
    keys.extend(lit.map(|entry| match entry {
        Entry::Quiet(_) if app.overview_quiet() == Quiet::Listed => ("⏎", "fold"),
        _ => ("⏎", "open"),
    }));
    keys.extend([COLUMNS, ASK, SCREENS]);
    fixed(&keys)
}

/// On a bot's Memory tab.
fn memory(app: &App) -> Vec<Hint> {
    let order = if app.memory.least_used {
        "newest first"
    } else {
        "least used first"
    };
    let mut keys = vec![("↑/↓", "memories")];
    if app.memory.current().is_some() {
        keys.extend([("e", "edit"), ("d", "delete")]);
    }
    keys.extend([("a", "add"), ("u", order), ("tab", "chat"), ("esc", "back")]);
    fixed(&keys)
}

/// On the Settings screen: `⏎` acts on the selected line, and the footer
/// says how; `d` deletes a secret's value, disconnects a server or gives
/// a project's list the terminal's width again. `space` and `s` do as `⏎` where
/// they switch or set, unsaid. A value is typed hidden, and a width being
/// changed takes only `←`/`→`, `⏎` and `esc`. While
/// `↑`/`↓` read past the selected line, only they and `esc` are said.
fn settings(app: &App) -> Vec<Hint> {
    let page = &app.secrets;
    if page.entering.is_some() {
        return fixed(&[("⏎", "keep it"), ("esc", "cancel")]);
    }
    if app.settings.resizing.is_some() {
        return fixed(&[
            ("←/→", "narrower, wider"),
            ("⏎", "keep"),
            ("esc", "put back"),
        ]);
    }
    let mut keys = vec![("↑/↓", "setting")];
    // Without a factory there's nobody to write to.
    keys.extend(app.has_page_prompt().then_some(ASK));
    // Nothing acts on a line you've read past.
    if !crate::tui::view::settings_picked_shown(app) {
        keys.push(("esc", "screens"));
        return fixed(&keys);
    }
    let line = app.settings_line();
    match (&line, page.find(&line)) {
        (Line::Mac(Setting::Details(screen)), _) => {
            keys.push(("⏎", on_off(app.details.shows(*screen))));
        }
        (Line::Mac(Setting::Colors), _) => keys.push(("⏎", on_off(app.settings.colors))),
        (Line::Mac(Setting::Mouse), _) if app.mouse_captured => keys.push(("⏎", "give it back")),
        (Line::Mac(Setting::Mouse), _) => keys.push(("⏎", "take it")),
        (Line::Mac(Setting::Prompt), _) if app.prompt_off => keys.push(("⏎", "show it")),
        (Line::Mac(Setting::Prompt), _) => keys.push(("⏎", "hide it")),
        (Line::Mac(Setting::ListWidth), _) => {
            keys.push(("⏎", "change"));
            if app.panes.wanted.is_some() {
                keys.push(("d", "terminal's width"));
            }
        }
        (Line::Routine(name), _) => {
            let on = app.routines.shown().into_iter().find(|a| a.name == *name);
            if let Some(a) = on {
                keys.push(("⏎", on_off(a.switch == RoutineSwitch::On)));
            }
        }
        (_, Some(SecretItem::Secret(s))) if s.set => {
            keys.extend([("⏎", "replace"), ("d", "delete")]);
        }
        (_, Some(SecretItem::Secret(_))) => keys.push(("⏎", "set")),
        (_, Some(SecretItem::Server(s))) if s.connected => {
            keys.extend([("⏎", "connect again"), ("d", "disconnect")]);
        }
        (_, Some(SecretItem::Server(_))) => keys.push(("⏎", "connect")),
        _ => {}
    }
    keys.push(("esc", "screens"));
    fixed(&keys)
}

/// `/install`'s form: `esc` drops it until it's sent; once it has settled,
/// the arrows read it, `v` shows each file in full or by path, and `⏎`
/// installs once it's been read to its end and nothing in it is refused.
fn install(app: &App, settled: bool) -> Vec<Hint> {
    use crate::tui::install::Stage;
    let Some(form) = app.install_form() else {
        return Vec::new();
    };
    if matches!(form.stage, Stage::Installing(_)) {
        return Vec::new();
    }
    if !settled {
        return fixed(&[("esc", "cancel")]);
    }
    if form.picking {
        let keys = format!("1–{}", app.narrowable());
        return vec![
            (keys.into(), "whose permissions to narrow".into()),
            ("esc".into(), "back".into()),
        ];
    }
    let mut keys = Vec::new();
    let (rows, room) = crate::tui::view::install_window(app);
    if rows > room {
        keys.push(("↑/↓", "read"));
    }
    keys.push((
        "v",
        if form.files {
            "paths only"
        } else {
            "every file in full"
        },
    ));
    match app.narrowable() {
        0 => {}
        1 => keys.push(("p", "narrow its permissions")),
        _ => keys.push(("p", "narrow a bot's permissions")),
    }
    if app.installable() {
        keys.push(("⏎", "install"));
    }
    keys.push(("esc", "cancel"));
    fixed(&keys)
}

/// Around the screens with no factory: the chat asks for one, Settings has
/// the app's own look, and the others have nothing to step into.
fn no_factory(app: &App) -> Vec<Hint> {
    let mut keys = vec![("←/→", "screens")];
    match app.screen {
        Screen::Chat => keys.push(("⏎", "make a factory")),
        Screen::Settings => keys.push(("↓", "settings")),
        _ => {}
    }
    fixed(&keys)
}

/// The folders of the first factory: `⏎` goes from one to the next, and
/// from the last has it made.
fn new_factory(app: &App) -> Vec<Hint> {
    let Some(form) = app.new_factory_form() else {
        return Vec::new();
    };
    let [enter, other] = match (form.stage, form.field) {
        (Stage::Making | Stage::Made, _) => return fixed(&[("esc", "screens")]),
        (Stage::Asking, Field::Project) => [("⏎", "next"), ("tab", "the factory")],
        (Stage::Asking, Field::Factory) => [("⏎", "make the factory"), ("tab", "your code")],
    };
    fixed(&[enter, other, ("esc", "screens")])
}

/// First launch's form: `y`/`n` to its question, your answer, then the
/// list's keys once it has settled; `esc` leaves it until it's sent.
fn launch(app: &App, settled: bool) -> Vec<Hint> {
    use crate::tui::first_launch::Step;
    let Some(form) = app.launch_form() else {
        return Vec::new();
    };
    let keys: Vec<(&str, String)> = match form.step {
        Step::Adding => return Vec::new(),
        Step::Answering => vec![("⏎", "send".into()), ("esc", "later".into())],
        _ if !settled => vec![("esc", "later".into())],
        Step::Asking => {
            let mut keys = vec![("↑/↓", "pick".into())];
            keys.extend(form.picked.map(|_| ("⏎", "give it".into())));
            keys.extend([
                ("y", "read it".into()),
                ("n", "don't".into()),
                ("/install", "use a template".into()),
                ("esc", "later".into()),
            ]);
            keys
        }
        Step::Picking => {
            let mut keys = vec![
                ("↑/↓", "bots".into()),
                ("space", "tick".into()),
                ("p", "permissions".into()),
            ];
            if form.held().is_none() {
                let n = form.ticked().count();
                let bots = if n == 1 { "bot" } else { "bots" };
                keys.push(("⏎", format!("add {n} {bots}")));
            }
            keys.push(("/install", "use a template".into()));
            keys.push(("esc", "later".into()));
            keys
        }
        Step::Opening | Step::Reading | Step::Suggesting => vec![("esc", "later".into())],
    };
    keys.into_iter()
        .map(|(k, w)| (k.into(), w.into()))
        .collect()
}

/// In the Files screen's list: `space` pins the selected file or takes its
/// pin off; `t` groups by folder or by what files are.
fn files(app: &App) -> Vec<Hint> {
    if app.files.current().is_none() {
        return fixed(&[ASK, ("esc", "screens")]);
    }
    let mut keys = vec![("↑/↓", "files"), ASK];
    match app.files.current() {
        Some(a) if a.pinned => keys.push(("space", "unpin")),
        Some(_) => keys.push(("space", "pin")),
        None => {}
    }
    if app.files.text().is_some_and(Result::is_ok) {
        keys.push(("pgup/pgdn", "read"));
    }
    let group = if app.files.folders {
        "by what"
    } else {
        "by folder"
    };
    keys.extend([("t", group), ("esc", "screens")]);
    fixed(&keys)
}

/// What a key does to what's switched `on`, or off.
fn on_off(on: bool) -> &'static str {
    if on { "switch off" } else { "switch on" }
}

/// In one of the factory page's lists: what `⏎` opens, and a routine's keys
/// or a run's.
fn list(app: &App) -> Vec<Hint> {
    let item = app.factory_item();
    let mut keys = vec![("↑/↓", "pick")];
    let run = app.run_of_item();
    let opens = match &item {
        None => None,
        Some(factory::Item::Page(part)) => Some(part.name()),
        Some(_) if !crate::tui::view::beside(app) && !app.factory.open => Some("open"),
        Some(factory::Item::Run(_)) => run.map(|_| "all steps"),
        Some(_) => run.map(|_| "newest run"),
    };
    keys.extend(opens.map(|what| ("⏎", what)));
    let page = app.factory.part != Part::Overview;
    if app.factory.open {
        // The way back stays in a narrow footer, which it's drawn in.
        keys.push(("esc", "list"));
    }
    // The row that says how much is cut names these too.
    if crate::tui::view::factory_reading(app).is_some_and(|r| !r.fits()) {
        keys.push(("pgup/pgdn", "read"));
    }
    keys.push(ASK);
    if let Some(factory::Item::Routine(name)) = &item
        && let Some(picked) = app.routines.named(name)
    {
        keys.push(("space", on_off(picked.switch == RoutineSwitch::On)));
        keys.push(("r", "run now"));
    }
    if app.selected_run().is_some_and(|run| run.status.is_active()) {
        keys.push(("^c", "stop"));
    }
    if app.can_pause() {
        keys.push(("p", "pause all"));
    }
    if !app.factory.open {
        keys.push(("esc", if page { "factory" } else { "screens" }));
    }
    fixed(&keys)
}

/// On the factory page, or on the runs or the log that it opens.
fn factory(app: &App) -> Vec<Hint> {
    fixed(match app.factory.part {
        Part::Overview | Part::Bots | Part::Routines | Part::Connections => return list(app),
        Part::Log if app.log.typing.is_some() => &[("⏎", "search"), ("esc", "cancel")],
        Part::Log => {
            let esc = if app.log.search.is_empty() {
                "factory"
            } else {
                "clear search"
            };
            return fixed(&[("↑/↓", "move"), ASK, ("f", "find"), ("esc", esc)]);
        }
        Part::Runs => {
            let mut keys = vec![("↑/↓", "run")];
            // Where the move keys stay in a narrow footer.
            if crate::tui::view::steps_scroll(app) {
                keys.push(("pgup/pgdn", "steps"));
            }
            keys.push(ASK);
            match app.selected_run().map(|run| run.status) {
                Some(RunStatus::Interrupted) => {
                    keys.extend([("r", "resume"), ("d", "discard")]);
                }
                Some(status) if status.is_active() => keys.push(("^c", "stop")),
                _ => {}
            }
            keys.push(("esc", app.factory.back.name()));
            return fixed(&keys);
        }
    })
}

/// Among Waiting's items: how to move, the selected one's keys, then how to
/// leave.
fn waiting(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if app.waiting() > 1 {
        keys.extend(fixed(&[("↑/↓", "item")]));
    }
    keys.extend(waiting_item(app));
    keys.extend(fixed(&[BACK]));
    keys
}

/// The keys of the item Waiting has selected: an ask's answers, from its
/// card, or an interrupted run's resume and discard, and where it arose.
fn waiting_item(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    match (app.waiting_selected(), app.card()) {
        (Some(Item::Run(_)), _) => keys.extend(fixed(&[("r", "resume"), ("d", "discard")])),
        (Some(Item::Starting(_)), _) => keys.extend(fixed(&[("^c", "stop it")])),
        // A command is edited where it was asked, not here.
        (Some(Item::Ask(_)), Some(card)) => {
            keys.extend(fixed(&[("tab", PICK)]));
            keys.extend(giving(app, card.id));
            keys.extend(
                answers(&card.ask)
                    .into_iter()
                    .filter(|(k, _)| k != "e" || !matches!(card.ask, Ask::Permission(_))),
            );
        }
        _ => {}
    }
    let selected = app.waiting_selected();
    let mention = match selected {
        Some(Item::Ask(id)) => app.asks.get(id).and_then(|ask| app.mention_in(ask)),
        _ => None,
    };
    match mention {
        Some((_, stands)) => keys.extend(showing(app, stands)),
        None => keys.extend(selected.map(|item| {
            let card = app.arose_in(item).and_then(forge::text::card_of);
            let shows = card.map_or("open where it arose", |_| ITS_CARD);
            ("o".into(), shows.into())
        })),
    }
    keys
}

/// `o` on a mention: its message, or the card its comment is on. There's no
/// such key where Forge doesn't know which that is, or the message's first
/// row is in view above the card.
fn showing(app: &App, stands: Stands<'_>) -> Option<Hint> {
    let shows = match stands {
        Stands::OnCard(_) => ITS_CARD,
        _ => ITS_MESSAGE,
    };
    let hint = ("o".into(), shows.into());
    app.shows_more_of(stands).then_some(hint)
}

/// `⏎`, once you've picked an answer in ask `id`'s card: the card shows
/// which.
fn giving(app: &App, id: u64) -> Vec<Hint> {
    match app.asks.picked(id) {
        Some(_) => fixed(&[("⏎", "give it")]),
        None => Vec::new(),
    }
}

/// The answers the ask on screen shows by their keys.
fn answers_on_card(app: &App) -> Vec<Hint> {
    app.card()
        .map(|card| answers(&card.ask))
        .unwrap_or_default()
}

/// The answers an ask takes (see [`forge::asks::answers`]), each by its
/// key. A footer has room for one hint for a permission ask's allows when
/// some keep a rule: `1–4 allow`, then `y` for the one recommended, for
/// this run; the card says each.
///
/// Whether a card is done is said in short too: its card names every bot and
/// card a yes starts.
fn answers(ask: &Ask) -> Vec<Hint> {
    if let Ask::Done(done) = ask {
        let again = done.missed.as_ref().is_some_and(|missed| missed.again);
        let [yes, no] = if again {
            ["try again", "not yet"]
        } else {
            ["done", "not done"]
        };
        let short = |a: Answer| match a.act {
            Act::SayWhatsMissing => ("n".into(), no.into()),
            _ => ("y".into(), yes.into()),
        };
        return forge::asks::answers(ask).into_iter().map(short).collect();
    }
    let offered: Vec<Answer> = forge::asks::answers(ask)
        .into_iter()
        .filter(Answer::offered)
        .collect();
    let keeps = offered
        .iter()
        .any(|a| a.act == Act::Answer(GrantScope::Run));
    let allows = offered.iter().filter(|a| a.key().is_ascii_digit()).count();
    let mut keys = Vec::new();
    for a in offered {
        let hint: Hint = match a.act {
            Act::Answer(GrantScope::Once) if keeps => {
                (format!("1–{allows}").into(), "allow".into())
            }
            Act::Answer(GrantScope::Run) => ("y".into(), a.label),
            Act::Answer(GrantScope::Mac | GrantScope::Team) => continue,
            _ => (a.key().to_string().into(), a.label),
        };
        keys.push(hint);
    }
    keys
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{Focus, Msg, Part};
    use crate::tui::keys::tests::{hint_line, run, with_bots};
    use forge_proto::RunStatus;

    #[test]
    fn stopping_a_run_is_offered_only_while_one_runs_here() {
        let mut app = with_bots();
        assert!(!hint_line(&app).contains("^c"), "{}", hint_line(&app));
        app.update(Msg::Runs(vec![run(1, "ops", RunStatus::Running)]));
        assert!(!hint_line(&app).contains("^c"), "it runs elsewhere");
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Running)]));
        assert!(
            hint_line(&app).ends_with("^c stop run · ⇧tab hide"),
            "{}",
            hint_line(&app)
        );
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
        assert!(!hint_line(&app).contains("^c"), "it ended");
    }

    /// Empty, the composer names `@`, `/` and `!` itself, and what you've
    /// written can only take an `@` more.
    #[test]
    fn the_footer_doesnt_repeat_what_the_composer_says() {
        use crate::tui::keys::tests::type_text;
        let mut app = with_bots();
        assert_eq!(hint_line(&app), "⏎ send · esc screens · ⇧tab hide");
        type_text(&mut app, "look at this");
        let keys = "⏎ send · esc screens · @ ask a bot · alt+⏎ new line · ⇧tab hide";
        assert_eq!(hint_line(&app), keys);
    }

    #[test]
    fn esc_leads_from_a_projects_chat_to_its_cards_and_on_to_all_projects_where_there_are_more() {
        use crate::tui::overview::tests::in_a_project;
        let mut only = with_bots();
        only.open("shop");
        let writing = "⏎ send · esc its cards · ⇧tab hide";
        assert_eq!(hint_line(&only), writing);
        let next = "⏎ send · esc its cards · ^j/^k next project · ⇧tab hide";
        assert_eq!(hint_line(&in_a_project(Focus::Typing)), next);
        only.focus = Focus::Within;
        assert!(!hint_line(&only).contains("esc"), "{}", hint_line(&only));
        let several = hint_line(&in_a_project(Focus::Within));
        assert!(several.contains("esc projects"), "{several}");
    }

    #[test]
    fn a_run_offers_only_the_keys_its_state_takes() {
        let mut app = with_bots();
        app.open_part(Part::Runs);
        let interrupted = "r resume · d discard · ";
        for (status, keys) in [
            (RunStatus::Interrupted, interrupted),
            (RunStatus::Running, "^c stop · "),
            (RunStatus::Waiting, "^c stop · "),
            (RunStatus::Completed, ""),
            (RunStatus::Failed, ""),
        ] {
            app.update(Msg::Runs(vec![run(1, "all", status)]));
            let all = format!(
                "↑/↓ run · tab ask · ⇧tab hide · {keys}esc factory · \
                 / commands · ! shell"
            );
            assert_eq!(hint_line(&app), all, "{status:?}");
        }
    }

    #[test]
    fn enter_says_it_opens_the_card_when_a_card_is_all_you_wrote() {
        use crate::tui::board::BoardMsg;
        use crate::tui::board::tests::shop_board;
        use crate::tui::keys::tests::type_text;

        let mut app = with_bots();
        app.update(Msg::Board(BoardMsg::Loaded(shop_board())));
        type_text(&mut app, "#6");
        assert!(
            hint_line(&app).contains("⏎ complete"),
            "{}",
            hint_line(&app)
        );
        type_text(&mut app, "1");
        assert!(app.completion().is_some(), "the list still says which card");
        assert!(
            hint_line(&app).contains("⏎ open the card"),
            "{}",
            hint_line(&app)
        );
        type_text(&mut app, " ");
        assert!(
            hint_line(&app).starts_with("⏎ open the card"),
            "{}",
            hint_line(&app)
        );
        type_text(&mut app, "is late");
        assert!(hint_line(&app).starts_with("⏎ send"), "{}", hint_line(&app));
    }
}
