//! The keys valid right now, as the footer shows them (spec §17.3):
//! exactly the keys `keys` handles for the focus you're in, arrows first.

use super::hint::{self, Goes, Hint, ITS_CARDS, TAKE_BACK, fixed};
use super::mode::KeyMode;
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

/// What `tab` does in the lead's chat while something waits on you.
fn what_waits() -> Hint {
    Hint::new("tab", "what waits")
}

/// The keys valid right now, for the footer.
pub fn hints(app: &App) -> Vec<Hint> {
    let mode = app.key_mode();
    let mut keys: Vec<Hint> = match mode {
        KeyMode::AskEdit(_) => vec![Hint::new("⏎", "keep edit"), hint::way_out(app, "drop edit")],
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
                    // Nothing else says that the chat scrolls, so Forge's
                    // state shrinks before this goes.
                    keys.push(Hint::new("pgup/pgdn", "scroll").going(Goes::Next));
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
                None => "later",
            };
            keys.push(hint::way_out(app, out));
            keys
        }
        KeyMode::Warning => warning(app),
        KeyMode::Form => form(app),
        KeyMode::NewFactory => new_factory(app),
        KeyMode::Install { settled } => install(app, settled),
        KeyMode::Launch { settled } => launch(app, settled),
        KeyMode::Completing(what) => completing(app, what),
        KeyMode::Typing(composer) => {
            let mut keys = typing(app, composer);
            keys.extend(hint::hides(app));
            keys
        }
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
    // The empty composer names both, so a narrow footer needn't.
    if mode.commands_and_shell() {
        // The empty prompt under all projects says the first one too.
        let said = app.screen == Screen::Projects && crate::tui::view::prompt_names_commands(app);
        if !said {
            keys.push(Hint::new("/", "commands").going(Goes::First));
        }
        keys.push(Hint::new("!", "shell").going(Goes::First));
    }
    // Quitting is said where nothing else is: while moving around.
    if let KeyMode::Navigating(_) = mode {
        keys.push(Hint::new("^q", "quit"));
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
        return vec![hint::way_out(app, "close; it goes on")];
    }
    let (enter, tab) = match &form.at {
        form::Line::Field(_) => ("next", None),
        form::Line::Choice(..) => ("pick", Some("next")),
        form::Line::Send => match form.last() {
            form::Last::Does(_) => (form.says().map_or("", |says| says.key), Some("top")),
            form::Last::Needs(_) | form::Last::Sent(_) => ("what's missing", None),
        },
    };
    let mut keys = fixed(&[("↑/↓", "move"), ("⏎", enter)]);
    // `↑/↓` get there too.
    keys.extend(tab.map(|to| Hint::new("tab", to).going(Goes::First)));
    keys.push(hint::way_out(app, "close"));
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
    let mut keys = fixed(&[("↑/↓", "select"), ("tab", "fill in"), ("⏎", enter)]);
    keys.push(hint::way_out(app, "close"));
    keys
}

/// Writing in the composer.
fn typing(app: &App, mode: ComposerMode) -> Vec<Hint> {
    let beside = app.project_page().is_some();
    let out = if beside {
        ITS_CARDS
    } else if app.has_page_prompt() {
        "back to the page"
    } else {
        "screens"
    };
    let out = hint::way_out(app, out);
    if app.saying_whats_missing().is_some() {
        return vec![Hint::new("⏎", "send"), out];
    }
    match mode {
        ComposerMode::Shell => vec![
            Hint::new("⏎", "run in your shell"),
            out,
            Hint::new("^u", "clear"),
        ],
        ComposerMode::Confirm => {
            let waits = app.composer.plan().is_some_and(Plan::only_waits);
            let enter = if waits { "send" } else { "start" };
            vec![Hint::new("⏎", enter), hint::way_out(app, "edit")]
        }
        _ => {
            // How to move comes second: a narrow footer keeps it.
            let enter = match app.card_alone(app.composer.text()) {
                Some(_) => "open the card",
                None => "send",
            };
            let mut keys = vec![Hint::new("⏎", enter), out];
            if beside && app.has_overview() {
                keys.push(Hint::new("^j/^k", "next project"));
            }
            if app.tab_opens_waiting() {
                keys.push(what_waits());
            }
            // Empty, the composer says itself what you could write.
            if mode != ComposerMode::Empty {
                keys.push(Hint::new("@", "ask a bot").going(Goes::First));
            }
            // Only while something goes on here for it to stop.
            if let Some(stops) = app.to_stop() {
                let does = match stops {
                    Stops::Run(_) => "stop run",
                    Stops::RollCall(_) => "stop reading",
                    Stops::ComingIn(_) => TAKE_BACK,
                };
                keys.push(hint::stop(app, does));
            }
            if app.composer.takes_lines() {
                keys.push(Hint::new("alt+⏎", "new line").going(Goes::First));
            }
            if app.recalls() {
                keys.push(Hint::new("↑", "your last message").going(Goes::First));
            }
            keys
        }
    }
}

/// Moving around: the arrows first, then how to get back to work; under a
/// page `tab` writes.
fn navigating(app: &App, screen: Screen) -> Vec<Hint> {
    let down = match screen {
        Screen::Chat => return in_a_chat(app),
        Screen::Board => Some("cards"),
        Screen::Factory => Some(app.factory.part.name()),
        Screen::Files => Some("files"),
        Screen::Settings => Some("settings"),
        // They're a list, and nothing beside it to go around in.
        Screen::Projects | Screen::Waiting | Screen::Memory => None,
    };
    let mut keys = vec![hint::screens()];
    keys.extend(down.map(|to| Hint::new("↓", to)));
    if app.has_page_prompt() {
        keys.extend(hint::prompt(app));
    }
    keys
}

/// Moving around from the lead's chat or a bot's: the arrows scroll. In the
/// lead's `tab` opens what waits; in a bot's `esc` goes back to where you
/// opened it, and `tab` opens its memory.
fn in_a_chat(app: &App) -> Vec<Hint> {
    let mut keys = vec![hint::screens()];
    if crate::tui::view::chat_scrolls(app) {
        keys.push(Hint::new("↑/↓", "scroll"));
    }
    if app.tab() == Tab::Lead {
        if app.waiting() > 0 {
            keys.push(what_waits());
        }
    } else {
        keys.push(Hint::new("esc", app.way_out_of_bot_chat()));
        if app.chat_bot().is_some() {
            keys.push(Hint::new("tab", "memory"));
        }
    }
    keys.push(Hint::new("⏎", "or type to write"));
    keys.extend(hint::hides(app));
    keys
}

/// On the page of all projects.
fn projects(app: &App) -> Vec<Hint> {
    let entries = app.overview_entries();
    let mut keys = Vec::new();
    if entries.len() > 1 {
        keys.push(Hint::new("↑/↓", "project"));
    }
    let lit = app.overview_at().and_then(|at| entries.get(at));
    keys.extend(lit.map(|entry| match entry {
        Entry::Quiet(_) if app.overview_quiet() == Quiet::Listed => Hint::new("⏎", "fold"),
        _ => Hint::new("⏎", "open"),
    }));
    keys.push(hint::columns());
    keys.extend(hint::prompt(app));
    // Like the columns, they have another way there: the header's tabs.
    keys.push(hint::screens().going(Goes::Next));
    keys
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
    let mut hints = fixed(&[("↑/↓", "setting")]);
    // Without a factory there's nobody to write to.
    if app.has_page_prompt() {
        hints.extend(hint::prompt(app));
    }
    // Nothing acts on a line you've read past.
    if !crate::tui::view::settings_picked_shown(app) {
        hints.push(Hint::new("esc", "screens"));
        return hints;
    }
    let mut keys = Vec::new();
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
    hints.extend(fixed(&keys));
    hints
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
        return vec![hint::way_out(app, "cancel")];
    }
    if form.picking {
        let keys = format!("1–{}", app.narrowable());
        return vec![
            Hint::new(keys, "whose permissions to narrow"),
            hint::way_out(app, "back"),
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
    let mut keys = fixed(&keys);
    keys.push(hint::way_out(app, "cancel"));
    keys
}

/// Around the screens with no factory: the chat asks for one, Settings has
/// the app's own look, and the others have nothing to step into.
fn no_factory(app: &App) -> Vec<Hint> {
    let mut keys = vec![hint::screens()];
    match app.screen {
        Screen::Chat => keys.push(Hint::new("⏎", "make a factory")),
        Screen::Settings => keys.push(Hint::new("↓", "settings")),
        _ => {}
    }
    keys.extend(hint::hides(app));
    keys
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
    let mut keys = match form.step {
        Step::Adding => return Vec::new(),
        Step::Answering => fixed(&[("⏎", "send")]),
        _ if !settled => Vec::new(),
        Step::Asking => {
            let mut keys = fixed(&[("↑/↓", "pick")]);
            keys.extend(form.picked.map(|_| Hint::new("⏎", "give it")));
            keys.extend(fixed(&[
                ("y", "read it"),
                ("n", "don't"),
                ("/install", "use a template"),
            ]));
            keys
        }
        Step::Picking => {
            let mut keys = fixed(&[("↑/↓", "bots"), ("space", "tick"), ("p", "permissions")]);
            if form.held().is_none() {
                let n = form.ticked().count();
                let bots = if n == 1 { "bot" } else { "bots" };
                keys.push(Hint::new("⏎", format!("add {n} {bots}")));
            }
            keys.push(Hint::new("/install", "use a template"));
            keys
        }
        Step::Opening | Step::Reading | Step::Suggesting => Vec::new(),
    };
    keys.push(hint::way_out(app, "later"));
    keys
}

/// In the Files screen's list: `space` pins the selected file or takes its
/// pin off; `t` groups by folder or by what files are.
fn files(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    let current = app.files.current();
    if current.is_some() {
        keys.push(Hint::new("↑/↓", "files"));
    }
    keys.extend(hint::prompt(app));
    if let Some(file) = current {
        let pin = if file.pinned { "unpin" } else { "pin" };
        keys.push(Hint::new("space", pin));
        if app.files.text().is_some_and(Result::is_ok) {
            keys.push(Hint::new("pgup/pgdn", "read"));
        }
        let group = if app.files.folders {
            "by what"
        } else {
            "by folder"
        };
        keys.push(Hint::new("t", group));
    }
    keys.push(Hint::new("esc", "screens"));
    keys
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
    let mut hints = fixed(&keys);
    hints.extend(hint::prompt(app));
    let mut keys = Vec::new();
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
    hints.extend(fixed(&keys));
    hints
}

/// On the factory page, or on the runs or the log that it opens.
fn factory(app: &App) -> Vec<Hint> {
    match app.factory.part {
        Part::Overview | Part::Bots | Part::Routines | Part::Connections => list(app),
        Part::Log => log(app),
        Part::Runs => runs(app),
    }
}

fn log(app: &App) -> Vec<Hint> {
    if app.log.typing.is_some() {
        return fixed(&[("⏎", "search"), ("esc", "cancel")]);
    }
    let esc = if app.log.search.is_empty() {
        "factory"
    } else {
        "clear search"
    };
    let mut keys = fixed(&[("↑/↓", "move")]);
    keys.extend(hint::prompt(app));
    keys.extend(fixed(&[("f", "find"), ("esc", esc)]));
    keys
}

fn runs(app: &App) -> Vec<Hint> {
    let mut keys = fixed(&[("↑/↓", "run")]);
    // Where the move keys stay in a narrow footer.
    if crate::tui::view::steps_scroll(app) {
        keys.push(Hint::new("pgup/pgdn", "steps"));
    }
    keys.extend(hint::prompt(app));
    match app.selected_run().map(|run| run.status) {
        Some(RunStatus::Interrupted) => {
            keys.extend(fixed(&[("r", "resume"), ("d", "discard")]));
        }
        Some(status) if status.is_active() => keys.push(Hint::new("^c", "stop")),
        _ => {}
    }
    keys.push(Hint::new("esc", app.factory.back.name()));
    keys
}

/// Among Waiting's items: how to move, the selected one's keys, then how to
/// leave.
fn waiting(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if app.waiting() > 1 {
        keys.extend(fixed(&[("↑/↓", "item")]));
    }
    keys.extend(waiting_item(app));
    keys.push(Hint::new("esc", "back to the chat"));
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
            // Nothing else here names it until you've picked an answer,
            // which the card then marks.
            let goes = match app.asks.picked(card.id) {
                Some(_) => Goes::First,
                None => Goes::Last,
            };
            keys.push(Hint::new("tab", "pick").going(goes));
            keys.extend(giving(app, card.id));
            let command = matches!(card.ask, Ask::Permission(_));
            let answers = answers(&card.ask).into_iter();
            keys.extend(answers.filter(|hint| !(command && hint.key == "e")));
        }
        _ => {}
    }
    let selected = app.waiting_selected();
    let mention = match selected {
        Some(Item::Ask(id)) => app.asks.get(id).and_then(|ask| app.mention_in(ask)),
        _ => None,
    };
    let arose = |item| match app.arose_in(item).and_then(forge::text::card_of) {
        Some(_) => its_card(),
        None => Hint::new("o", "open where it arose"),
    };
    match mention {
        Some((_, stands)) => keys.extend(showing(app, stands)),
        None => keys.extend(selected.map(arose)),
    }
    keys
}

/// `o` on what's about a card, which its own words name too.
fn its_card() -> Hint {
    Hint::new("o", "its card").going(Goes::First)
}

/// `o` on a mention: its message, or the card its comment is on. There's no
/// such key where Forge doesn't know which that is, or the message's first
/// row is in view above the card.
fn showing(app: &App, stands: Stands<'_>) -> Option<Hint> {
    let hint = match stands {
        Stands::OnCard(_) => its_card(),
        // The card says it too.
        Stands::Message(_) | Stands::InChat => Hint::new("o", "its message").going(Goes::First),
    };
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

/// The answers an ask takes (see [`forge::asks::answers`]), each by its
/// key. A footer has room for one hint for a permission ask's allows when
/// some keep a rule: `1–4 allow`, then `y` for the one recommended, for
/// this run; the card says each.
///
/// Whether a card is done is said in short too: its card names every bot and
/// card a yes starts.
fn answers(ask: &Ask) -> Vec<Hint> {
    let on_the_card = |key: String, does| Hint::new(key, does).going(Goes::OnTheCard);
    if let Ask::Done(done) = ask {
        let again = done.missed.as_ref().is_some_and(|missed| missed.again);
        let [yes, no] = if again {
            ["try again", "not yet"]
        } else {
            ["done", "not done"]
        };
        let short = |a: Answer| match a.act {
            Act::SayWhatsMissing => on_the_card("n".into(), no.into()),
            _ => on_the_card("y".into(), yes.into()),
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
        keys.push(match a.act {
            Act::Answer(GrantScope::Once) if keeps => {
                on_the_card(format!("1–{allows}"), "allow".into())
            }
            // The card's own key for it is a digit.
            Act::Answer(GrantScope::Run) => Hint::new("y", a.label).going(Goes::First),
            Act::Answer(GrantScope::Mac | GrantScope::Team) => continue,
            _ => on_the_card(a.key().to_string(), a.label),
        });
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

    /// The ask under it has a `y` too, which its card says by a digit.
    #[test]
    fn a_warnings_yes_is_kept_as_long_as_its_no_whatever_is_asked_under_it() {
        use crate::tui::keys::asks::tests::{ask, show};
        let mut app = crate::tui::dialog::tests::discarding_by_command();
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        let [yes, no] = &*super::hints(&app) else {
            panic!("{}", hint_line(&app));
        };
        assert_eq!((&*yes.key, yes.goes), ("y", no.goes));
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
